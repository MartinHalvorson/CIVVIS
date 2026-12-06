#!/usr/bin/env python3
"""Hold `beta/slow_line.py` to the two things a timing through it rests on.

  * It carries at the rate it was given: 150 KB at 800 kbit/s takes a second
    and a half, whatever the machine could do.
  * It is one line: two downloads at once share the rate instead of each
    having it, so two of 75 KB end together where one of 150 KB would.

Needs no browser and no network: the "site" is a socket on this machine that
sends as fast as it is read.
"""

from __future__ import annotations

import asyncio
import pathlib
import socket
import sys
import time

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))

import slow_line  # noqa: E402

KBPS = 800
RATE = KBPS * 1000 / 8


def free_port() -> int:
    with socket.socket() as probe:
        probe.bind(("127.0.0.1", 0))
        return probe.getsockname()[1]


async def site(reader: asyncio.StreamReader, writer: asyncio.StreamWriter) -> None:
    """Send as many bytes as the one line of the request asks for."""
    asked = (await reader.readline()).strip()
    if asked:  # a connection that asks nothing is the test seeing the relay is up
        writer.write(b"x" * int(asked))
        await writer.drain()
    writer.close()


async def fetch(port: int, size: int) -> float:
    began = time.monotonic()
    reader, writer = await asyncio.open_connection("127.0.0.1", port)
    writer.write(f"{size}\n".encode())
    got = 0
    while data := await reader.read(65536):
        got += len(data)
    writer.close()
    assert got == size, f"asked for {size} bytes and was carried {got}"
    return time.monotonic() - began


async def main() -> int:
    site_port, line_port = free_port(), free_port()
    origin = await asyncio.start_server(site, "127.0.0.1", site_port)
    relay = asyncio.ensure_future(slow_line.serve(line_port, f"127.0.0.1:{site_port}", KBPS))
    for _ in range(100):
        try:
            socket.create_connection(("127.0.0.1", line_port), timeout=0.2).close()
            break
        except OSError:
            await asyncio.sleep(0.02)
    try:
        # One download has the whole line: 150 KB at 100 KB/s. The floor is the
        # claim. The ceiling only says the relay is not far slower than asked,
        # and is wide, because a busy runner is slow and a check that fails at
        # random teaches its readers to ignore it.
        alone = await fetch(line_port, 150_000)
        assert 150_000 / RATE * 0.9 <= alone <= 150_000 / RATE * 3, f"150 KB took {alone:.2f} s at {KBPS} kbit/s"
        # Two at once share it: each half the size, both done when one of the
        # whole size would be, and neither in the time it would take alone.
        pair = await asyncio.gather(fetch(line_port, 75_000), fetch(line_port, 75_000))
        for took in pair:
            assert 150_000 / RATE * 0.8 <= took <= 150_000 / RATE * 3, f"a shared 75 KB took {took:.2f} s: {pair}"
        print(f"150 KB alone in {alone:.2f} s; two of 75 KB together in {pair[0]:.2f} s and {pair[1]:.2f} s")
        print(f"the relay carries at its rate ({KBPS} kbit/s), and every connection shares it.")
        return 0
    finally:
        relay.cancel()
        origin.close()


if __name__ == "__main__":
    raise SystemExit(asyncio.run(main()))
