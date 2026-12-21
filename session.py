import asyncio
import queue
import threading

import iroh

from tunnel import ALPN, Provider, Receiver, cancel_all


class Session:
    def __init__(self, role, settings):
        self.role = role
        self.settings = settings
        self.events = queue.SimpleQueue()
        self.commands = queue.SimpleQueue()

    def start(self):
        threading.Thread(target=self.run, daemon=True).start()

    def notify(self, name, value):
        self.events.put((name, value))

    def run(self):
        try:
            asyncio.run(self.manage())
        except TimeoutError:
            self.notify("error", "连接超时。请检查两端网络，确认 B 正在共享，再复制最新配对码。")
        except iroh.IrohError:
            self.notify("error", "无法连接。请检查 B 是否在线、配对码是否有效，以及是否已有 A 连接。")
        except Exception as error:
            self.notify("error", str(error))
        finally:
            self.notify("done", None)

    async def manage(self):
        receiver = Receiver(self.notify) if self.role == "A" else None
        worker = asyncio.create_task(self.network(receiver))
        try:
            while not worker.done():
                try:
                    command, args = self.commands.get_nowait()
                except queue.Empty:
                    await asyncio.sleep(0.08)
                    continue
                if command == "stop":
                    return
                try:
                    if command == "add":
                        await receiver.add(*args)
                    elif command == "remove":
                        await receiver.remove(*args)
                except ValueError as error:
                    self.notify("error", str(error))
            await worker
        finally:
            await cancel_all([worker])

    async def network(self, receiver):
        options = iroh.EndpointOptions(alpns=[ALPN] if not receiver else [])
        endpoint = await iroh.Endpoint.bind(options)
        try:
            if receiver:
                await receiver.connect(endpoint, *self.settings)
            else:
                provider = Provider(self.settings, self.notify)
                try:
                    await asyncio.wait_for(endpoint.online(), 20)
                except TimeoutError:
                    pass
                await provider.serve(endpoint)
        finally:
            if receiver:
                await receiver.close()
            await endpoint.close()
