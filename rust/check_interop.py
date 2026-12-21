import argparse
import asyncio
import os
import socket
import sys
from contextlib import asynccontextmanager
from pathlib import Path

import iroh

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from tunnel import ALPN, LOCAL, Provider, Receiver, cancel_all, parse_code


@asynccontextmanager
async def rust_peer(binary, mode, *ports):
    process = await asyncio.create_subprocess_exec(
        binary, mode, *map(str, ports),
        stdin=asyncio.subprocess.PIPE, stdout=asyncio.subprocess.PIPE,
        stderr=asyncio.subprocess.DEVNULL,
    )
    try:
        yield process
    finally:
        if process.returncode is None:
            process.kill()
        await process.wait()


async def echo(reader, writer):
    try:
        while data := await reader.read(65536):
            writer.write(data)
            await writer.drain()
        writer.write(b"done")
        await writer.drain()
    finally:
        writer.close()


async def transfer(port, size):
    reader, writer = await asyncio.open_connection(LOCAL, port)
    try:
        payload = os.urandom(size)
        writer.write(payload)
        await writer.drain()
        writer.write_eof()
        if await reader.read() != payload + b"done":
            raise RuntimeError(f"Incorrect echo or TCP half-close for {size} bytes")
    finally:
        writer.close()


async def exercise(port):
    async with asyncio.TaskGroup() as group:
        for size in (1, 65536, 262147):
            group.create_task(transfer(port, size))


def local_address(address):
    direct = [addr for addr in address.direct_addresses() if addr.startswith(f"{LOCAL}:")]
    if not direct:
        raise RuntimeError("Missing loopback address in local test ticket")
    return iroh.EndpointAddr(address.id(), None, direct)


async def check(binary, rust_provider):
    async with await asyncio.start_server(echo, LOCAL, 0) as service:
        remote = service.sockets[0].getsockname()[1]
        with socket.socket() as reservation:
            reservation.bind((LOCAL, 0))
            local = reservation.getsockname()[1]
        endpoint = await iroh.Endpoint.bind(iroh.EndpointOptions(
            preset=iroh.preset_minimal(), bind_addr=f"{LOCAL}:0",
            relay_mode=iroh.RelayMode.disabled(), alpns=[] if rust_provider else [ALPN],
        ))
        tasks = []
        signal = asyncio.get_running_loop().create_future()

        def notify(name, value):
            if name in ("code", "ready"):
                signal.set_result(value)

        try:
            if rust_provider:
                async with rust_peer(binary, "--test-provider", remote) as peer:
                    address, token = parse_code((await peer.stdout.readline()).decode("ascii"))
                    receiver = Receiver(notify)
                    try:
                        tasks.append(asyncio.create_task(receiver.connect(endpoint, local_address(address), token)))
                        await asyncio.wait([signal, *tasks], return_when=asyncio.FIRST_COMPLETED)
                        if tasks[0].done():
                            await tasks[0]
                        if await signal != [remote]:
                            raise RuntimeError("Incorrect PL1 port list")
                        await receiver.add(local, remote)
                        await exercise(local)
                    finally:
                        await receiver.close()
            else:
                provider = Provider([remote], notify)
                tasks.append(asyncio.create_task(provider.serve(endpoint)))
                address, token = parse_code(await signal)
                ticket = iroh.EndpointTicket.from_addr(local_address(address))
                async with rust_peer(binary, "--test-receiver", local, remote) as peer:
                    peer.stdin.write(f"PL1.{ticket}.{token.hex()}\n".encode("ascii"))
                    await peer.stdin.drain()
                    if (await peer.stdout.readline()).strip() != b"READY":
                        raise RuntimeError("Rust receiver did not start listening")
                    await exercise(local)
        finally:
            await cancel_all(tasks)
            await endpoint.close()


async def check_native(binary):
    async with await asyncio.start_server(echo, LOCAL, 0) as service:
        remote = service.sockets[0].getsockname()[1]
        with socket.socket() as reservation:
            reservation.bind((LOCAL, 0))
            local = reservation.getsockname()[1]
        async with rust_peer(binary, "--test-provider", remote) as provider:
            code = await provider.stdout.readline()
            if not code.startswith(b"PL1."):
                raise RuntimeError("Missing provider ticket")
            replacement = b"0" if code[-2:-1] != b"0" else b"1"
            invalid = code[:-2] + replacement + b"\n"
            async with rust_peer(binary, "--test-receiver", local, remote) as refused:
                refused.stdin.write(invalid)
                await refused.stdin.drain()
                if await refused.stdout.readline():
                    raise RuntimeError("Accepted wrong token")
            async with rust_peer(binary, "--test-receiver", local, remote) as receiver:
                receiver.stdin.write(code)
                await receiver.stdin.drain()
                if (await receiver.stdout.readline()).strip() != b"READY":
                    raise RuntimeError("Rust native pair did not start")
                await exercise(local)


async def main():
    parser = argparse.ArgumentParser(description="Local PL1 compatibility check for the Rust test binary")
    parser.add_argument("binary", type=Path)
    binary = parser.parse_args().binary.resolve(strict=True)
    async with asyncio.timeout(40):
        await check_native(binary)
    print("Rust A -> Rust B: reject wrong code, concurrent streams and half-close: PASS")
    for rust_provider, pair in [(True, "Python A -> Rust B"), (False, "Rust A -> Python B")]:
        print(f"{pair}: checking PL1, concurrent TCP streams and half-close", flush=True)
        async with asyncio.timeout(40):
            await check(binary, rust_provider)
        print(f"{pair}: PASS", flush=True)


if __name__ == "__main__":
    asyncio.run(main())
