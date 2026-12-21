import asyncio
import secrets

import iroh


ALPN = b"portlink/tcp/1"
LOCAL = "127.0.0.1"
TOKEN_SIZE = 24
BUFFER = 65536


def port_number(value):
    value = str(value).strip()
    if not value.isascii() or not value.isdecimal() or len(value) > 5 or not 1 <= int(value) <= 65535:
        raise ValueError("端口号应为 1 到 65535 的整数。")
    return int(value)


def port_list(value):
    ports = list(dict.fromkeys(port_number(part) for part in value.replace("，", ",").split(",")))
    if len(ports) > 64:
        raise ValueError("一次最多共享 64 个端口。")
    return ports


def parse_code(value):
    try:
        code = "".join(value.split())
        if len(code) > 8192:
            raise ValueError
        version, ticket, token = code.split(".")
        if version != "PL1" or len(token) != TOKEN_SIZE * 2:
            raise ValueError
        address = iroh.EndpointTicket.from_string(ticket).endpoint_addr()
        return address, bytes.fromhex(token)
    except Exception:
        raise ValueError("配对码无效，请从 B 重新复制完整的配对码。") from None


async def cancel_all(tasks):
    pending = list(tasks)
    for task in pending:
        task.cancel()
    await asyncio.gather(*pending, return_exceptions=True)


def spawn(tasks, work):
    task = asyncio.create_task(work)
    tasks.add(task)
    task.add_done_callback(tasks.discard)


async def bridge(reader, writer, send, recv):
    async def upload():
        while data := await reader.read(BUFFER):
            await send.write_all(data)
        await send.finish()

    async def download():
        while data := await recv.read(BUFFER):
            writer.write(data)
            await writer.drain()
        writer.write_eof()

    transfers = [asyncio.create_task(upload()), asyncio.create_task(download())]
    try:
        await asyncio.gather(*transfers)
    finally:
        await cancel_all(transfers)


async def abort(send, recv):
    await asyncio.gather(send.reset(1), recv.stop(1), return_exceptions=True)


class Provider:
    def __init__(self, ports, notify):
        self.ports = ports
        self.notify = notify
        self.token = secrets.token_bytes(TOKEN_SIZE)
        self.active = None

    async def serve(self, endpoint):
        def code(address):
            return f"PL1.{iroh.EndpointTicket.from_addr(address)}.{self.token.hex()}"

        async def refresh():
            while not (address := endpoint.addr()).relay_url():
                await asyncio.sleep(2)
            self.notify("relay", code(address))

        address = endpoint.addr()
        self.notify("code", code(address))
        peers = set()
        if not address.relay_url():
            spawn(peers, refresh())
        try:
            while incoming := await endpoint.accept_next():
                if self.active is not None or len(peers) >= 8:
                    await incoming.refuse()
                else:
                    spawn(peers, self.handle_peer(incoming))
        finally:
            await cancel_all(peers)

    async def handle_peer(self, incoming):
        connection = None
        streams = set()
        try:
            async with asyncio.timeout(15):
                accepting = await incoming.accept()
                connection = await accepting.connect()
                control = await connection.accept_bi()
                token = await control.recv().read_exact(TOKEN_SIZE)
                if not secrets.compare_digest(token, self.token) or self.active is not None:
                    return
                self.active = connection
                self.notify("status", "A 已连接，正在共享所选端口。")
                payload = b"".join(port.to_bytes(2) for port in self.ports)
                await control.send().write_all(bytes([len(self.ports)]) + payload)
            while True:
                stream = await connection.accept_bi()
                if len(streams) >= 128:
                    await abort(stream.send(), stream.recv())
                else:
                    spawn(streams, self.forward(stream))
        except (iroh.IrohError, TimeoutError, OSError):
            pass
        finally:
            if connection is not None:
                connection.close(0, b"disconnected")
                if self.active is connection:
                    self.active = None
                    self.notify("status", "A 已断开，等待重新连接。")
            await cancel_all(streams)

    async def forward(self, stream):
        send, recv = stream.send(), stream.recv()
        writer = None
        try:
            async with asyncio.timeout(10):
                port = int.from_bytes(await recv.read_exact(2))
                if port not in self.ports:
                    await send.write_all(b"N")
                    await send.finish()
                    return
                try:
                    reader, writer = await asyncio.open_connection(LOCAL, port)
                except OSError:
                    self.notify("status", f"B 无法连接 {LOCAL}:{port}，请检查对应服务。")
                    await send.write_all(b"N")
                    await send.finish()
                    return
                await send.write_all(b"Y")
            await bridge(reader, writer, send, recv)
        except (OSError, iroh.IrohError, asyncio.CancelledError):
            await abort(send, recv)
        finally:
            if writer is not None:
                writer.close()


class Receiver:
    def __init__(self, notify):
        self.notify = notify
        self.rules = {}
        self.ports = []
        self.connection = None

    async def connect(self, endpoint, address, token):
        async with asyncio.timeout(25):
            self.connection = await endpoint.connect(address, ALPN)
            control = await self.connection.open_bi()
            await control.send().write_all(token)
            count = int.from_bytes(await control.recv().read_exact(1))
            if not 1 <= count <= 64:
                raise ValueError("B 返回的端口列表无效。")
            ports = await control.recv().read_exact(count * 2)
            self.ports = [int.from_bytes(ports[index:index+2]) for index in range(0, len(ports), 2)]
            self.notify("ready", self.ports)
        while self.connection.close_reason() is None:
            for path in self.connection.paths():
                if path.is_selected:
                    mode = "直连" if path.is_ip else "中继"
                    self.notify("path", f"{mode}  ·  {path.rtt_ms} ms")
                    break
            await asyncio.sleep(2)
        raise ConnectionError("B 已断开，映射已停止。请重新连接。")

    async def add(self, local, remote):
        if remote not in self.ports:
            raise ValueError("B 未共享该端口，请在 B 上添加后重新配对。")
        if local in self.rules:
            raise ValueError("本地端口已有映射。")
        tasks = set()

        def accept(reader, writer):
            if len(tasks) >= 128:
                writer.close()
            else:
                spawn(tasks, self.forward(reader, writer, remote))

        try:
            server = await asyncio.start_server(accept, LOCAL, local)
        except OSError:
            raise ValueError(f"无法监听 {LOCAL}:{local}，请换一个空闲端口。") from None
        self.rules[local] = server, tasks
        self.notify("added", (local, remote))

    async def remove(self, local):
        server, tasks = self.rules.pop(local)
        server.close()
        await cancel_all(tasks)
        await server.wait_closed()
        self.notify("removed", local)

    async def close(self):
        for local in list(self.rules):
            await self.remove(local)
        if self.connection is not None:
            self.connection.close(0, b"stopped")

    async def forward(self, reader, writer, remote):
        stream = None
        try:
            async with asyncio.timeout(15):
                stream = await self.connection.open_bi()
                send, recv = stream.send(), stream.recv()
                await send.write_all(remote.to_bytes(2))
                if await recv.read_exact(1) != b"Y":
                    self.notify("status", f"B 的 {remote} 端口不可用，请确认 B 上的服务已运行。")
                    return
            self.notify("status", f"已转发到 B 的 {LOCAL}:{remote}")
            await bridge(reader, writer, send, recv)
        except (OSError, iroh.IrohError, asyncio.CancelledError) as error:
            if stream is not None:
                await abort(send, recv)
            if isinstance(error, TimeoutError):
                self.notify("status", f"连接 B 的 {remote} 端口超时。")
        finally:
            writer.close()
