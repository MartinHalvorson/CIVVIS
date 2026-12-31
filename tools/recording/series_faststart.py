"""Put the MP4 index first in a fresh series export without a second movie.

AVAssetWriter's network option keeps two complete files during finalization.
In a long 4K game that can mean an extra 23 GB. For the single video track
from series_mix.swift, move the media in bounded blocks in the same scratch
file. Only the mixer output is disposable. Never run this on a camera file
or a delivered movie.
"""
from __future__ import annotations

import hashlib
import io
import os
import stat
import struct
from pathlib import Path
from typing import BinaryIO

BLOCK = 8 << 20


def read_at(f: BinaryIO, pos: int, size: int) -> bytes:
    f.seek(pos)
    data = f.read(size)
    if len(data) != size:
        raise ValueError("short read in the staged movie")
    return data


def boxes(f: BinaryIO, start: int, end: int):
    """Walk whole boxes, respecting both MP4 size encodings."""
    while start < end:
        size, name = struct.unpack(">I4s", read_at(f, start, 8))
        header = 8
        if size == 1:
            size, = struct.unpack(">Q", read_at(f, start + 8, 8))
            header = 16
        if size < header or start + size > end:
            raise ValueError("invalid MP4 box size")
        yield name, start + header, start + size
        start += size


def shifted_index(index: bytes, first: int, end: int) -> bytes:
    """Validate the index and change only the single track's absolute chunk offsets."""
    f = io.BytesIO(index)
    start, stop = 0, len(index)
    for name in (b"moov", b"trak", b"mdia", b"minf", b"stbl", b"offsets"):
        choices = (b"stco", b"co64") if name == b"offsets" else (name,)
        found = []
        for kind, left, right in boxes(f, start, stop):
            if kind in (b"mvex", b"cmov", b"saio", b"iloc", b"meta"):
                raise ValueError(f"unsupported box in the series index {kind!r}")
            if kind in choices:
                found.append((kind, left, right))
        if len(found) != 1:
            raise ValueError(f"expected one {name!r} box in the staged movie")
        kind, start, stop = found[0]
    number = struct.Struct(">I" if kind == b"stco" else ">Q")
    flags, count = struct.unpack(">II", read_at(f, start, 8))
    if flags or not count or start + 8 + count * number.size != stop:
        raise ValueError("invalid MP4 chunk table")
    result = bytearray(index)
    previous = first - 1
    for pos in range(start + 8, stop, number.size):
        offset, = number.unpack_from(index, pos)
        if not previous < offset < end or offset + len(index) >= 1 << (8 * number.size):
            raise ValueError("invalid or overflowing MP4 chunk offset")
        number.pack_into(result, pos, offset + len(index))
        previous = offset
    return bytes(result)


def finish(work: Path) -> None:
    """Validate before writing, then check the entire media payload before delivery."""
    partial = work / "video.mp4"
    with os.fdopen(os.open(partial, os.O_RDWR | os.O_NOFOLLOW), "r+b") as f:
        info = os.fstat(f.fileno())
        if info.st_nlink != 1 or not stat.S_ISREG(info.st_mode):
            raise ValueError("the staged movie must be a private file")
        size = info.st_size
        parts = list(boxes(f, 0, size))
        kinds = [kind for kind, _, _ in parts]
        if kinds == [b"ftyp", b"moov", b"mdat"]:
            return
        if kinds != [b"ftyp", b"mdat", b"moov"]:
            raise ValueError("unexpected boxes in the staged movie")
        (_, _, begin), (_, first, end), _ = parts
        shift = size - end
        if shift > 128 << 20:
            raise ValueError("unexpectedly large series movie index")
        index = shifted_index(read_at(f, end, shift), first, end)
        # Move from the end so a write can only cover data already read.
        def media(delta: int) -> bytes:
            right = end
            digest = hashlib.sha256()
            while right > begin:
                left = max(begin, right - BLOCK)
                data = read_at(f, left + delta, right - left)
                digest.update(data)
                if not delta:
                    f.seek(left + shift)
                    if f.write(data) != len(data):
                        raise OSError("short write while moving the movie")
                right = left
            return digest.digest()

        before = media(0)
        f.seek(begin)
        if f.write(index) != shift:
            raise OSError("short write while moving the movie index")
        f.flush()
        os.fsync(f.fileno())
        if (os.fstat(f.fileno()).st_size != size or read_at(f, begin, shift) != index
                or media(shift) != before):
            raise ValueError("staged movie failed its integrity check")
