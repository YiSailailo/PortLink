#![cfg_attr(not(feature = "local-check"), windows_subsystem = "windows")]

mod network;
mod ui;
mod widgets;

#[cfg(feature = "local-check")]
mod local_check;

use eframe::egui;
use network::{Command, Config, Event};
use std::collections::BTreeMap;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use tokio::sync::mpsc as async_channel;

struct Session {
    tx: async_channel::UnboundedSender<Command>,
    rx: mpsc::Receiver<Event>,
}

impl Session {
    fn start(config: Config) -> Self {
        let (tx, commands) = async_channel::unbounded_channel();
        let (events, rx) = mpsc::channel();
        std::thread::spawn(move || {
            match tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime.block_on(network::run(config, commands, events)),
                Err(_) => {
                    let _ = events.send(Event::Error("无法启动网络服务，请重试。".into()));
                    let _ = events.send(Event::Stopped);
                }
            }
        });
        Self { tx, rx }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.tx.send(Command::Stop);
    }
}

#[derive(Default)]
struct Traffic {
    previous: Option<(Instant, [u64; 2])>,
    speed: [f64; 2],
}

impl Traffic {
    fn update(&mut self, totals: [u64; 2]) {
        let now = Instant::now();
        if let Some((time, before)) = self.previous {
            let elapsed = now.duration_since(time).as_secs_f64();
            if elapsed < 0.3 {
                return;
            }
            for index in 0..2 {
                self.speed[index] = totals[index].saturating_sub(before[index]) as f64 / elapsed;
            }
        }
        self.previous = Some((now, totals));
    }
}

#[derive(Default)]
struct App {
    provider: bool,
    session: Option<Session>,
    stopping: bool,
    busy: bool,
    peer: bool,
    path: Option<(bool, u64)>,
    traffic: Traffic,
    invite: String,
    online: bool,
    code: String,
    share_ports: String,
    remote_ports: Vec<u16>,
    remote: u16,
    local: String,
    rules: BTreeMap<u16, u16>,
    notice: Option<(String, bool, Instant)>,
}

fn port(text: &str) -> Option<u16> {
    let value = text.trim();
    if value.len() > 5 || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    value.parse().ok().filter(|port| *port != 0)
}

fn shared_ports(value: &str) -> Result<Vec<u16>, &'static str> {
    let mut ports = Vec::new();
    for entry in value.split([',', '，']) {
        let number = port(entry).ok_or("请输入 1 到 65535 的端口号，多个端口用逗号分隔。")?;
        if !ports.contains(&number) {
            ports.push(number);
            if ports.len() > 64 {
                return Err("一次最多共享 64 个端口。");
            }
        }
    }
    Ok(ports)
}

impl App {
    fn notify(&mut self, message: impl Into<String>, error: bool) {
        self.notice = Some((message.into(), error, Instant::now()));
    }

    fn start(&mut self) {
        let config = if self.provider {
            match shared_ports(&self.share_ports) {
                Ok(ports) => {
                    self.remote_ports = ports.clone();
                    Config::Provider(ports)
                }
                Err(error) => return self.notify(error, true),
            }
        } else {
            if self.code.trim().is_empty() {
                return self.notify("请粘贴 B 电脑生成的完整配对码。", true);
            }
            Config::Receiver(self.code.trim().to_owned())
        };
        self.notice = None;
        self.session = Some(Session::start(config));
    }

    fn send(&mut self, command: Command) {
        if let Some(session) = &self.session {
            if matches!(command, Command::Stop) {
                self.stopping = true;
            } else {
                self.busy = true;
            }
            let _ = session.tx.send(command);
        }
    }

    fn add(&mut self) {
        let Some(local) = port(&self.local) else {
            return self.notify("请输入 1 到 65535 的本地端口号。", true);
        };
        if self.rules.contains_key(&local) {
            return self.notify("这个本地端口已有映射，请换一个。", true);
        }
        self.send(Command::Add(local, self.remote));
    }

    fn copy(&mut self, text: String, message: &str) {
        match arboard::Clipboard::new().and_then(|mut clipboard| clipboard.set_text(text)) {
            Ok(()) => self.notify(message, false),
            Err(_) => self.notify("剪贴板暂时不可用，请重试。", true),
        }
    }

    fn update_session(&mut self, ctx: &egui::Context) {
        while let Some(session) = self.session.as_ref() {
            let event = match session.rx.try_recv() {
                Ok(event) => event,
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.notify("连接已结束，请重新连接。", true);
                    Event::Stopped
                }
            };
            match event {
                Event::Code(invite, online) => {
                    if !self.invite.is_empty() && self.invite != invite {
                        self.notify("配对码已更新，未连接时请重新复制。", false);
                    }
                    self.invite = invite;
                    self.online = online;
                }
                Event::Ready(ports) => {
                    if let Some(first) = ports.first() {
                        self.remote = *first;
                        self.local = first.to_string();
                        self.remote_ports = ports;
                        self.peer = true;
                        self.code.clear();
                    }
                }
                Event::Peer(connected) => {
                    self.peer = connected;
                    if !connected {
                        self.path = None;
                        self.traffic = Traffic::default();
                    }
                }
                Event::Path(direct, millis) => self.path = Some((direct, millis)),
                Event::Traffic(up, down) => {
                    self.traffic.update(if self.provider {
                        [down, up]
                    } else {
                        [up, down]
                    });
                }
                Event::Added(local, remote) => {
                    self.busy = false;
                    self.rules.insert(local, remote);
                    self.notify(format!("映射已启动，可访问 127.0.0.1:{local}"), false);
                }
                Event::Removed(local) => {
                    self.busy = false;
                    self.rules.remove(&local);
                    self.notify(format!("已停止端口 {local} 的映射"), false);
                }
                Event::Error(error) => {
                    self.busy = false;
                    self.notify(error, true);
                }
                Event::Status(message) => self.notify(message, false),
                Event::Stopped => {
                    let stopped = self.stopping;
                    *self = Self {
                        provider: self.provider,
                        share_ports: std::mem::take(&mut self.share_ports),
                        code: std::mem::take(&mut self.code),
                        notice: self.notice.take(),
                        ..Self::default()
                    };
                    if stopped {
                        self.notify(
                            if self.provider {
                                "已停止共享，原配对码已失效。"
                            } else {
                                "已断开连接，所有映射已停止。"
                            },
                            false,
                        );
                    }
                }
            }
        }
        if self.session.is_some() {
            ctx.request_repaint_after(Duration::from_millis(180));
        }
        if let Some((_, false, time)) = &self.notice {
            let timeout = Duration::from_secs(5);
            if time.elapsed() >= timeout {
                self.notice = None;
            } else {
                ctx.request_repaint_after(timeout.saturating_sub(time.elapsed()));
            }
        }
    }
}

fn main() -> eframe::Result {
    #[cfg(feature = "local-check")]
    if local_check::run() {
        return Ok(());
    }
    let icon = egui::IconData {
        rgba: include_bytes!(concat!(env!("OUT_DIR"), "/portlink.rgba")).to_vec(),
        width: 64,
        height: 64,
    };
    let viewport = egui::ViewportBuilder::default()
        .with_icon(icon)
        .with_inner_size([840., 636.])
        .with_min_inner_size([695., 575.]);
    eframe::run_native(
        "PortLink  ·  端口映射",
        eframe::NativeOptions {
            viewport,
            centered: true,
            ..Default::default()
        },
        Box::new(|context| {
            widgets::setup(&context.egui_ctx);
            Ok(Box::<App>::default())
        }),
    )
}
