"""Ahead-of-time compilation of the in-memory CIVVIS decision module to Lua 5.1."""
from __future__ import annotations

import hashlib
import re
import subprocess
from pathlib import Path

from .emit import Output
from .lower import Function, literal
from .wasm import Module

HERE = Path(__file__).resolve().parent
ROOT = "CivvisPlanner"
# Allow room for CRLF and keep below Civ VI's measured 1 MiB script limit.
MAX_SOURCE = 900_000
BIND = """local D=CivvisPlannerImage
local F,J,L,M,N=D.F,D.J,D.L,D.M,D.N
local W,floor=4294967296,math.floor
"""
# Keep the most frequent immutable helpers in page locals. Each translated
# function closes over just the ones it uses. Leave room under Lua 5.1's 60
# upvalues for the page's existing bindings and for changes in the emitter.
# The generator reserves D,F,J,L,M,N,W and uses i,m,p,r,s<n> and v<n>.
_HELPERS = """M.i32_load M.i32_store M.i64_load M.step M.i64_store M.i32_load8_u
M.i32_load16_u N.i64_xor M.i32_store8 N.i64 N.i32_and N.i32_xor M.f64_load
M.i32_store16 M.copy N.i64_shr_u N.i64_sub N.i32_lt_s N.i32_wrap_i64 N.i64_add
N.i32_gt_s N.i64_or N.i32_or N.i32_shr_s M.f64_store N.i64_and N.i64_shr_s
N.i64_extend_i32_s N.i32_ge_s N.i32_le_s M.i64_load32_u""".split()
_ALIASES = "ABCEGHIKOPQRSTUVXYZabcdeghojkln"
_CALLS = {key + "(": alias + "(" for key, alias in zip(_HELPERS, _ALIASES, strict=True)}
_CALL = re.compile(r"\b[MN]\.\w+\(")
BIND += f"local {','.join(_ALIASES)}={','.join(_HELPERS)}\n"
ESCAPES = tuple(chr(i) if 32 <= i < 127 and i not in (34, 92)
                else f"\\{i:03d}" for i in range(256))


def _chunks(m: Module):
    for pos, data in m.data:
        for i in range(0, len(data), 8192):
            s = "".join(ESCAPES[b] for b in data[i:i+8192])
            yield f'M.init({pos+i},"{s}")\n'
    for i, j in m.table.items():
        yield f"D.targets[{i}]={j}\nD.signatures[{i}]={m.type_ids[m.signatures[j]]}\n"
    # Rust emits many identical helpers. A body refers to functions by
    # absolute index and receives the seat's memory as its first argument.
    # Share its Lua closure while retaining every index for indirect calls.
    definitions = {}
    for i, body in enumerate(m.code):
        first = definitions.setdefault((m.type_ids[m.signatures[i]], body), i)
        if first != i:
            yield f"F[{i}]=F[{first}]\n"
            continue
        try:
            # Only rewrite emitted code. The initialized heap can contain
            # arbitrary strings, including exact copies of helper calls.
            for chunk in Output(Function(m, i)).chunks():
                yield _CALL.sub(lambda match: _CALLS.get(match[0], match[0]), chunk)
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
    abi = {"input": (1, 1), "decide": (1, 1), "output_len": (0, 1)}
    for name, sig in abi.items():
        ty = m.signatures[m.exports[name]] if name in m.exports else None
        if ty not in m.words_only or m.types[ty] != sig:
            raise ValueError(f"missing planner ABI or wrong signature: {name}")
    initial, maximum = m.memory
    exports = ",".join(f"{name}={m.exports[name]}" for name in abi)
    globals_ = "\n".join(f"m.g{i}={literal(value)}" for i, (_, value) in enumerate(m.globals))
    digest = hashlib.sha256(binary).hexdigest()
    payload = {f"{ROOT}{i:04d}.lua": page for i, page in enumerate(_pages(m))}
    includes = "\n".join(f'include("{name[:-4]}")' for name in payload)
    main = f"""-- Generated from the same planner used by the native decision worker.
CivvisPlanner=nil
local image={{module="{digest}"}}
local F,J,L,M,N,targets,signatures={{}},{{}},{{}},{{}},{{}},{{}},{{}}
local initial,maximum={initial},{maximum or 65536}
local exports={{{exports}}}
local function globals(m)
{globals_}
end
{(HERE / "Numbers.lua").read_text(encoding="utf-8")}
{(HERE / "Memory.lua").read_text(encoding="utf-8")}
{(HERE / "Runtime.lua").read_text(encoding="utf-8")}
CivvisPlannerImage={{F=F,J=J,L=L,M=M,N=N,targets=targets,signatures=signatures,pages=0}}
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
