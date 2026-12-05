#!/usr/bin/env python3
"""One slow line to the real site, for timing a start as a slow line sees it.

    ./beta/slow_line.py 8951 civvis.ai 3000        # 3 Mbit/s down
    ./beta/slow_line.py 8951 127.0.0.1:8443 3000   # another port than 443

A TCP relay on this machine. Everything every connection brings down shares
one allowance of KBPS, the way a household line does, and the relay reads
from the site only as fast as it may pass on, through a small buffer, so the
site's server feels the slow receiver and its own scheduler decides which
file's bytes come next. TLS passes through untouched: the browser is talking
to the real site. Point one at it with

    --host-resolver-rules="MAP civvis.ai 127.0.0.1:8951" --disable-quic

and read the start in its network panel. (`--disable-quic` because this
carries TCP only; without it the browser tries HTTP/3 at the relay's address
first and finds nothing.)

Why not the browser's own throttle. DevTools' "Slow 4G" and CDP's
`Network.emulateNetworkConditions` meter each request inside the browser,
after the server has sent it at the real line's speed. The order a server
sends in (which is what request priorities ask for, and where this site's
start was losing its seconds until 2026-12-05) never shows: every file is
already there, waiting for its ration. Through this relay it does. That day,
at 3 Mbit/s over HTTP/2, the world of a first visit was on screen 2.6 s after
the page with the engine asked for at low priority and 11 s after it at
high, behind the whole engine, three runs of each.

The line under the relay has to be the faster one, or the numbers are the
real line's: fetch one file straight from the site before and after a run,
and throw away a run the real line slowed during.
"""

from __future__ import annotations

import asyncio
import socket
import sys
import time

#: Bytes read from the site at a time, and so the grain of the sharing.
CHUNK = 2048
#: The site's side of each connection is given this much receive buffer: what
#: the site has sent and the line has not carried stays small, so the order
#: the site sends in is the order that arrives.
RECEIVE_BUFFER = 16384


class Line:
    """KBPS of downstream, shared by every connection."""

    def __init__(self, kbps: float) -> None:
        self.rate = kbps * 1000 / 8
        self.allowance = 0.0
        self.stamp = time.monotonic()
        self.turn = asyncio.Lock()

    async def carry(self, size: int) -> None:
        """Return when the line has carried `size` more bytes."""
        async with self.turn:
            now = time.monotonic()
            # An idle line saves up a twentieth of a second and no more.
            self.allowance = min(self.allowance + (now - self.stamp) * self.rate, self.rate * 0.05)
            self.stamp = now
            if self.allowance < size:
                await asyncio.sleep((size - self.allowance) / self.rate)
                now = time.monotonic()
                self.allowance += (now - self.stamp) * self.rate
                self.stamp = now
            self.allowance -= size


async def down(line: Line, reader: asyncio.StreamReader, writer: asyncio.StreamWriter) -> None:
    try:
        while data := await reader.read(CHUNK):
            await line.carry(len(data))
            writer.write(data)
            await writer.drain()
    except (ConnectionError, OSError):
        pass
    finally:
        writer.close()


async def up(reader: asyncio.StreamReader, writer: asyncio.StreamWriter) -> None:
    try:
        while data := await reader.read(65536):
            writer.write(data)
            await writer.drain()
    except (ConnectionError, OSError):
        pass
    finally:
        writer.close()


def resolve(host: str) -> tuple:
    """The site's address, looked up once: `(family, sockaddr)`.

    Once, and before the relay carries anything. A lookup blocks, and one made
    for each connection stopped every connection for as long as it took: 7.9 s
    on 2026-12-05, on the afternoon this was first used, which a run read as
    the site's own stall."""
    name, _, port = host.partition(":")
    family, _, _, _, address = socket.getaddrinfo(name, int(port or 443), type=socket.SOCK_STREAM)[0]
    return family, address


async def relay(line: Line, site_at: tuple, browser_reader, browser_writer) -> None:
    family, address = site_at
    site = socket.socket(family, socket.SOCK_STREAM)
    site.setsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF, RECEIVE_BUFFER)
    site.setblocking(False)
    loop = asyncio.get_running_loop()
    try:
        await loop.sock_connect(site, address)
        site_reader, site_writer = await asyncio.open_connection(sock=site, limit=CHUNK * 2)
    except OSError:
        site.close()
        browser_writer.close()
        return
    await asyncio.gather(down(line, site_reader, browser_writer), up(browser_reader, site_writer))


async def serve(port: int, host: str, kbps: float) -> None:
    line = Line(kbps)
    site_at = resolve(host)
    server = await asyncio.start_server(
        lambda reader, writer: relay(line, site_at, reader, writer), "127.0.0.1", port)
    print(f"a {kbps:g} kbit/s line to {host} on 127.0.0.1:{port}", flush=True)
    async with server:
        await server.serve_forever()


def main(argv: list[str]) -> int:
    if len(argv) != 3:
        print(__doc__.strip().split("\n\n")[0] + "\n\n    usage: slow_line.py PORT HOST[:PORT] KBPS", file=sys.stderr)
        return 2
    try:
        asyncio.run(serve(int(argv[0]), argv[1], float(argv[2])))
    except KeyboardInterrupt:
        pass
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
