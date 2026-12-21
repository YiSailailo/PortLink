use std::{
    collections::HashMap,
    io,
    net::Ipv4Addr,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc::Sender,
    },
    time::Duration,
};

use iroh::{
    Endpoint, EndpointAddr,
    endpoint::{Connection, Incoming, RecvStream, SendStream, presets},
};
use iroh_tickets::endpoint::EndpointTicket;
use subtle::ConstantTimeEq;
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::{Semaphore, mpsc::UnboundedReceiver},
    task::JoinSet,
    time::{interval, timeout},
};

const ALPN: &[u8] = b"portlink/tcp/1";
const LOCAL: Ipv4Addr = Ipv4Addr::LOCALHOST;
const MAX_STREAMS: usize = 128;
const INVALID_CODE: &str = "配对码无效，请从 B 重新复制完整配对码。";
const REFUSED: &str = "配对失败，请检查配对码或确认 B 没有连接其他设备。";
type Token = [u8; 24];
type Result<T> = std::result::Result<T, &'static str>;
type Commands = UnboundedReceiver<Command>;
type Events = Sender<Event>;

pub enum Config {
    Provider(Vec<u16>),
    Receiver(String),
}

pub enum Command {
    Add(u16, u16),
    Remove(u16),
    Stop,
}

pub enum Event {
    Code(String, bool),
    Ready(Vec<u16>),
    Peer(bool),
    Path(bool, u64),
    Traffic(u64, u64),
    Added(u16, u16),
    Removed(u16),
    Status(String),
    Error(String),
    Stopped,
}

#[derive(Default)]
struct Traffic {
    up: AtomicU64,
    down: AtomicU64,
}

impl Traffic {
    fn report(&self, conn: &Connection, events: &Events) {
        if let Some(path) = conn.paths().iter().find(|path| path.is_selected()) {
            let _ = events.send(Event::Path(path.is_ip(), path.rtt().as_millis() as u64));
        }
        let _ = events.send(Event::Traffic(
            self.up.load(Ordering::Relaxed),
            self.down.load(Ordering::Relaxed),
        ));
    }
}

fn parse_code(value: &str) -> Result<(EndpointAddr, Token)> {
    let code: String = value.split_whitespace().collect();
    let (ticket, key) = code
        .strip_prefix("PL1.")
        .and_then(|rest| rest.split_once('.'))
        .filter(|_| code.len() <= 8192)
        .ok_or(INVALID_CODE)?;
    let mut token = Token::default();
    hex::decode_to_slice(key, &mut token).map_err(|_| INVALID_CODE)?;
    let ticket: EndpointTicket = ticket.parse().map_err(|_| INVALID_CODE)?;
    Ok((ticket.into(), token))
}

pub async fn run(config: Config, commands: Commands, events: Events) {
    session(config, commands, events, false).await;
}

#[cfg(feature = "local-check")]
pub async fn run_local(config: Config, commands: Commands, events: Events) {
    session(config, commands, events, true).await;
}

async fn session(config: Config, mut commands: Commands, events: Events, local: bool) {
    let result = start(config, &mut commands, &events, local).await;
    if let Err(message) = result {
        let _ = events.send(Event::Error(message.into()));
    }
    let _ = events.send(Event::Stopped);
}

async fn start(
    config: Config,
    commands: &mut Commands,
    events: &Events,
    local: bool,
) -> Result<()> {
    let mut builder = if local {
        Endpoint::builder(presets::Minimal)
            .clear_ip_transports()
            .bind_addr("127.0.0.1:0")
            .map_err(|_| "无法绑定测试地址。")?
    } else {
        Endpoint::builder(presets::N0)
    };
    if let Config::Provider(ports) = &config {
        if !(1..=64).contains(&ports.len()) || ports.contains(&0) {
            return Err("请填写 1 到 64 个有效端口。");
        }
        builder = builder.alpns(vec![ALPN.to_vec()]);
    }
    let endpoint = tokio::select! {
        _ = commands.recv() => return Ok(()),
        bound = builder.bind() => bound.map_err(|_| "无法建立网络端点，请检查网络设置。")?,
    };
    let result = match config {
        Config::Provider(ports) => tokio::select! {
            _ = commands.recv() => Ok(()),
            result = serve(&endpoint, ports, events, local) => result,
        },
        Config::Receiver(code) => {
            tokio::select! {
                _ = commands.recv() => Ok(()),
                result = timeout(Duration::from_secs(25), connect(&endpoint, &code)) => {
                    match result {
                        Ok(Ok((conn, ports))) => receive(conn, ports, commands, events).await,
                        Ok(Err(message)) => Err(message),
                        Err(_) => Err("连接超时，请确认 B 正在共享并使用最新配对码。"),
                    }
                }
            }
        }
    };
    endpoint.close().await;
    result
}

async fn serve(endpoint: &Endpoint, ports: Vec<u16>, events: &Events, local: bool) -> Result<()> {
    let mut token = Token::default();
    getrandom::fill(&mut token).map_err(|_| "无法生成安全的配对码。")?;
    if !local {
        let _ = events.send(Event::Status("正在准备配对码，等待中继上线…".into()));
        let _ = timeout(Duration::from_secs(20), endpoint.online()).await;
    }
    let publish = |addr: EndpointAddr| {
        let online = addr.relay_urls().next().is_some();
        let code = format!("PL1.{}.{}", EndpointTicket::new(addr), hex::encode(token));
        let _ = events.send(Event::Code(code, online));
        online
    };
    let addr = if local {
        let socket = endpoint
            .bound_sockets()
            .into_iter()
            .next()
            .ok_or("未绑定测试端口。")?;
        EndpointAddr::new(endpoint.id()).with_ip_addr(socket)
    } else {
        endpoint.addr()
    };
    let mut online = publish(addr);
    let permits = Arc::new(Semaphore::new(1));
    let ports = Arc::new(ports);
    let mut peers = JoinSet::new();
    loop {
        tokio::select! {
            _ = endpoint.online(), if !online && !local => {
                online = publish(endpoint.addr());
            }
            Some(_) = peers.join_next() => {}
            incoming = endpoint.accept() => {
                let incoming = incoming.ok_or("共享端点已关闭。")?;
                if peers.len() >= 8 || permits.available_permits() == 0 {
                    incoming.refuse();
                } else {
                    peers.spawn(accept_peer(incoming, token, permits.clone(), ports.clone(), events.clone()));
                }
            }
        }
    }
}

async fn accept_peer(
    incoming: Incoming,
    token: Token,
    permits: Arc<Semaphore>,
    ports: Arc<Vec<u16>>,
    events: Events,
) {
    let authenticate = async {
        let conn = incoming.await.ok()?;
        let (mut send, mut recv) = conn.accept_bi().await.ok()?;
        let mut supplied = Token::default();
        recv.read_exact(&mut supplied).await.ok()?;
        if !bool::from(token.ct_eq(&supplied)) {
            conn.close(1u32.into(), b"refused");
            return None;
        }
        let permit = permits.try_acquire_owned().ok()?;
        let mut reply = vec![ports.len() as u8];
        for port in ports.iter() {
            reply.extend(port.to_be_bytes());
        }
        send.write_all(&reply).await.ok()?;
        send.finish().ok()?;
        Some((conn, permit))
    };
    let Ok(Some((conn, _permit))) = timeout(Duration::from_secs(15), authenticate).await else {
        return;
    };
    let _ = events.send(Event::Peer(true));
    let traffic = Arc::new(Traffic::default());
    let mut tick = interval(Duration::from_secs(1));
    let mut streams = JoinSet::new();
    loop {
        tokio::select! {
            _ = tick.tick() => traffic.report(&conn, &events),
            Some(_) = streams.join_next() => {}
            stream = conn.accept_bi() => {
                let Ok((mut send, mut recv)) = stream else { break };
                if streams.len() >= MAX_STREAMS {
                    let _ = send.reset(1u32.into());
                    let _ = recv.stop(1u32.into());
                } else {
                    streams.spawn(open_target(send, recv, ports.clone(), traffic.clone(), events.clone()));
                }
            }
        }
    }
    streams.shutdown().await;
    let _ = events.send(Event::Peer(false));
}

async fn open_target(
    mut send: SendStream,
    mut recv: RecvStream,
    ports: Arc<Vec<u16>>,
    traffic: Arc<Traffic>,
    events: Events,
) {
    let open = async {
        let port = recv.read_u16().await.ok()?;
        if !ports.contains(&port) {
            return None;
        }
        TcpStream::connect((LOCAL, port))
            .await
            .map_err(|_| {
                let _ = events.send(Event::Status(format!(
                    "B 无法连接 127.0.0.1:{port}，请检查本机服务。"
                )));
            })
            .ok()
    };
    let Ok(Some(tcp)) = timeout(Duration::from_secs(10), open).await else {
        let _ = send.write_all(b"N").await;
        let _ = send.finish();
        return;
    };
    if send.write_all(b"Y").await.is_ok() {
        bridge(tcp, send, recv, &traffic.down, &traffic.up).await;
    }
}

async fn connect(endpoint: &Endpoint, code: &str) -> Result<(Connection, Vec<u16>)> {
    let (addr, token) = parse_code(code)?;
    let conn = endpoint.connect(addr, ALPN).await.map_err(|_| REFUSED)?;
    let (mut send, mut recv) = conn.open_bi().await.map_err(|_| REFUSED)?;
    send.write_all(&token).await.map_err(|_| REFUSED)?;
    send.finish().map_err(|_| REFUSED)?;
    let count = recv.read_u8().await.map_err(|_| REFUSED)?;
    if !(1..=64).contains(&count) {
        return Err("B 返回的共享列表无效。");
    }
    let mut ports = Vec::with_capacity(count.into());
    for _ in 0..count {
        let port = recv.read_u16().await.map_err(|_| REFUSED)?;
        if port == 0 || ports.contains(&port) {
            return Err("B 返回的端口无效。");
        }
        ports.push(port);
    }
    Ok((conn, ports))
}

async fn receive(
    conn: Connection,
    ports: Vec<u16>,
    commands: &mut Commands,
    events: &Events,
) -> Result<()> {
    let _ = events.send(Event::Ready(ports.clone()));
    let traffic = Arc::new(Traffic::default());
    let mut tick = interval(Duration::from_secs(1));
    let mut rules: HashMap<u16, JoinSet<()>> = HashMap::new();
    let result = loop {
        let command = tokio::select! {
            _ = conn.closed() => break Err("B 已断开，所有映射已停止。"),
            _ = tick.tick() => {
                traffic.report(&conn, events);
                continue;
            }
            command = commands.recv() => command,
        };
        match command {
            Some(Command::Add(local, remote)) => {
                if !ports.contains(&remote) || local == 0 {
                    let _ = events.send(Event::Error(
                        "请填写有效的本地端口并选择 B 已共享的端口。".into(),
                    ));
                    continue;
                }
                if rules.contains_key(&local) {
                    let _ = events.send(Event::Error(format!("本地端口 {local} 已有映射。")));
                    continue;
                }
                let Ok(listener) = TcpListener::bind((LOCAL, local)).await else {
                    let _ = events.send(Event::Error(format!(
                        "无法监听 127.0.0.1:{local}，请换一个空闲端口。"
                    )));
                    continue;
                };
                let mut rule = JoinSet::new();
                rule.spawn(listen(
                    listener,
                    remote,
                    conn.clone(),
                    traffic.clone(),
                    events.clone(),
                ));
                rules.insert(local, rule);
                let _ = events.send(Event::Added(local, remote));
            }
            Some(Command::Remove(local)) => {
                if let Some(mut rule) = rules.remove(&local) {
                    rule.shutdown().await;
                    let _ = events.send(Event::Removed(local));
                }
            }
            Some(Command::Stop) | None => break Ok(()),
        }
    };
    conn.close(0u32.into(), b"stopped");
    for (_, mut rule) in rules {
        rule.shutdown().await;
    }
    result
}

async fn listen(
    listener: TcpListener,
    remote: u16,
    conn: Connection,
    traffic: Arc<Traffic>,
    events: Events,
) {
    let mut streams = JoinSet::new();
    loop {
        tokio::select! {
            Some(_) = streams.join_next() => {}
            result = listener.accept() => {
                let Ok((tcp, _)) = result else {
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    continue;
                };
                if streams.len() < MAX_STREAMS {
                    streams.spawn(open_remote(tcp, remote, conn.clone(), traffic.clone(), events.clone()));
                }
            }
        }
    }
}

async fn open_remote(
    tcp: TcpStream,
    remote: u16,
    conn: Connection,
    traffic: Arc<Traffic>,
    events: Events,
) {
    let open = async {
        let (mut send, mut recv) = conn.open_bi().await.ok()?;
        send.write_all(&remote.to_be_bytes()).await.ok()?;
        if recv.read_u8().await.ok()? != b'Y' {
            return None;
        }
        Some((send, recv))
    };
    match timeout(Duration::from_secs(15), open).await {
        Ok(Some((send, recv))) => bridge(tcp, send, recv, &traffic.up, &traffic.down).await,
        Ok(None) => {
            let _ = events.send(Event::Status(format!(
                "B 的 {remote} 端口不可用，请检查服务。"
            )));
        }
        Err(_) => {
            let _ = events.send(Event::Status(format!("连接 B 的 {remote} 端口超时。")));
        }
    }
}

async fn bridge(
    mut tcp: TcpStream,
    mut send: SendStream,
    mut recv: RecvStream,
    outgoing: &AtomicU64,
    incoming: &AtomicU64,
) {
    let _ = tcp.set_nodelay(true);
    let (input, output) = tcp.split();
    let transfer = tokio::try_join!(
        copy(input, &mut send, outgoing),
        copy(&mut recv, output, incoming)
    );
    if transfer.is_err() {
        let _ = send.reset(1u32.into());
        let _ = recv.stop(1u32.into());
    }
}

async fn copy(
    mut reader: impl AsyncRead + Unpin,
    mut writer: impl AsyncWrite + Unpin,
    count: &AtomicU64,
) -> io::Result<()> {
    let mut buffer = vec![0u8; 65536];
    loop {
        let received = reader.read(&mut buffer).await?;
        if received == 0 {
            return writer.shutdown().await;
        }
        writer.write_all(&buffer[..received]).await?;
        count.fetch_add(received as u64, Ordering::Relaxed);
    }
}
