"""Ahead-of-time compilation of the in-memory CIVVIS decision module to Lua 5.1."""
from __future__ import annotations

import hashlib
import re
import subprocess
from pathlib import Path

from .emit import Output
from .lower import I32, lower, real
from .wasm import Module

HERE = Path(__file__).resolve().parent
ROOT = "CivvisPlanner"
# Allow room for CRLF and keep below Civ VI's measured 1 MiB script limit.
MAX_SOURCE = 900_000
BIND = """local D=CivvisPlannerImage
local F,J,L,M,N,P=D.F,D.J,D.L,D.M,D.N,D.P
local W,floor=4294967296,math.floor
local load8,load16,load32,load64=M.load8,M.load16,M.load32,M.load64
local store8,store16,store32,store64=M.store8,M.store16,M.store32,M.store64
local copy,band,bor,bxor,mul,mul64=M.copy,N.band,N.bor,N.bxor,N.mul,N.mul64
"""
ESCAPES = tuple(chr(i) if 32 <= i < 127 and i not in (34, 92)
                else f"\\{i:03d}" for i in range(256))


# Functions with a hand-written form in Natives.lua, by the end of the symbol
# in the module's name section and their signature. A build without names, or a
# library that changed its mind, simply keeps the compiled form.
I = b"\x7f"
NATIVE = {
    "memchr": (re.compile(r"6memchr6memchr6memchr$"), (I * 4, b"")),
    "memcmp": (re.compile(r"^(memcmp|bcmp)$"), (I * 3, I)),
    "skip_to_escape": (re.compile(r"9SliceRead14skip_to_escape$"), (I * 2, b"")),
}


def natives(m: Module) -> dict[int, str]:
    found = {}
    for i, name in m.names.items():
        if i < len(m.signatures):
            for key, (pattern, signature) in NATIVE.items():
                if pattern.search(name) and m.types[m.signatures[i]] == signature:
                    found[i] = key
    return found


def _chunks(m: Module):
    own = natives(m)
    for pos, data in m.data:
        for i in range(0, len(data), 8192):
            s = "".join(ESCAPES[b] for b in data[i:i+8192])
            yield f'M.init({pos+i},"{s}")\n'
    for i, j in m.table.items():
        yield f"D.targets[{i}]={j}\nD.signatures[{i}]={m.type_ids[m.signatures[j]]}\n"
    for i in range(len(m.code)):
        if i in own:
            yield f"F[{i}]=D.X.{own[i]}\n"
            continue
        try:
            yield from Output(lower(m, i)).chunks()
        except Exception as exc:
            raise ValueError(f"planner function {i} failed to compile: {exc}") from exc


def _pages(m: Module):
    footer = "D.pages=D.pages+1\n"
    current, size = [BIND], len(BIND) + len(footer)
    for chunk in _chunks(m):
        if len(chunk) + len(BIND) + len(footer) > MAX_SOURCE:
            raise ValueError(f"single fragment exceeds Lua page size: {chunk[:64]!r}")
        if size + len(chunk) > MAX_SOURCE:
            yield "".join(current) + footer
            current, size = [BIND], len(BIND) + len(footer)
        current.append(chunk)
        size += len(chunk)
    if len(current) > 1:
        yield "".join(current) + footer


def render(binary: bytes) -> dict[str, str]:
    """Compile only the local build's validated wasm, never a subscriber-supplied module."""
    subprocess.run(["node", "-e", 'new WebAssembly.Module(require("fs").readFileSync(0))'],
                   input=binary, check=True)
    m = Module.read(binary)
    abi = {"input": (b"\x7f", b"\x7f"), "decide": (b"\x7f", b"\x7f"), "output_len": (b"", b"\x7f")}
    for name, sig in abi.items():
        ty = m.signatures[m.exports[name]] if name in m.exports else None
        if ty not in m.words_only or m.types[ty] != sig:
            raise ValueError(f"missing planner ABI or wrong signature: {name}")
    initial, maximum = m.memory
    exports = ",".join(f"{name}={m.exports[name]}" for name in abi)
    globals_ = "\n".join(f"m.g{i}={value if ty == I32 else real(value)}" for i, (ty, value) in enumerate(m.globals))
    digest = hashlib.sha256(binary).hexdigest()
    payload = {f"{ROOT}{i:04d}.lua": page for i, page in enumerate(_pages(m))}
    includes = "\n".join(f'include("{name[:-4]}")' for name in payload)
    main = f"""-- Generated from the same planner used by the native decision worker.
CivvisPlanner=nil
local image={{module="{digest}"}}
local F,J,L,M,N,P,X,targets,signatures={{}},{{}},{{}},{{}},{{}},{{}},{{}},{{}},{{}}
local initial,maximum={initial},{maximum or 65536}
local exports={{{exports}}}
local function globals(m)
{globals_}
end
{(HERE / "Numbers.lua").read_text(encoding="utf-8")}
{(HERE / "Memory.lua").read_text(encoding="utf-8")}
{(HERE / "Runtime.lua").read_text(encoding="utf-8")}
{(HERE / "Natives.lua").read_text(encoding="utf-8")}
CivvisPlannerImage={{F=F,J=J,L=L,M=M,N=N,P=P,X=X,targets=targets,signatures=signatures,pages=0}}
{includes}
local loaded=CivvisPlannerImage.pages
CivvisPlannerImage=nil
if loaded~={len(payload)} then error("missing CIVVIS planner page") end
for i=0,{len(m.code)-1} do
    if not F[i] then error("missing CIVVIS planner function "..i) end
end
image.version=1
CivvisPlanner=image
"""
    if len(main.encode()) >= MAX_SOURCE or re.search(r"\b_G\b", main):
        raise ValueError("planner loader does not fit the UI sandbox")
    payload[ROOT + ".lua"] = main
    return payload
