"""Ahead-of-time compilation of the in-memory CIVVIS decision module to Lua 5.1."""
from __future__ import annotations

from collections import Counter
import hashlib
from itertools import pairwise
import re
from string import ascii_letters
import subprocess
import sys
from pathlib import Path

from .direct import bind_calls
from .emit import Output
from .literals import local_numbers
from .lower import I32, LIMIT, closing, lower, real
from .templates import share_bodies, share_jumps
from .wasm import Module

HERE = Path(__file__).resolve().parent
ROOT = "CivvisPlanner"
# Allow room for CRLF and keep below Civ VI's measured 1 MiB script limit.
MAX_SOURCE = 900_000
BIND = """local D=CivvisPlannerImage
local F,J,L,M,N,P,W,O=D.F,D.J,D.L,D.M,D.N,D.P,D.W,D.O
local floor,hL=math.floor,N.by_high
"""
# Keep the most frequent immutable helpers in page locals. Each translated
# function closes over just the ones it uses. Leave room under Lua 5.1's 60
# upvalues for the page's existing bindings and for changes in the emitter.
# The emitter itself uses D,F,J,L,M,N,O,P,W,m,n,ni,no,p,r,x,y,z and
# q,s,t,u,v,w with a number.
_HELPERS = """N.bxor N.bor N.band N.f64 M.tick M.copy M.load64 N.bits64 N.mul64
M.load32 M.store64 N.mul N.shr_s M.store32 N.shr_u64 M.indirect N.ctz64 N.clz
N.shl64 M.fill N.f32 M.step N.i64_trunc_sat_f64_s N.i32_trunc_sat_f64_s M.trap N.masked_xor
N.f64_abs M.load16 N.f64_floor N.f64_ceil N.f64_convert_i64_s N.i32_trunc_sat_f64_u""".split()
# Keep one letter on the four most common helpers. A register like v7 is
# used many more times than most helper calls in the complete engine.
_ALIASES = "A B hC hE G hH hI hK hQ hR hS hT hU hV hX hY hZ ha hb hc hd he hf hg h hh hA hB hD hF hG hJ".split()
_CALLS = {key + "(": alias + "(" for key, alias in zip(_HELPERS, _ALIASES, strict=True)}
# Give the registers that take up most of the text the remaining single
# letters. Do this after lowering and spilling so the compiler can still
# reason about register numbers. These are function locals, never upvalues.
_FREQUENT = """v2 v1 v3 s0 v4 q0 v0 v10 v5 v6 s1 q2 v7 q1 t1 v8 q3 q4 v9
v11 q6 q5 v12 v13 v14 t0 q7 s2 v15 v16 q8 v17 v18""".split()
# A letter suffix cannot collide with the emitter's decimal numbers.
_REGISTERS = {prefix + str(n): prefix + suffix
              for prefix in "qstvw" for n, suffix in enumerate(ascii_letters, 10)}
_REGISTERS.update(zip(_FREQUENT, "loqstuvw_ijkCEHIKQRSTUVXYZabcdefg", strict=True))
# Lua 5.1 folds these powers exactly when it compiles the page. Leave
# decimal fractions and the base of any other exponentiation alone.
_POWERS = {str(1 << n): f"2^{n}" for n in (16, 24, 31, 32)}
_SHORT = _CALLS | _REGISTERS | _POWERS
_TOKEN = re.compile(r"\b([MN]\.\w+\(|[qstuvw]\d+\b|(?<!\.)(?:" + "|".join(_POWERS) + r")\b(?!\.|\s*\^))")
_ASSIGN = re.compile(r"""(?m)^([a-zA-Z_][\w.\[\]+*/%-]*=)(\([^\n"']+\))$""")
_WORD_SLOT = re.compile(r"m\[\(([qstuvw]\d+|r\[\d+\])\+(\d+)\)/4\]")
# A pair of fields off one saved word address. On a miss the decoder reads
# them again, so take only these cheap, side-effect-free operands.
_DOUBLE = re.compile(r"\bN\.f64\((m\[(q\d+)(?:[+-]\d+)?\]),(m\[\2(?:[+-]\d+)?\])\)")
# Three of four calls to the word OR have a zero. Answer those in place. AND
# and XOR meet one less often: the same for them gained nothing.
_EITHER_ZERO = re.compile(r"\bN\.bor\(([qstvw]\d+),([qstvw]\d+)\)")
_OPERAND = re.compile(r"(?<=[,(])\(([\w\[\]+*/%^-]+)\)(?=[,)])")
BIND += f"local {','.join(_ALIASES)}={','.join(_HELPERS)}\n"

# Lua reads up to three decimal digits after a backslash. Only pad a numeric
# escape when the next byte is a literal digit.
_TEXT = {i: chr(i) for i in range(32, 127)}
_TEXT.update({7: r"\a", 8: r"\b", 9: r"\t", 10: r"\n", 11: r"\v", 12: r"\f", 13: r"\r", 34: r'\"', 92: r"\\"})
_ESCAPES = tuple(_TEXT.get(i, f"\\{i}") for i in range(256))
_BEFORE_DIGIT = tuple(_TEXT.get(i, f"\\{i:03d}") for i in range(256))


def _literal(data: bytes) -> str:
    return "".join((_BEFORE_DIGIT if 48 <= following <= 57 else _ESCAPES)[b]
                   for b, following in pairwise(data + b"\0"))


def _quoted(data: bytes) -> str:
    """JSON needs far fewer escapes inside single quotes than double quotes."""
    text = _literal(data)
    if data.count(b'"') > data.count(b"'"):
        # Every double quote has exactly one added backslash. Any preceding
        # literal backslashes already have their own escapes.
        return "'" + text.replace(r'\"', '"').replace("'", r"\'") + "'"
    return '"' + text + '"'


# Give frequent binary sequences two printable bytes in Lua source.
# Match runs and whole four-byte integers first. A short little-endian
# word, or even one byte needing a long decimal escape, can also save
# space. Each literal prefix has its own code. One substitution decodes
# all of them without interpreting any bytes it just produced.
# Fields and words in the embedded rules recur between data segments.
# None contains an escape prefix, so unmatched text can stay literal.
_TEXT = re.compile(rb'"\w+":(?:null|true|false|\[\]|\{\})?|[a-zA-Z_]{4,}')
_PREFIXES = b"~#|!^@;"
_RUN = re.compile(rb"\xff{64}|\xff{16}|\x00{64}|\x00{2,32}|\xff{2,8}|[\x01-\x33]\x00{3}"
                  rb"|[\x01-\x7f]\x00|[\x0e-\x1f\x7f-\xff" + _PREFIXES + rb"]|" + _TEXT.pattern)
_BLOCKS = ([b"\xff" * 64, b"\xff" * 16, bytes(64)]
           + [bytes(n) for n in range(2, 33)] + [b"\xff" * n for n in range(2, 9)]
           + [n.to_bytes(4, "little") for n in range(1, 52)]
           + [n.to_bytes(2, "little") for n in range(1, 128)]
           + [bytes([n]) for n in (*range(14, 32), *range(127, 256), *_PREFIXES)])
_CODES = [bytes([a, b]) for a in _PREFIXES for b in range(32, 127) if b not in b'"\\']
_PACK = dict(zip(_BLOCKS, _CODES[:len(_BLOCKS)], strict=True))


def _image(m: Module):
    """Expand the packed strings once while loading the pages. Every seat uses the same image."""
    # Rank by approximate bytes saved after the decoder's entry for the
    # original string. Keep the dictionary small even for long identifiers.
    counts = Counter(word for _, data in m.data for word in _TEXT.findall(data) if len(word) <= 64)
    savings = Counter({word: n * (len(word) - 2) - len(_literal(word)) - 10
                       for word, n in counts.items() if n > 1})
    free = _CODES[len(_PACK):]
    words = [word for word, gain in savings.most_common(len(free)) if gain > 0]
    codes = _PACK | dict(zip(words, free))
    ready = False
    # The engine has thousands of little segments. Keep each batch in write
    # order, starting at an absolute byte address followed by signed deltas.
    # Bound both the constructor and the size of the fragment on a Lua page.
    batch = []
    previous = size = 0
    for pos, data in m.data:
        for i in range(0, len(data), 8192):
            piece = data[i:i+8192]
            packed = _RUN.sub(lambda match: codes.get(match[0], match[0]), piece)
            # Compare the text the game reads, including decimal escapes.
            literal, encoded = _quoted(piece), _quoted(packed)
            plain = len(literal) <= len(encoded)
            if batch and (plain or len(batch) >= 256 or size >= MAX_SOURCE // 4):
                yield "M.packed{" + ",".join(batch) + "}\n"
                batch.clear()
                previous = size = 0
            if plain:
                yield f"M.init({pos+i},{literal})\n"
                continue
            if not ready:
                entries = ",".join(f'["{_literal(code)}"]="{_literal(block)}"'
                                   for block, code in codes.items())
                yield f"""do
local runs={{{entries}}}
function M.packed(parts)
    local a=0
    for i=1,#parts,2 do
        a=a+parts[i]
        M.init(a,(parts[i+1]:gsub("[{_PREFIXES.decode('ascii')}].",runs)))
    end
end
end
"""
                ready = True
            entry = f"{pos+i-previous},{encoded}"
            batch.append(entry)
            size += len(entry) + 1
            previous = pos + i
    if batch:
        yield "M.packed{" + ",".join(batch) + "}\n"


# Functions with a hand-written form in Natives.lua, or in Tape.lua for the
# long one that most modules have no use for, by the end of the symbol
# in the module's name section and their signature. A build without names, or a
# library that changed its mind, simply keeps the compiled form.
I = b"\x7f"
NATIVE = {
    "memchr": (re.compile(r"6memchr6memchr6memchr$|4core5slice6memchr14memchr_aligned$"), (I * 4, b"")),
    "memmem": (re.compile(r"6memmem8searcher(21searcher_kind_two_way|36searcher_kind_two_way_with_prefilter)$"),
               (I * 7, b"")),
    "link_words": (re.compile(r"6mirror15embedded_search10link_words$"), (I * 5, b"")),
    "line_break": (re.compile(r"6mirror15embedded_search10line_break$"), (I * 3, b"")),
    "memcmp": (re.compile(r"^memcmp$"), (I * 3, I)),
    "same_bytes": (re.compile(r"17civvis_foundation7specmap10same_bytes$"), (I * 4, I)),
    "planner_wdistance": (re.compile(r"17civvis_foundation3hex17planner_wdistance$"), (I * 5, I)),
    "roundf": (re.compile(r"^roundf$"), (b"\x7d", b"\x7d")),
    # Without its second argument when every caller passes the same one.
    "skip_to_escape": (re.compile(r"9SliceRead14skip_to_escape$"), (I * 2, b""), (I, b"")),
    "ignore_value": (re.compile(r"10serde_json2deINt\w*_12DeserializerNtNt\w*_4read7StrReadE12ignore_value"),
                     (I, I)),
    "is_utf8": (re.compile(r"13civvis_orders8embedded7is_utf8$"), (I * 2, I)),
    "json_tape": (re.compile(r"6mirror9json_tape3lay$"), (I * 6, I)),
}
# These hand what they do not expect to the compiled original.
WRAPPED = {"ignore_value", "is_utf8"}


def natives(m: Module) -> dict[int, str]:
    found = {}
    for i, name in m.names.items():
        if i < len(m.signatures):
            for key, (pattern, *signatures) in NATIVE.items():
                if pattern.search(name) and m.types[m.signatures[i]] in signatures:
                    found[i] = key
    return found


def reshaped(m: Module) -> list[str]:
    """The functions above that this build passes other arguments, and so runs
    in translated form. The answers stay right, only slower."""
    own = natives(m)
    names = {i: re.sub(r"(\.\d+)+$", "", name) for i, name in m.names.items()
             if i < len(m.signatures) and i not in own}
    return sorted({key for name in names.values() for key, (pattern, *_) in NATIVE.items() if pattern.search(name)})


def _ungroup(match: re.Match[str]) -> str:
    # Only remove parentheses around a complete single-target assignment.
    # In a return or a multiple assignment they can limit a call to one result.
    lhs, rhs = match.groups()
    if closing(rhs, 0) == len(rhs) - 1:
        return lhs + rhs[1:-1]
    return match[0]


def _word_slot(match: re.Match[str]) -> str:
    # Both the wasm32 address and its immediate offset are whole bytes.
    # Division by four is exact even if their sum goes past the memory.
    register, offset = match.groups()
    words, tail = divmod(int(offset), 4)
    return match[0] if tail else f"m[{register}/4+{words}]"


def _function_names(tokens: list[str]) -> dict[str, str]:
    """Reuse single letters whose usual registers are absent from this function."""
    used = Counter(tokens)
    free = [_REGISTERS[n] for n in reversed(_FREQUENT) if n not in used]
    if not free:
        return _SHORT
    # Only registers start with lowercase letters. Rank by bytes saved and
    # break ties in source order so identical functions still share a body.
    saving = {n: count * (len(_REGISTERS.get(n, n)) - 1)
              for n, count in used.items() if n[0].islower()}
    longer = sorted((n for n in saving if saving[n]), key=saving.get, reverse=True)
    return _SHORT | dict(zip(longer, free)) if longer else _SHORT


def _shorten(code: str) -> str:
    code = _WORD_SLOT.sub(_word_slot, code)
    # Positive zero and small integers have a zero low word. Lua's zero
    # is true, so it too wins the lookup. All other bit patterns go through
    # the ordinary decoder, including negative zero and subnormals.
    # Match the exact keys in Numbers.lua. A missing high word must
    # miss the table and reach the decoder's bounds check.
    code = _DOUBLE.sub(r"(\1==0 and hL[(\3 or -1)/8192] or \g<0>)", code)
    code = _EITHER_ZERO.sub(r"(\2==0 and \1 or \1==0 and \2 or N.bor(\1,\2))", code)
    # Split once for both counting and writing. The capturing group returns
    # the names, helper calls and powers in the odd slots.
    parts = _TOKEN.split(code)
    tokens = parts[1::2]
    names = _function_names(tokens) if code.startswith("F[") else _SHORT
    parts[1::2] = [names.get(token, token) for token in tokens]
    code = "".join(parts)
    # A complete arithmetic argument is already delimited. Keep grouping
    # around calls and varargs, which may yield multiple results.
    code = _OPERAND.sub(r"\1", code)
    return _ASSIGN.sub(_ungroup, code)


def _links(m: Module):
    """One compact run of function and signature numbers per contiguous span."""
    run = []
    start = 0
    for slot, index in sorted(m.table.items()):
        # Bound each constructor independently of the number of table entries.
        if run and (slot != start + len(run) or len(run) >= 1024):
            yield f"D.link({start},{{{','.join(run)}}})\n"
            run.clear()
        if not run:
            start = slot
        run.append(f"{index},{m.type_ids[m.signatures[index]]}")
    if run:
        yield f"D.link({start},{{{','.join(run)}}})\n"


def _functions(m: Module):
    own = natives(m)
    # Rust emits many identical helpers. A body refers to functions by
    # absolute index and receives the seat's memory as its first argument.
    # Share its Lua closure while retaining every index for indirect calls.
    definitions, tables = {}, {}
    for i, body in enumerate(m.code):
        if i in own and own[i] not in WRAPPED:
            yield f"F[{i}]=D.X.{own[i]}\n"
            continue
        first = definitions.setdefault((m.type_ids[m.signatures[i]], body), i)
        if first != i:
            yield f"F[{i}]=F[{first}]\n"
            if i in own:
                yield f"F[{i}]=D.X.{own[i]}(F[{i}])\n"
            continue
        try:
            # Only rewrite emitted code. The initialized heap can contain
            # arbitrary strings, including exact copies of helper calls.
            for chunk in share_jumps(Output(lower(m, i)).chunks(), tables):
                yield _shorten(chunk)
        except Exception as exc:
            raise ValueError(f"planner function {i} failed to compile: {exc}") from exc
        if i in own:
            yield f"F[{i}]=D.X.{own[i]}(F[{i}])\n"


_FUNCTION = re.compile(r"\bF\[(\d+)\]")


def _chunks(m: Module):
    yield from _image(m)
    if len(m.code) <= 10:
        yield from _functions(m)
    else:
        # Give the most frequent direct calls the shortest private slots.
        # Keep zero out of the hot set (Lua arrays start at one), and leave
        # the loader's exports and the indirect call table at their Wasm IDs.
        fixed = set(m.exports.values()) | set(m.table.values())
        slots = [i for i in range(1, len(m.code)) if i not in fixed]
        parts = list(_functions(m))
        uses = Counter(int(i) for part in parts for i in _FUNCTION.findall(part))
        ranked = sorted(slots, key=uses.get, reverse=True)
        names = {str(i): f"F[{slot}]" for i, slot in zip(ranked, slots) if i != slot}
        # Rewrite definitions, aliases, wrappers and calls together, before
        # template sharing can turn a function number into a parameter.
        for part in parts:
            yield _FUNCTION.sub(lambda m: names.get(m[1], m[0]), part)
    # Finalize aliases and native wrappers before resolving any indirect call.
    yield from _links(m)


# A direct call on its own line followed by unreachable, often a failed
# bounds check. The slot may be a template argument. Only take simple
# arguments so we cannot absorb another call or a result assignment.
_TRAP_CALL = re.compile(r"(?m)^F\[(\d+|K\d+)\]\((m(?:,[\w.,\[\]+*/%^-]+)?)\)\nh\(\)$")


# Arithmetic without calls or multiple results. A leading sum may lose
# its parentheses before another + or - (left associative) or a comparison.
# A product on the right of + or - binds more tightly than either one.
_ARITHMETIC = re.compile(r"\(([\w\[\]+*/%^-]+)\)(?=[\]),+*/%<>=~-])")


def _ungroup_term(match: re.Match[str]) -> str:
    code, body = match.string, match[1]
    at = match.start()
    if not at:
        return match[0]
    before, after = code[at - 1], code[match.end()]
    if before == " " and after in "<>=~":
        prefix = code[code.rfind("\n", 0, at) + 1:at]
        return body if prefix in ("if ", "elseif ") else match[0]
    # Start of an assignment, comparison, argument or array index.
    leading = before in "=(,["
    if leading and after in "+-<>=~":
        return body
    if "+" in body or "-" in body:
        return match[0]
    if leading and after in "*/%":
        return body
    if before in "+-" and after not in "*/%" and at > 1:
        previous = code[at - 2]
        if previous.isalnum() or previous in "_])":
            return body
    return match[0]


# The Lua 5.1 compiler folds these powers and differences to the original
# numbers. Only shorten whole operands. A product, a negative number or a
# power of the limit itself would need parentheses around the difference.
_LIMITS = {str((1 << bits) - n): f"2^{bits}-{n}" for bits in (31, 32) for n in (1, 2, 3)}
_LIMITS["9007199254740992"] = "2^53"
_LIMIT = re.compile(r"([=<>(,\[]|\b(?:and|or|return) )(" + "|".join(_LIMITS)
                    + r")(?=[),\]\n+-]| (?:and|or|then)\b|$)")


def _compact(code: str) -> str:
    """Compact generated code after choosing which functions share a body."""
    if '"' in code or "'" in code or "[[" in code or "--" in code:
        return code
    if "\nh()" in code:
        code = _TRAP_CALL.sub(r"h(\1,\2)", code)
    if "429496729" in code or "214748364" in code or "9007199254740992" in code:
        code = _LIMIT.sub(lambda m: m[1] + _LIMITS[m[2]], code)
    code = _ARITHMETIC.sub(_ungroup_term, code)
    code = local_numbers(code)
    # These delimiters already separate tokens. Keep whitespace between names
    # and numerals (e.g. 0 then) and the final newline of each fragment so
    # that search_helpers can still recognize standalone native bindings.
    code = code.replace(" (", "(").replace(") ", ")").replace("] ", "]").replace(" \n", "\n")
    return code[:-1].replace(")\n", ")").replace("]\n", "]") + code[-1:]


def _pages(m: Module):
    footer = "D.pages=D.pages+1\n"
    current, size = [BIND], len(BIND) + len(footer)
    parts = share_bodies(_chunks(m), MAX_SOURCE - size)
    for chunk in bind_calls(map(_compact, parts), MAX_SOURCE - size):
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
    return _render_validated(binary)


def _render_validated(binary: bytes) -> dict[str, str]:
    """Translate bytes already accepted by WebAssembly.Module in this build or reference test."""
    m = Module.read(binary)
    for name in reshaped(m):
        print("::warning title=A planner routine lost its Lua form::The compiler changed the arguments of "
              f"{name}. It runs translated and slower until NATIVE in tools/civ6_control/planner knows them.",
              file=sys.stderr, flush=True)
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
    includes = "\n".join(
        f'include("{name[:-4]}")\ncheckPage({n})' for n, name in enumerate(payload, 1)
    )
    main = f"""-- Generated from the same planner used by the native decision worker.
CivvisPlanner=nil
local image={{module="{digest}"}}
local F,J,L,M,N,P,W,O,X,targets,signatures={{}},{{}},{{}},{{}},{{}},{{}},{{}},{{}},{{}},{{}},{{}}
local initial,maximum={initial},{min(maximum or 65536, LIMIT // 65536)}
local exports={{{exports}}}
local function globals(m)
{globals_}
end
{(HERE / "Numbers.lua").read_text(encoding="utf-8")}
{(HERE / "Memory.lua").read_text(encoding="utf-8")}
{(HERE / "Runtime.lua").read_text(encoding="utf-8")}
{(HERE / "Natives.lua").read_text(encoding="utf-8")}
{(HERE / "Tape.lua").read_text(encoding="utf-8") if "json_tape" in natives(m).values() else ""}
CivvisPlannerImage={{F=F,J=J,L=L,M=M,N=N,P=P,W=W,O=O,X=X,pages=0,ready={{}}}}
function CivvisPlannerImage.link(slot,entries)
    for k=1,#entries,2 do
        targets[slot],signatures[slot]=F[entries[k]],entries[k+1]
        slot=slot+1
    end
end
local function checkPage(n)
    if CivvisPlannerImage.pages~=n then
        CivvisPlannerImage=nil
        error("missing CIVVIS planner page "..(n-1))
    end
end
{includes}
for i=1,#CivvisPlannerImage.ready do CivvisPlannerImage.ready[i]() end
CivvisPlannerImage.ready=nil
M.packed=nil
CivvisPlannerImage=nil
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
