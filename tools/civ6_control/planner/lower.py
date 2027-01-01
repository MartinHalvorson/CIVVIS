"""Lower validated wasm32 to a graph of Lua 5.1 basic blocks.

A 64-bit integer is two Lua numbers all the way through: two registers, two
arguments, two results. Nothing is boxed and no value is asked for its type.
The operand stack has a fixed height at every label, so its slots have fixed
names (s0, s1, ... and t0, t1, ... for high words). Between two labels a value
stays an expression for as long as nothing it reads can change.

Loads and stores whose encoding promises natural alignment index the word
table directly. The compiler emits a lower hint for a pointer it cannot vouch
for, and those take the helpers of Memory.lua. Bytes and half words claim
nothing of their record. A field some way from the pointer is still read as if
the record were aligned: `Function.guess` says when, and what happens if not.
"""
from __future__ import annotations

from functools import lru_cache
import math
import re
from dataclasses import dataclass, field

from .wasm import MEMORY, NUMERIC, Module, Reader

I32, I64, F32, F64 = 127, 126, 125, 124
W, S = 2**32, 2**31
EXACT = 2**53
LIMIT = 2**30        # the largest memory a seat gets
NONE = frozenset()
FAR = 2**50         # an address that leaves the %W to its reads stays within this
CLIMB = 8           # the most a counter goes up at a time
CLIMBED = W - 2**20
ANY = 0, W - 1, 0, NONE, NONE     # what is known of a local that nothing is known of
NAME = re.compile(r"\b[vwst]\d+\b")
WORD_READ = re.compile(r"m\[[^\[\]]*\]")      # a word of memory, taken as it is


def real(value: float) -> str:
    if math.isnan(value):
        return "(0/0)"
    if math.isinf(value):
        return "(-1/0)" if value < 0 else "(1/0)"
    if value == 0 and math.copysign(1, value) < 0:
        # A 5.1 chunk interns the constants +0 and -0 as the same table key.
        return "(-1/math.huge)"
    return f"({value!r})" if value < 0 else repr(value)


class Value:
    """One operand. `lo` is its text, `hi` the high word's for an i64."""
    __slots__ = ("ty", "lo", "hi", "deps", "mem", "top", "zeros", "cond", "wide", "htop", "sp", "split",
                 "low", "base", "when", "sites", "back", "modulo")

    def __init__(self, ty, lo, hi=None, *, deps=None, mem=False, top=W - 1, zeros=0, cond=None, wide=None,
                 htop=W - 1, sp=False, split=False, low=0, base=None, when=None, sites=NONE, back=False, modulo=None):
        self.ty, self.lo, self.hi = ty, lo, hi
        if deps is None:
            deps = frozenset(NAME.findall(lo + (" " + hi if hi else "")))
        self.deps = deps
        self.mem = mem        # reads memory or a global
        self.top = top        # largest value of an i32
        self.zeros = zeros    # low bits known to be zero
        self.cond = cond      # the condition, when lo is (cond and 1 or 0)
        self.wide = wide      # (least, greatest) when lo still needs %W
        self.htop = int(hi) if hi and hi.isdigit() else htop    # largest high word
        self.sp = sp          # the stack pointer, or a fixed distance from it
        self.split = split    # two words that need not lie in one aligned pair
        self.low = low        # least value of an i32
        self.base = base      # (local, distance), for that local plus a constant
        self.when = when      # what a condition says of locals: if it holds, if not
        self.sites = sites    # the assignments that left the %W to it
        self.back = back      # likely below zero, or no address at all
        self.modulo = modulo  # (k, expression, upper bound) equivalent only under a later %k

    @property
    def const(self):
        return int(self.lo) if self.ty == I32 and self.lo.isdigit() else None


def before_reduction(a: Value, b: Value, op: str) -> tuple[int, str, int] | None:
    """Postpone inner remainders in a sum or product known not to wrap.

    For example ((x%k)*y+z%k)%k can use (x*y+z)%k. Keep the original
    expression for every other use. The larger numerator must stay below
    2^52 so even a division one unit of the numerator short of the next
    multiple cannot round up to it in Lua's floor-based remainder.
    """
    first = a.modulo or b.modulo
    if first is None or a.wide or b.wide:
        return None
    k = first[0]

    def operand(v):
        return v.modulo[1:] if v.modulo and v.modulo[0] == k else (v.lo, v.top)

    x, u = operand(a)
    y, v = operand(b)
    top = u + v if op == "+" else u * v
    if top < EXACT // 2:
        return k, f"({x}{op}{y})", top
    return None


def word(n: int) -> Value:
    n %= W
    return Value(I32, str(n), deps=NONE, top=n, low=n, zeros=(n & -n).bit_length() - 1 if n else 32)


def simple(text: str) -> bool:
    return text.isdigit() or text.isidentifier()


def flag(cond: str, deps=None, mem=False, when=None) -> Value:
    return Value(I32, f"({cond} and 1 or 0)", deps=deps, mem=mem, top=1, cond=cond, when=when)


def learn(name: str, a: Value, b: Value):
    """What an unsigned comparison says of the locals in it, as (local, least,
    most): if it holds, and if it does not."""
    def of(v, low, top):
        return ((v.base[0], low, top),) if v.base and not v.base[1] else ()

    def less(x, y):
        return of(x, 0, y.top - 1) + of(y, x.low + 1, W - 1)

    def most(x, y):
        return of(x, 0, y.top) + of(y, x.low, W - 1)

    if name in ("eq", "ne"):
        same = of(a, b.low, b.top) + of(b, a.low, a.top)
        other = of(a, max(1, 1 << min(a.zeros, 31)), W - 1) if b.const == 0 else ()
        return (same, other) if name == "eq" else (other, same)
    if name in ("gt", "le"):
        a, b = b, a
    return (less(a, b), most(b, a)) if name in ("lt", "gt") else (most(b, a), less(a, b))


def within_facts(v: Value, facts) -> tuple[int, int]:
    """The least and most a value can be where these facts hold."""
    low, top = v.low, v.top
    for i, a, b in facts:
        if v.base == (i, 0) and max(low, a) <= min(top, b):
            low, top = max(low, a), min(top, b)
    return low, top


def refine(known: dict, facts=()) -> dict:
    """A copy of what is known of the locals, with some more facts."""
    known = dict(known)
    for i, low, top in facts:
        a, b, zeros, climb, sites = known.get(i, ANY)
        if not sites and max(a, low) <= min(b, top):      # else this way is never taken
            known[i] = max(a, low), min(b, top), zeros, climb, NONE
    return known


# a>b and a<b of the same two operands, as the difference of the two flags
THREE = re.compile(r"((?:[^<>|=~]|\|)+)>([^<>|=~]+)\|\1<\2")

INVERSE = {"==": "~=", "~=": "==", "<": ">=", ">=": "<", ">": "<=", "<=": ">"}
COMPARE = {"eq": "==", "ne": "~=", "lt": "<", "gt": ">", "le": "<=", "ge": ">="}
# Of two floats. Lua 5.1 says no to every comparison with a NaN but `~=`. The
# game's own Lua says yes to every one but `~=`. With its opposite beside it
# each holds in both exactly when WebAssembly's does.
REAL = {"eq": "({a}=={b} and not({a}<{b}))", "ne": "({a}~={b} or {a}<{b})",
        "lt": "({a}<{b} and not({a}>={b}))", "gt": "({a}>{b} and not({a}<={b}))",
        "le": "({a}<={b} and not({a}>{b}))", "ge": "({a}>={b} and not({a}<{b}))"}
ATOMIC = re.compile(r"[\w.%()\[\]/*+-]+(==|~=|<=|>=|<|>)[\w.%()\[\]/*+-]+")


# The word-at-a-time byte search in Rust's slice routines and iterators.
# Only match registers so a shorter evaluation cannot skip a load or a trap.
def _word_mask(name: str) -> str:
    return rf"N\.bor\(\(\(16843008-(?P<{name}>[vstw]\d+)\)%{W}\),(?P={name})\)"


_ONE = re.compile(rf"N\.band\({_word_mask('x')},2155905152\)")
_TWO = re.compile(rf"N\.band\(N\.band\({_word_mask('x')},{_word_mask('y')}\),2155905152\)")


def zero_byte_test(expr: str) -> str | None:
    """True when one or both words contain a zero byte."""
    match = _ONE.fullmatch(expr) or _TWO.fullmatch(expr)
    if not match:
        return None
    # (0x01010100 - x) | x has all four high bits set iff no byte is
    # zero. Each nonzero byte borrows into the next, so up to the first
    # zero we test (-byte) | byte. The mask for two words is their AND.
    tests = [f"({x}%256==0 or {x}%65536<256 or {x}%16777216<65536 or {x}<16777216)"
             for x in match.groups()]
    return tests[0] if len(tests) == 1 else f"({tests[0]} or {tests[1]})"


# Two short strings are often compared as (a XOR b) OR (c XOR d).
# Accept only whole words and the loads used for unaligned strings.
_WORD = r"(?:[vstw]?\d+|M\.load(?:16|32)\(m,[vstw]\d+(?:\+\d+)?\))"
_XOR = rf"N\.bxor\(({_WORD}),({_WORD})\)"
_PAIR = re.compile(rf"N\.bor\({_XOR},{_XOR}\)")
_ZERO_OR = re.compile(r"N\.bor\(([vstw]\d+),([vstw]\d+)\)")


def zero_word(text: str) -> str:
    """A cheaper expression with the same zeroes as the original word."""
    if text.startswith("N.bor(N.bxor(") and (pair := _PAIR.fullmatch(text)):
        return f"N.diff({','.join(pair.groups())})"
    if text.startswith("N.bor(") and (m := _ZERO_OR.fullmatch(text)):
        return f"{m[1]}+{m[2]}"
    return text


def zero_pair(lo: str, hi: str) -> str:
    """A high load or call must still wait for the low test.
    Four unsigned words sum to less than 2^34, exact in a Lua number.
    """
    # A 16-byte comparison against a constant. Only registers may be
    # tested twice. Check all four for a missing word before the first
    # comparison, just as both calls to N.diff would. Zero is true in Lua.
    if (low := _PAIR.fullmatch(lo)) and (high := _PAIR.fullmatch(hi)):
        values = low.groups() + high.groups()
        words, constants = values[::2], values[1::2]
        if all(map(NAME.fullmatch, words)) and all(map(str.isdigit, constants)):
            last = f"({' and '.join(words)} or M.trap())"
            same = " and ".join(f"{x}=={y}" for x, y in zip(words[:3], constants[:3]))
            return f"({last}=={constants[3]} and {same})"
    a = zero_word(lo)
    if hi == "0":
        return f"{a}==0"
    b = hi if "M.load" in hi else zero_word(hi)
    if (a != lo or simple(lo)) and (b != hi or simple(hi)):
        return f"{a}+{b}==0"
    return f"({a}==0 and {b}==0)"


def negate(cond: str) -> str:
    """The opposite. A comparison of floats stands in parentheses of its own:
    with a NaN neither it nor its opposite holds, so that one keeps a `not`."""
    if cond.startswith("not(") and closing(cond, 3) == len(cond) - 1:
        return cond[4:-1]
    if not (cond.startswith("(") and cond.endswith(")")):
        m = ATOMIC.fullmatch(cond)
        if m and cond.count("(") == cond.count(")") and len(re.findall(r"==|~=|<=|>=|<|>", cond)) == 1:
            return cond.replace(m[1], INVERSE[m[1]])
    return f"not({cond})"


def closing(text: str, i: int) -> int:
    """Where the parenthesis at i closes."""
    depth = 0
    for j in range(i, len(text)):
        depth += (text[j] == "(") - (text[j] == ")")
        if not depth:
            return j
    return -1


def runs(mask: int) -> list[tuple[int, int]]:
    """The groups of adjacent ones of a mask as (low bit, high bit + 1)."""
    out, i = [], 0
    while mask >> i:
        if mask >> i & 1:
            j = i
            while mask >> j & 1:
                j += 1
            out.append((i, j))
            i = j
        else:
            i += 1
    return out


def size_of(name: str) -> int:
    """The bytes a memory instruction reads or writes."""
    m = re.search(r"(?:load|store)(\d+)", name)
    return int(m[1]) // 8 if m else int(name[1:3]) // 8


@dataclass(eq=False, slots=True)
class Block:
    lines: list[str] = field(default_factory=list)
    # No successors for return or trap, one for jump, two for conditional,
    # otherwise a list of table targets including the default as last entry.
    targets: list[Block] = field(default_factory=list)
    condition: str = ""
    switch: bool = False
    count: int = 0
    loop: bool = False
    depth: int = 0       # how many loops it stands in
    untold: int = 0      # work that the loop around it has to tell of
    index: int = -1
    reads: int = 0       # the locals it reads before it writes them, as bits
    writes: int = 0


@dataclass(slots=True)
class Label:
    op: int
    height: int
    result: int          # its type, or 0
    end: Block
    head: Block | None = None
    other: Block | None = None
    reachable: bool = False
    types: tuple = ()
    known: dict | None = None        # what holds on every way to its end
    skipped: dict | None = None      # the same for the other branch of an if
    start: int = 0                   # where a loop begins in the code
    back: dict | None = None         # what holds on every way back to a loop


@dataclass(slots=True)
class Fact:
    """What holds for every value a local ever has."""
    top: int = 0
    zeros: int = 32
    htop: int = 0
    sp: bool = True
    set: bool = False

    def join(self, new: Fact) -> Fact:
        """What holds for both. A bound that has to grow is given up at once."""
        return Fact(self.top if new.top <= self.top else W - 1, min(self.zeros, new.zeros),
                    self.htop if new.htop <= self.htop else W - 1, self.sp and new.sp, self.set or new.set)


def both_ways(one: dict, other: dict) -> dict:
    """What holds of the locals whichever of two ways was taken. One that may
    still wait for its %W does so afterwards."""
    out = {}
    for i, k in one.items():
        o = other.get(i)
        if o is k:
            out[i] = k
        elif o or k[4]:
            a, b, c, s, x = k
            d, e, f, t, y = o or ANY
            out[i] = min(a, d), max(b, e), min(c, f), s & t if s and t else NONE, x | y if x or y else NONE
    for i in other.keys() - one.keys():
        if other[i][4]:
            out[i] = min(other[i][0], 0), max(other[i][1], W - 1), 0, NONE, other[i][4]
    return out


def widened(old: dict, new: dict) -> dict:
    """`new` on top of `old`, with bounds that move only a few times."""
    out = {}
    for i, k in both_ways(old, new).items():
        if k is not old[i]:
            low, top, zeros, climb, _ = k
            a, b, *_ = old[i]
            if low < a:
                low = next((n for n in (S, 256, 16, 4, 1) if n <= low), 0)
            k = low, top if top <= b or top == CLIMBED else W - 1, zeros, climb, NONE
        out[i] = k
    return out


def needed(fn: Function) -> dict[int, int]:
    """The locals that are still read from where each loop begins, as bits."""
    live = [b.reads for b in fn.blocks]
    changed = True
    while changed:
        changed = False
        for b in reversed(fn.blocks):
            later = 0
            for t in b.targets:
                if t.index >= 0:
                    later |= live[t.index]
            now = b.reads | later & ~b.writes
            if now != live[b.index]:
                live[b.index] = now
                changed = True
    return {start: live[b.index] for start, b in fn.begins.items()}


PASSES = 24         # over one function, until what they take for granted holds


def lower(module: Module, index: int) -> Function:
    """Lower a function, then again with what its own assignments and loops showed.

    A pass takes some things for granted: what every value of a local keeps to
    (`Fact`), and what holds where a loop begins. The first is unknown at first,
    the second is what holds on the way into the loop. If all assignments and
    all ways back in the pass keep to that it is proved, one step of the program
    after the other. If not, the next pass takes less for granted.

    What a proved pass showed may be stricter still, so one more pass starts
    from there and has to prove it again. That one also leaves the %W of an
    address to the reads that use it, once it is clear that nothing else does."""
    fn = Function(module, index)
    if len(fn.types) == fn.params and not fn.heads:
        return fn
    live, strict, proved = needed(fn), None, None
    for _ in range(PASSES):
        if fn.bad:
            strict |= fn.bad
            facts, heads = fn.facts, fn.assumed
        else:
            facts, heads = fn.weaker()
            if (facts, heads) == (fn.facts, fn.assumed):
                if proved or (fn.seen, fn.starts()) == (facts, heads):
                    return fn
                proved, strict = fn, set()
                facts, heads = fn.seen, fn.starts()
        fn = Function(module, index, facts, heads, live, strict)
    if proved:
        return proved
    # Take nothing for granted where a loop begins.
    nothing = {start: {} for start in fn.heads}
    return Function(module, index, Function(module, index, None, nothing).seen, nothing)


@lru_cache(maxsize=512)
def local_names(i: int) -> tuple[str, str, frozenset[str], frozenset[str]]:
    """Register text and dependencies are immutable across functions."""
    lo, hi = f"v{i}", f"w{i}"
    return lo, hi, frozenset((lo,)), frozenset((lo, hi))


@lru_cache(maxsize=256)
def slot_names(i: int) -> tuple[str, str, frozenset[str], frozenset[str]]:
    """Only the names and dependency sets are shared. Each slot still gets a fresh Value."""
    lo, hi = f"s{i}", f"t{i}"
    return lo, hi, frozenset((lo,)), frozenset((lo, hi))


class Function:
    def __init__(self, module: Module, index: int, facts: list[Fact] | None = None, heads: dict | None = None,
                 live: dict | None = None, strict: set[int] | None = None):
        self.facts = facts
        # The locals each loop needs from before, once that is known. With a set
        # of exceptions an assignment may leave the %W to the reads of the memory
        # that use it. `bad` finds those with some other use, for the next pass.
        self.live, self.strict = live, strict
        self.bad: set[int] = set()
        # What is taken for granted where each loop begins, by its place, and
        # what holds on the way into it and on the ways back.
        self.assumed: dict[int, dict] = dict(heads or {})
        self.heads: dict[int, tuple[dict, dict | None]] = {}
        self.begins: dict[int, Block] = {}
        self.open_loops = 0
        # What memory accesses, comparisons and assignments up to here say of
        # an i32 local's present value: least, most, low bits that are zero.
        # Last the counters it follows: (loop, local) for what that local was where
        # the loop began, plus a few small steps.
        self.known: dict[int, tuple[int, int, int, frozenset, frozenset]] = {}
        self.module = module
        self.index = index
        params, results = module.types[module.signatures[index]]
        self.param_types = params
        self.result = results[0] if results else 0
        self.params = len(params)
        self.types = list(params)
        self.seen: list[Fact] = []
        self.names: set[str] = set()     # every register besides the parameters
        self.temps = False
        self.blocks: list[Block] = []
        self.stack: list[Value] = []
        self.labels: list[Label] = []
        self.here: Block | None = None
        self.r = Reader(module.code[index])
        self.read()

    def starts(self) -> dict[int, dict]:
        """What was seen to hold where each loop begins.

        A counter that starts in the lower half and only goes up, by a little
        at a time, would take over 2**28 rounds to reach the end of 32 bits.
        No turn has time for a hundredth of them."""
        out = {}
        for start, (into, back) in self.heads.items():
            out[start] = known = into if back is None else both_ways(into, back)
            for i, (low, top, zeros, climb, _) in known.items():
                if top > CLIMBED and into[i][1] <= S and (start, i) in back[i][3]:
                    known[i] = low, CLIMBED, zeros, climb, NONE
        return out

    def weaker(self) -> tuple[list[Fact], dict[int, dict]]:
        """What this pass took for granted, as far as it holds."""
        facts = self.facts and [f.join(s) for f, s in zip(self.facts, self.seen)]
        return facts, {start: widened(self.assumed[start], known) for start, known in self.starts().items()}

    # Registers and slots

    def local(self, i: int) -> Value:
        # Also one that is only ever read: the compiler does that for a value
        # it does not care about, and it has to be declared.
        lo, hi, single, pair = local_names(i)
        self.names.add(lo)
        self.here.reads |= 1 << i & ~self.here.writes
        # An incoming argument has no whole-function bound. A dominating
        # assignment or comparison can still narrow it on this path.
        fact = None
        if i >= self.params:
            seen = self.seen[i]
            if not seen.set:
                seen.sp = False
            if self.facts:
                fact = self.facts[i]
        if self.types[i] == I64:
            if fact and fact.htop == 0:
                return Value(I64, lo, "0", deps=single, top=fact.top)
            self.names.add(hi)
            v = Value(I64, lo, hi, deps=pair)
            if fact:
                v.top, v.htop = fact.top, fact.htop
            return v
        v = Value(self.types[i], lo, deps=single)
        if v.ty == I32:
            v.base = i, 0
            if fact:
                v.top, v.zeros, v.sp = fact.top, fact.zeros, fact.sp and fact.set
            bounds = self.known.get(i)
            if bounds is not None:
                low, top, zeros, _, sites = bounds
                if sites:
                    v.wide, v.zeros, v.sites, v.top, v.sp = (low, top), zeros, sites, W - 1, False
                    return v
                if top < v.top:
                    v.top = top
                if zeros > v.zeros:
                    v.zeros = zeros
                v.low = low if low < v.top else v.top
        return v

    def proved(self, a: Value, offset: int, size: int, hint: int) -> None:
        """An access that did not trap says where the local it went through
        points: inside the memory, and at a word if the access was one."""
        if a.base is None:
            return
        i, n = a.base
        low, top, zeros, climb, sites = self.known.get(i, ANY)
        if sites:
            return
        if -S <= n <= 0:
            low, top = max(low, -n), max(0, min(top, LIMIT - offset - size - n))
        if hint >= 2 and (n + offset) % 4 == 0:
            zeros = max(zeros, 2)
        self.known[i] = min(low, top), top, zeros, climb, NONE

    def meet(self, label: Label, known: dict) -> None:
        """One more way to the end of a label: only what holds on all stays."""
        label.known = known if label.known is None else both_ways(label.known, known)

    def settled(self, known: dict, start: int) -> dict:
        """What is known, on the way to where a loop begins, of the locals it
        needs. An address that is one of them has to do its %W before."""
        if self.live is None:
            return known
        live = self.live[start]
        for i, k in known.items():
            if k[4] and live >> i & 1:
                self.bad |= k[4]
        return {i: k for i, k in known.items() if live >> i & 1 and not k[4]}

    def slot(self, i: int, ty: int) -> Value:
        lo, hi, single, pair = slot_names(i)
        self.names.add(lo)
        if ty == I64:
            self.names.add(hi)
            return Value(I64, lo, hi, deps=pair)
        return Value(ty, lo, deps=single)

    def emit(self, line: str) -> None:
        self.here.lines.append(line)

    def start(self, block: Block, types) -> None:
        self.here = block
        block.depth = self.open_loops
        block.index = len(self.blocks)
        self.blocks.append(block)
        self.stack = [self.slot(i, ty) for i, ty in enumerate(types)]

    def clear(self, i: int) -> None:
        """Before slot i is written: whoever below still reads it moves out."""
        if i == 0:
            return
        _, _, _, pair = slot_names(i)
        for q in range(min(i, len(self.stack))):
            if not pair.isdisjoint(self.stack[q].deps):
                self.spill(q)

    def norm(self, v: Value) -> Value:
        """The value itself, for one still waiting for its %W."""
        if v.wide:
            v.lo = f"({v.lo}%{W})"
            v.back = v.wide[1] <= 0      # it was below zero, so it is near the end now
            v.wide = None
            if v.sites:
                self.bad |= v.sites
                v.sites, v.base = NONE, None
            v.low, v.top = 0, W - 1
        return v

    def assign(self, lo: str, hi: str | None, v: Value) -> None:
        self.norm(v)
        if hi and lo[0] == "v" and self.facts:
            i = int(lo[1:])
            if i >= self.params and self.facts[i].htop == 0:
                hi, v = None, Value(I64, v.lo, None, deps=v.deps)
        if hi is None:
            if v.lo != lo:
                self.emit(f"{lo}={v.lo}")
            return
        a, b = v.lo != lo, v.hi != hi
        if a and b:
            if lo not in NAME.findall(v.hi):
                self.emit(f"{lo}={v.lo}")
                self.emit(f"{hi}={v.hi}")
            elif hi not in NAME.findall(v.lo):
                self.emit(f"{hi}={v.hi}")
                self.emit(f"{lo}={v.lo}")
            else:
                self.emit(f"{lo},{hi}={v.lo},{v.hi}")
        elif a:
            self.emit(f"{lo}={v.lo}")
        elif b:
            self.emit(f"{hi}={v.hi}")

    def spill(self, i: int) -> None:
        v = self.stack[i]
        slot = self.slot(i, v.ty)
        if v.lo == slot.lo and v.hi == slot.hi:
            return
        self.clear(i)
        self.assign(slot.lo, slot.hi, v)
        slot.top, slot.low, slot.zeros, slot.htop, slot.sp = v.top, v.low, v.zeros, v.htop, v.sp
        self.stack[i] = slot

    def sync(self) -> None:
        for i in range(len(self.stack)):
            self.spill(i)

    def atom(self, k: int) -> Value:
        """The k-th operand from the top as a name or constant, to be read twice."""
        i = len(self.stack) - k
        v = self.norm(self.stack[i])
        if not simple(v.lo) or (v.hi is not None and not simple(v.hi)):
            self.spill(i)
        return self.stack[i]

    def settle(self) -> None:
        """Values read from memory have to be taken before a write or a call."""
        for i, v in enumerate(self.stack):
            if v.mem:
                self.spill(i)

    def push(self, v: Value) -> None:
        self.stack.append(v)
        if len(v.lo) + len(v.hi or "") > 180:
            self.spill(len(self.stack) - 1)

    def result_slot(self, ty: int) -> Value:
        """The next slot as the destination of statements."""
        i = len(self.stack)
        self.clear(i)
        return self.slot(i, ty)

    # Control

    def edge(self, depth: int, facts=()) -> Block:
        target = self.labels[-1-depth]
        if target.op == 3:
            known = refine(self.settled(self.known, target.start), facts)
            target.back = known if target.back is None else both_ways(target.back, known)
            return target.head
        target.reachable = True
        self.meet(target, refine(self.known, facts))
        if target.result and target.height + 1 != len(self.stack):
            a, b = self.slot(target.height, target.result), self.stack[-1]
            lines = [f"{a.lo}={b.lo}"]
            if a.hi:
                lines.append(f"{a.hi}={b.hi}")
            move = Block(lines, [target.end], depth=self.here.depth)
            move.index = len(self.blocks)
            self.blocks.append(move)
            return move
        return target.end

    def test(self, v: Value) -> str:
        if v.cond:
            return v.cond
        return zero_word(self.norm(v).lo) + "~=0"

    @staticmethod
    def says(v: Value):
        """What it says of locals that a value is not zero, and that it is."""
        if v.when:
            return v.when
        if v.cond is None and v.base and not v.base[1]:
            return learn("ne", v, word(0))
        return (), ()

    def condition(self) -> Value:
        """The operand on top, read only after the ones below went to their slots.
        That cannot change it: a value reads slots from its own place upwards."""
        c = self.norm(self.stack.pop())
        if any(n[0] in "st" and int(n[1:]) < len(self.stack) for n in c.deps):
            raise AssertionError("a condition reads a slot below its own")
        return c

    def branch(self, op: int) -> None:
        r = self.r
        if op == 14:
            depths = [r.leb() for _ in range(r.leb() + 1)]
        elif op == 15:
            depths = [len(self.labels) - 1]
        else:
            depths = [r.leb()]
        if self.here is None:
            return
        yes = no = ()
        if op in (13, 14):
            c = self.condition()
            self.here.condition = c.lo if op == 14 else self.test(c)
            if op == 13:
                yes, no = self.says(c)
        self.sync()
        self.here.targets = [self.edge(d, yes) for d in depths]
        self.here.switch = op == 14
        if op == 13:
            types = [v.ty for v in self.stack]
            after = Block()
            self.here.targets.append(after)
            self.start(after, types)
            self.known = refine(self.known, no)
        else:
            self.here = None

    def open(self, op: int) -> None:
        ty = self.r.byte()
        if ty not in (64, 124, 125, 126, 127):
            raise ValueError(f"unsupported block type {ty:#x}")
        condition = ""
        yes = no = ()
        if self.here and op == 4:
            c = self.condition()
            condition = self.test(c)
            yes, no = self.says(c)
        label = Label(op, len(self.stack), 0 if ty == 64 else ty, Block())
        self.labels.append(label)
        if op == 3:
            # Balance the end of an unreachable loop too.
            self.open_loops += 1
        if self.here is None:
            return
        if op != 2:
            self.sync()
        label.types = tuple(v.ty for v in self.stack)
        if op == 2:
            return
        if op == 3:
            label.head = Block(loop=True)
            self.here.targets = [label.head]
            self.start(label.head, label.types)
            # The loop may come back with another value in what it writes.
            label.start = self.r.pos
            self.begins[label.start] = label.head
            self.known = self.settled(self.known, label.start)
            self.heads[label.start] = self.known, None
            # What comes in now may be less than what was taken for granted.
            known = self.assumed.get(label.start)
            self.assumed[label.start] = known = self.known if known is None else widened(known, self.known)
            self.known = {i: (a, b, c, s | {(label.start, i)}, NONE) for i, (a, b, c, s, _) in known.items()}
        elif op == 4:
            self.here.condition = condition
            then, label.other = Block(), Block()
            self.here.targets = [then, label.other]
            self.start(then, label.types)
            self.known, label.skipped = refine(self.known, yes), refine(self.known, no)

    def close(self, op: int) -> None:
        label = self.labels[-1]
        if self.here:
            if len(self.stack) != label.height + bool(label.result):
                raise ValueError(f"invalid stack height {len(self.stack)} at end of block {label}")
            self.sync()
            label.reachable = True
            self.here.targets = [label.end]
            self.meet(label, self.known)
        self.here = None
        if op == 5:
            if label.other is not None:
                self.start(label.other, label.types)
                self.known = label.skipped
                label.other = None
            return
        self.labels.pop()
        if label.op == 3:
            self.open_loops -= 1
            if label.head:
                self.heads[label.start] = self.heads[label.start][0], label.back
        if label.other is not None:
            label.other.targets = [label.end]
            label.other.depth = self.open_loops
            label.other.index = len(self.blocks)
            self.blocks.append(label.other)
            label.reachable = True
            self.meet(label, label.skipped)
        if label.reachable:
            self.start(label.end, label.types + ((label.result,) if label.result else ()))
            self.known = dict(label.known)

    def invoke(self, indirect: bool) -> None:
        r = self.r
        index = r.leb()
        if indirect:
            r.check(r.leb(), 0)
        if self.here is None:
            return
        sig = index if indirect else self.module.signatures[index]
        params, results = self.module.types[sig]
        if indirect:
            self.norm(self.stack[-1])
            target = self.stack.pop()
        args = []
        n = len(params)
        for v in self.stack[len(self.stack)-n:] if n else []:
            self.norm(v)
            args.append(v.lo)
            if v.hi is not None:
                args.append(v.hi)
        if n:
            del self.stack[-n:]
        # Whatever is still on the stack must not see what the callee writes.
        self.settle()
        fn = f"F[{index}]"
        if indirect:
            fn = f"M.indirect({target.lo},{self.module.type_ids[sig]})"
        call = f"{fn}({','.join(['m'] + args)})"
        if results:
            out = self.result_slot(results[0])
            self.emit((out.lo if out.hi is None else out.lo + "," + out.hi) + "=" + call)
            self.stack.append(out)
        else:
            self.emit(call)

    # Memory

    def leaves(self, v: Value) -> bool:
        """Whether a value may be an address that leaves its %W to the reads."""
        return bool(self.strict is not None and v.wide and not v.back and -FAR < v.wide[0] and v.wide[1] < FAR)

    def pointer(self, k: int, load=False) -> Value:
        """The k-th operand as an address. A small distance from a value needs
        no %W: past either end of the memory there is nothing to reach, and the
        lowest pages are the far end of the stack."""
        v = self.stack[len(self.stack) - k]
        if v.wide and not v.sites and v.wide[1] - v.wide[0] < W and abs(v.wide[0]) <= 65536:
            v.wide = None
            v.low, v.top = 0, W - 1
        if load and (v.sites or self.leaves(v)):
            v.wide = None
            v.low, v.top = 0, W - 1
            if not v.sites:
                v.base = None
        return self.norm(v)

    def address(self, v: Value, offset: int) -> str:
        """Byte address as text. wasm adds the offset without wrapping."""
        if v.const is not None:
            return str(v.const + offset)
        return f"{v.lo}+{offset}" if offset else v.lo

    @staticmethod
    def index_of(address: str) -> str:
        if address.isdigit() and int(address) % 4 == 0:
            return str(int(address) // 4)
        if address[0] == "(" and closing(address, 0) == len(address) - 1:
            return f"{address}/4"
        return f"({address})/4" if not simple(address) else f"{address}/4"

    def memory(self, op: int) -> None:
        hint = self.r.leb()
        offset = self.r.leb()
        if self.here is None:
            return
        name = MEMORY[op - 0x28]
        if op >= 0x36:
            self.store(name, hint, offset)
        else:
            self.load(name, hint, offset)

    def load(self, name: str, hint: int, offset: int) -> None:
        ty = {"i32": I32, "i64": I64, "f32": F32, "f64": F64}[name[:3]]
        what = name[4:]
        self.proved(self.pointer(1, True), offset, size_of(name), hint)
        word = hint >= 2
        if not word:
            field = self.guess(self.stack[-1], offset, 32, 0 if hint else 16)
            word = field is not None and field[1] == 0
        if what == "load" and ty in (I64, F64):
            if word:
                a = self.atom(1)
                self.stack.pop()
                lo = f"m[{self.index_of(self.address(a, offset))}]"
                hi = f"m[{self.index_of(self.address(a, offset + 4))}]"
                if ty == I64:
                    self.push(Value(I64, lo, hi, deps=a.deps, mem=True, split=hint < 3))
                else:
                    self.push(Value(F64, f"N.f64({lo},{hi})", deps=a.deps, mem=True, split=hint < 3))
                return
            a = self.stack.pop()
            text = self.address(a, offset)
            if ty == I64:
                out = self.result_slot(I64)
                self.emit(f"{out.lo},{out.hi}=M.load64(m,{text})")
                self.stack.append(out)
            else:
                self.push(Value(F64, f"N.f64(M.load64(m,{text}))", deps=a.deps, mem=True))
            return
        a = self.stack.pop()
        text = self.address(a, offset)
        mem = dict(deps=a.deps, mem=True)
        if what in ("load", "load32_u", "load32_s"):
            lo = f"m[{self.index_of(text)}]" if word else f"M.load32(m,{text})"
            if ty == F32:
                self.push(Value(F32, f"N.f32_bits({lo})", **mem))
                return
            v = Value(I32, lo, **mem)
        else:
            bits = int(what[4:].split("_")[0])
            if bits == 8 or hint or self.guess(a, offset, bits):
                v = self.narrow(a, offset, bits)
            else:
                v = Value(I32, f"M.load16(m,{text})", top=65535, **mem)
            if what.endswith("_s"):
                self.stack.append(v)
                v = self.atom(1)
                self.stack.pop()
                v = self.extended(v, bits)
        if ty == I64:
            signed = what.endswith("_s")
            if signed:
                self.stack.append(v)
                v = self.atom(1)
                self.stack.pop()
                v = Value(I64, v.lo, f"({v.lo}>={S} and {W-1} or 0)", deps=v.deps)
            else:
                v = Value(I64, v.lo, "0", deps=v.deps, mem=v.mem, top=v.top)
        self.push(v)

    @staticmethod
    def extended(v: Value, bits: int) -> Value:
        """The sign of a byte or half word in a register, spread to all 32 bits."""
        half = 1 << (bits - 1)
        if v.top < half:
            return v
        return Value(I32, f"({v.lo}>={half} and {v.lo}+{W - 2 * half} or {v.lo})", deps=v.deps, mem=v.mem)

    @staticmethod
    def within(a: Value, offset: int) -> int | None:
        """Which byte of its word an address means, when that is known."""
        if a.const is not None:
            return (a.const + offset) % 4
        return offset % 4 if a.zeros >= 2 else None

    @staticmethod
    def guess(a: Value, offset: int, bits: int, least: int = 16) -> tuple[str, int] | None:
        """The word that holds a field and which of its bytes, if the pointer
        to the record is aligned. A wrong guess is only slow: the index then has
        a fraction, and `Memory.lua` reads the word that starts there. Bytes at
        the start of a text come at any alignment, so the field has to lie
        `least` bytes from its pointer."""
        if a.base is not None:
            name, far = local_names(a.base[0])[0], a.base[1] + offset
        elif WORD_READ.fullmatch(a.lo):
            name, far = a.lo, offset
        else:
            return None
        t = far % 4
        if not least <= far <= 65536 or 8 * t + bits > 32:
            return None
        return f"{name}+{far - t}" if far > t else name, t

    def narrow(self, a: Value, offset: int, bits: int) -> Value:
        """A byte, or a half word in one piece, taken out of its word."""
        size = 1 << bits
        t = self.within(a, offset)
        if t is not None:
            where = self.address(a, offset - t)
        elif field := self.guess(a, offset, bits, 4 if bits == 16 else 16):
            where, t = field
        if t is not None:
            w = f"m[{self.index_of(where)}]"
            if t == 0:
                return Value(I32, f"({w}%{size})", deps=a.deps, mem=True, top=size - 1)
            low = 1 << 8 * t
            self.temps = True
            out = self.result_slot(I32)
            self.emit(f"y={w}")
            self.emit(f"{out.lo}=({'y' if low * size == W else f'y%{low * size}'}-y%{low})/{low}")
        else:
            self.temps = True
            out = self.result_slot(I32)
            q = self.address(a, offset)
            if not simple(q):
                self.emit(f"x={q}")
                q = "x"
            self.emit(f"z={q}%4")
            self.emit(f"y=m[({q}-z)/4]")
            if bits == 16:
                # A naturally aligned half word starts at byte zero or two.
                # Lua treats zero as true, so even a zero low half wins here.
                self.emit(f"{out.lo}=z==0 and y%65536 or (y-y%65536)/65536")
            else:
                self.emit("z=W[z]")
                self.emit(f"{out.lo}=(y-y%z)/z%{size}")
        out.top = size - 1
        return out

    def store_narrow(self, a: Value, offset: int, bits: int, v: Value) -> None:
        """Puts a byte, or a half word in one piece, into its word."""
        size = 1 << bits
        value = v.lo if not v.wide and v.top < size else f"{v.lo}%{size}"
        t = self.within(a, offset)
        self.temps = True
        if t is not None:
            i = self.index_of(self.address(a, offset - t))
            if not i.isdigit():
                self.emit(f"z={i}")
                i = "z"
            low, high = 1 << 8 * t, (1 << 8 * t) * size
            more = "" if value == "0" else f"+{value}" if t == 0 else f"+{value}*{low}"
            if high == W:
                self.emit(f"m[{i}]=m[{i}]%{low}{more}")
                return
            self.emit(f"y=m[{i}]")
            self.emit(f"m[{i}]=y-y%{high}{more}" + (f"+y%{low}" if t else ""))
            return
        q = self.address(a, offset)
        if not simple(q):
            self.emit(f"x={q}")
            q = "x"
        self.emit(f"z={q}%4")
        self.emit(f"x=({q}-z)/4")
        if bits == 16 and self.here.depth and simple(v.lo):
            # An aligned half word starts in byte 0 or 2. Preserve the other
            # half with one remainder. Limit the extra code to loops.
            self.emit("y=m[x]")
            if value == "0":
                self.emit("m[x]=z==0 and y-y%65536 or y%65536")
            else:
                self.emit(f"if z==0 then m[x]=y-y%65536+{value} else m[x]=y%65536+{value}*65536 end")
            return
        self.emit("z=W[z]")
        self.emit("y=m[x]")
        self.emit(f"m[x]=y-y%(z*{size})" + ("" if value == "0" else f"+{value}*z") + "+y%z")

    def store(self, name: str, hint: int, offset: int) -> None:
        ty = {"i32": I32, "i64": I64, "f32": F32, "f64": F64}[name[:3]]
        what = name[4:]
        narrow = what == "store8" or what == "store16" and hint
        if not narrow:
            self.norm(self.stack[-1])
        self.proved(self.pointer(2), offset, size_of(name), hint)
        if what == "store" and ty in (I64, F64):
            if self.stack[-1].mem and (hint < 3 or self.stack[-1].split):
                self.spill(len(self.stack) - 1)     # the words could overlap
            if hint >= 2:
                a = self.atom(2)
            v = self.stack.pop()
            a = self.stack.pop()
            self.settle()
            lo, hi = v.lo, v.hi
            if ty == F64:
                m = re.fullmatch(r"N\.f64\((m\[[^\[\]]*\]),(m\[[^\[\]]*\])\)", v.lo)
                if m:
                    lo, hi = m[1], m[2]            # a move, no need for the number
                else:
                    self.temps = True
                    self.emit(f"x,y=N.bits64({v.lo})")
                    lo, hi = "x", "y"
            if hint >= 2:
                self.emit(f"m[{self.index_of(self.address(a, offset))}]={lo}")
                self.emit(f"m[{self.index_of(self.address(a, offset + 4))}]={hi}")
            else:
                self.emit(f"M.store64(m,{self.address(a, offset)},{lo},{hi})")
            return
        v = self.stack.pop()
        a = self.stack.pop()
        self.settle()
        if narrow:
            self.store_narrow(a, offset, int(what[5:]), v)
            return
        text = self.address(a, offset)
        lo = f"N.bits32({v.lo})" if ty == F32 else v.lo
        if what in ("store", "store32"):
            if hint >= 2:
                self.emit(f"m[{self.index_of(text)}]={lo}")
            else:
                self.emit(f"M.store32(m,{text},{lo})")
        else:
            self.emit(f"M.{what}(m,{text},{lo})")

    # Arithmetic

    def binary32(self, op: str) -> None:
        """An i32 operation on the two topmost values."""
        a, b = self.stack[-2], self.stack[-1]
        if a.const is not None and b.const is None and op in ("add", "mul", "and", "or", "xor", "eq", "ne"):
            self.stack[-2], self.stack[-1] = b, a
            # Their slots are swapped as well, so keep them out of the way.
            a, b = self.stack[-2], self.stack[-1]
        k = b.const
        if a.const is not None and k is not None:
            r = fold(op, a.const, k)
            if r is not None:
                del self.stack[-2:]
                self.push(word(r))
                return
        deps, mem = a.deps | b.deps, a.mem or b.mem

        def done(text, **more):
            del self.stack[-2:]
            self.push(Value(I32, text, deps=deps, mem=mem, **more))

        def wide(text, least, most, zeros=0, arithmetic=None):
            if least >= 0 and most < W:
                modulo = before_reduction(a, b, arithmetic) if arithmetic else None
                done(f"({text})", low=least, top=most, zeros=zeros, base=None if a.sites else base, modulo=modulo)
            elif least > -EXACT and most < EXACT:
                done(f"({text})", wide=(least, most), zeros=zeros, base=base, sites=a.sites | b.sites,
                     back=a.back or b.back or far)
            else:
                raise AssertionError("range")

        def span(v):
            return v.wide or (v.low, v.top)

        base = None
        far = False
        if op in ("add", "sub"):
            # A field near a pointer, or a base and an index: one of them is
            # scaled or comes from a record. Other sums are often the sum of a
            # base moved to the end of an array and an index that starts below
            # zero, and the table of the memory is slow with those.
            far = (65536 < k < W - 65536 if k is not None else op == "sub" or
                   not ("*" in a.lo or "*" in b.lo or WORD_READ.fullmatch(a.lo) or WORD_READ.fullmatch(b.lo)))
        if op in ("add", "sub") and k is not None and a.base:
            n = (k if k < S else k - W) * (1 if op == "add" else -1)
            base = a.base[0], a.base[1] + n
        if op in ("add", "sub") and a.sp and k is not None and (k + 4096) % W <= 8192:
            # Within a frame of the compiler's own stack, which it never leaves.
            n = (k if k < S else k - W) * (1 if op == "add" else -1)
            zeros = min(a.zeros, b.zeros)
            done(f"({a.lo}{'+' if n > 0 else '-'}{abs(n)})" if n else a.lo, top=self.module.stack, zeros=zeros, sp=True,
                 base=base)
            return
        if op == "sub" and a.cond and b.cond:
            # The ordering of strings uses (x > 0) - (x < 0) on the same
            # signed word. Select -1, 0 or 1 without forming two flags.
            if (negative := re.fullmatch(rf"([vstw]\d+)>={S}", b.cond)):
                x = negative[1]
                if a.cond == f"({x}>=1 and {x}<{S})":
                    done(f"({x}>={S} and {W-1} or {x}~=0 and 1 or 0)")
                    return
            m = THREE.fullmatch(a.cond + "|" + b.cond)
            if m:
                self.temps = True
                del self.stack[-2:]
                self.emit(f"x,y={m[1]},{m[2]}")
                self.push(Value(I32, f"(x>y and 1 or x<y and {W-1} or 0)", deps=NONE))
                self.spill(len(self.stack) - 1)
                return
        if op in ("add", "sub"):
            la, ha = span(a)
            lb, hb = span(b)
            zeros = min(a.zeros, b.zeros)
            if k is not None:
                n = k if k < S else k - W
                if op == "sub":
                    n = -n
                if n == 0:
                    self.stack.pop()
                    return
                if la + n > -EXACT and ha + n < EXACT:
                    wide(f"{a.lo}+{n}" if n > 0 else f"{a.lo}-{-n}", la + n, ha + n, zeros,
                         "+" if op == "add" and n > 0 else None)
                    return
            if op == "sub":
                lb, hb = -hb, -lb
                if b.cond and b.when and not a.wide:
                    # One less, but only where the condition holds.
                    (p, q), (g, h) = within_facts(a, b.when[0]), within_facts(a, b.when[1])
                    if min(p - 1, g) >= 0:
                        done(f"({a.lo}-{b.lo})", low=min(p - 1, g), top=max(q - 1, h))
                        return
            if la + lb <= -EXACT or ha + hb >= EXACT:
                self.norm(a)
                self.norm(b)
                la, ha, lb, hb = 0, W - 1, *((0, W - 1) if op == "add" else (1 - W, 0))
            wide(f"{a.lo}{'+' if op == 'add' else '-'}{b.lo}", la + lb, ha + hb, zeros,
                 "+" if op == "add" else None)
            return
        self.norm(a)
        self.norm(b)
        if op == "mul":
            if k is not None and (k & (k - 1)) == 0 and k:
                op, k = "shl", k.bit_length() - 1
            else:
                if a.top * b.top < EXACT:
                    wide(f"{a.lo}*{b.lo}", 0, a.top * b.top, min(32, a.zeros + b.zeros), "*")
                elif k is not None and k >= S and a.top * (W - k) < EXACT:
                    wide(f"{a.lo}*-{W - k}", -a.top * (W - k), 0, min(32, a.zeros + b.zeros))
                elif k is not None:
                    # In two parts, each of them exact.
                    a = self.atom(2)
                    deps, mem = a.deps, a.mem
                    done(f"(({a.lo}*{k >> 16}%65536*65536+{a.lo}*{k % 65536})%{W})")
                else:
                    a, b = self.atom(2), self.atom(1)
                    deps, mem = a.deps | b.deps, a.mem or b.mem
                    done(f"({a.lo}*{b.lo}<{EXACT} and {a.lo}*{b.lo}%{W} or N.mul({a.lo},{b.lo}))")
                return
        if op == "shl":
            if k is not None:
                k %= 32
                if a.top << k < EXACT:
                    wide(f"{a.lo}*{1 << k}", 0, a.top << k, min(32, a.zeros + k))
                else:
                    done(f"({a.lo}%{1 << (32 - k)}*{1 << k})", zeros=k, top=W - (1 << k))
            else:
                done(f"({a.lo}*P[{b.lo}%32]%{W})")
            return
        if op == "shr_u":
            if k is not None:
                k %= 32
                if k == 0:
                    self.stack.pop()
                    return
                if a.zeros >= k:
                    done(f"({a.lo}/{1 << k})", top=a.top >> k, zeros=a.zeros - k)
                    return
                a = self.atom(2)
                deps, mem = a.deps, a.mem
                done(f"(({a.lo}-{a.lo}%{1 << k})/{1 << k})", top=a.top >> k)
            else:
                done(f"floor({a.lo}/P[{b.lo}%32])", top=a.top)
            return
        if op == "shr_s":
            if k is not None:
                k %= 32
                if k == 0:
                    self.stack.pop()
                    return
                if a.top < S:
                    self.binary32("shr_u")
                    return
                if k == 31:
                    done(f"({a.lo}>={S} and {W-1} or 0)")
                    return
                a = self.atom(2)
                deps, mem = a.deps, a.mem
                if k == 1:
                    # Arithmetic halving is a logical shift with the old sign
                    # bit restored. Both remainders are exact for an i32.
                    low = f"{a.lo}/2" if a.zeros >= 1 else f"({a.lo}-{a.lo}%2)/2"
                    done(f"({low}+({a.lo}-{a.lo}%{S}))")
                    return
                p, fill = 1 << k, W - (W >> k)
                low = f"{a.lo}/{p}" if a.zeros >= k else f"({a.lo}-{a.lo}%{p})/{p}"
                done(f"({low}+({a.lo}>={S} and {fill} or 0))")
                return
            done(f"N.shr_s({a.lo},{b.lo})")
            return
        if op == "and":
            if k is not None:
                if k == 0:
                    del self.stack[-2:]
                    self.push(word(0))
                    return
                full = (1 << a.top.bit_length()) - 1
                k &= full & ~((1 << a.zeros) - 1)
                if k == 0:
                    del self.stack[-2:]
                    self.push(word(0))
                    return
                most = k
                k |= (1 << a.zeros) - 1            # those bits are zero anyway
                if k == full:
                    self.stack.pop()
                    return
                parts = runs(k)
                if len(parts) == 1 and parts[0][0] == 0:
                    done(f"({a.lo}%{k + 1})", top=most, zeros=a.zeros)
                    return
                # The comparison of a zero-byte test wants to see the call.
                if len(parts) <= 4 and not zero_byte_test(f"N.band({a.lo},{k})"):
                    # The UTF-8 scanner checks two words for high bytes.
                    # Pass both operands once, even if these are memory loads.
                    if k == 0x80808080 and a.lo.startswith("N.bor(") and closing(a.lo, 5) == len(a.lo) - 1:
                        done("N.byte_high_bits" + a.lo[5:], top=k, zeros=7)
                        return
                    a = self.atom(2)
                    deps, mem = a.deps, a.mem
                    terms = []
                    for lo, hi in reversed(parts):
                        x = a.lo if hi >= a.top.bit_length() else f"{a.lo}%{1 << hi}"
                        terms.append(x if lo == 0 else f"{x}-{a.lo}%{1 << lo}")
                    done("(" + "+".join(terms) + ")", top=most, zeros=max(a.zeros, parts[0][0]))
                    return
            if a.top <= 1 and b.top <= 1:
                if a.cond and b.cond:
                    cond = f"({a.cond}) and ({b.cond})"
                    del self.stack[-2:]
                    self.push(flag(cond, deps, mem, (self.says(a)[0] + self.says(b)[0], ())))
                else:
                    done(f"({a.lo}*{b.lo})", top=1)
                return
            if a.top <= 1 or b.top <= 1:
                one, other = (a, b) if a.top <= 1 else (b, a)
                done(f"({other.lo}%2*{one.lo})", top=1)
                return
            # A variable table mask can be on either side of the AND.
            # Only move a register ahead of the XOR, never a load.
            for mask, value in ((a, b), (b, a)):
                if value.lo.startswith("N.bxor(") and (pair := re.fullmatch(_XOR, value.lo)):
                    if re.fullmatch(r"[vstw]\d+", mask.lo):
                        done(f"N.masked_xor({mask.lo},{pair[1]},{pair[2]})",
                             top=min(a.top, b.top), zeros=max(a.zeros, b.zeros))
                        return
            if a.top < 256 or b.top < 256:
                a, b = self.atom(2), self.atom(1)
                deps, mem = a.deps | b.deps, a.mem or b.mem
                ax = a.lo if a.top < 256 else f"{a.lo}%256"
                bx = b.lo if b.top < 256 else f"{b.lo}%256"
                done(f"O[{ax}*256+{bx}]", top=min(a.top, b.top), zeros=max(a.zeros, b.zeros))
                return
            done(f"N.band({a.lo},{b.lo})", top=min(a.top, b.top), zeros=max(a.zeros, b.zeros))
            return
        if op == "or":
            if k == 0:
                self.stack.pop()
                return
            for x, y in ((a, b), (b, a)):
                if x.zeros and y.top < 1 << x.zeros:
                    done(f"({x.lo}+{y.lo})", top=min(W - 1, x.top + y.top), zeros=min(x.zeros, y.zeros))
                    return
            if a.top <= 1 and b.top <= 1:
                cond = f"(({self.test(a)}) or ({self.test(b)}))"
                del self.stack[-2:]
                self.push(flag(cond, deps, mem, ((), self.says(a)[1] + self.says(b)[1])))
                return
            if k == W - 1:
                del self.stack[-2:]
                self.push(word(k))
                return
            if k is not None and len(runs(k)) == 1:
                # Clear the run, then add it.
                lo, hi = runs(k)[0]
                size = a.top.bit_length()
                most = (1 << max(size, hi)) - 1
                if hi >= size and lo == 0:
                    del self.stack[-2:]
                    self.push(word(k))
                elif hi >= size:
                    done(f"({a.lo}%{1 << lo}+{k})", top=most)
                else:
                    a = self.atom(2)
                    deps, mem = a.deps, a.mem
                    done(f"({a.lo}-{a.lo}%{1 << hi}+{k}" + (f"+{a.lo}%{1 << lo})" if lo else ")"), top=most)
                return
            if k is None and (a.top < 256 or b.top < 256) and not (
                    self.r.pos < len(self.r.data) and self.r.data[self.r.pos] == 0x45):
                a, b = self.atom(2), self.atom(1)
                deps, mem = a.deps | b.deps, a.mem or b.mem
                ax = a.lo if a.top < 256 else f"{a.lo}%256"
                bx = b.lo if b.top < 256 else f"{b.lo}%256"
                done(f"({a.lo}+{b.lo}-O[{ax}*256+{bx}])",
                     top=(1 << max(a.top, b.top).bit_length()) - 1, zeros=min(a.zeros, b.zeros))
                return
            done(f"N.bor({a.lo},{b.lo})", top=(1 << max(a.top, b.top).bit_length()) - 1, zeros=min(a.zeros, b.zeros))
            return
        if op == "xor":
            if k == 0:
                self.stack.pop()
                return
            if k == W - 1:
                done(f"({W-1}-{a.lo})", back=True)
                return
            if k == S:
                done(f"(({a.lo}+{S})%{W})")
                return
            if a.top <= 1 and k == 1:
                if a.cond:
                    cond = negate(a.cond)
                    del self.stack[-2:]
                    self.push(flag(cond, deps, mem, self.says(a)[::-1]))
                else:
                    done(f"(1-{a.lo})", top=1)
                return
            for x, y in ((a, b), (b, a)):
                if x.zeros and y.top < 1 << x.zeros:
                    done(f"({x.lo}+{y.lo})", top=min(W - 1, x.top + y.top), zeros=min(x.zeros, y.zeros))
                    return
            if k is not None and (k & (k - 1)) == 0:
                a = self.atom(2)
                deps, mem = a.deps, a.mem
                done(f"({a.lo}%{2 * k}>={k} and {a.lo}-{k} or {a.lo}+{k})", top=(1 << max(a.top, k).bit_length()) - 1)
                return
            if k is None and a.top < 256 and b.top < 256:
                a, b = self.atom(2), self.atom(1)
                deps, mem = a.deps | b.deps, a.mem or b.mem
                done(f"({a.lo}+{b.lo}-2*O[{a.lo}*256+{b.lo}])",
                     top=(1 << max(a.top, b.top).bit_length()) - 1, zeros=min(a.zeros, b.zeros))
                return
            done(f"N.bxor({a.lo},{b.lo})", top=(1 << max(a.top, b.top).bit_length()) - 1, zeros=min(a.zeros, b.zeros))
            return
        if op in ("rotl", "rotr"):
            if k is not None:
                k %= 32
                if op == "rotr":
                    k = (32 - k) % 32
                if k == 0:
                    self.stack.pop()
                    return
                a = self.atom(2)
                deps, mem = a.deps, a.mem
                q = 1 << (32 - k)
                done(f"({a.lo}%{q}*{1 << k}+({a.lo}-{a.lo}%{q})/{q})")
            else:
                done(f"N.{op}({a.lo},{b.lo})")
            return
        if op in ("div_u", "rem_u", "div_s", "rem_s"):
            if k and (op[-1] == "u" or (a.top < S and k < S)):
                if op[:3] == "rem":
                    if a.top < k and not a.mem:
                        self.stack.pop()
                        return
                    reduced = a.modulo if a.modulo and a.modulo[0] == k else (k, a.lo, a.top)
                    done(f"({reduced[1]}%{k})", top=k - 1, modulo=reduced)
                else:
                    if (k & (k - 1)) == 0 and a.zeros >= k.bit_length() - 1:
                        done(f"({a.lo}/{k})", top=a.top // k, zeros=a.zeros - (k.bit_length() - 1))
                        return
                    a = self.atom(2)
                    deps, mem = a.deps, a.mem
                    done(f"(({a.lo}-{a.lo}%{k})/{k})", top=a.top // k)
            else:
                done(f"N.{op}({a.lo},{b.lo})")
            return
        # Comparisons
        name, _, sign = op.partition("_")
        sym = COMPARE[name]
        when = None
        if name in ("eq", "ne") and k == 0 and a.cond:
            cond = a.cond if name == "ne" else negate(a.cond)
            when = self.says(a) if name == "ne" else self.says(a)[::-1]
        elif name in ("eq", "ne") and k == 0:
            cond = f"{zero_word(a.lo)}{sym}0"
            when = learn(name, a, b)
        elif name in ("eq", "ne") and k == 0x80808080 and (test := zero_byte_test(a.lo)):
            cond = test if name == "ne" else negate(test)
        elif sign != "s" or (a.top < S and b.top < S):
            cond = f"{a.lo}{sym}{b.lo}"
            when = learn(name, a, b)
        elif k is not None:
            n = k if k < S else k - W
            if name in ("le", "gt"):            # a <= n  is  a < n+1
                n += 1
                name = "lt" if name == "le" else "ge"
            if a.base and not a.base[1] and n < S:
                i = a.base[0]
                less, more = ((), ((i, n, S - 1),)) if n > 0 else (((i, S, (n - 1) % W),), ())
                if n == 0:
                    more = (i, 0, S - 1),
                when = (less, more) if name == "lt" else (more, less)
            if n > S - 1:
                cond = "1==1" if name == "lt" else "1==0"
            elif n == 0:
                cond = f"{a.lo}>={S}" if name == "lt" else f"{a.lo}<{S}"
            else:
                a = self.atom(2)
                deps, mem = a.deps, a.mem
                if n > 0:
                    cond = (f"({a.lo}<{n} or {a.lo}>={S})" if name == "lt" else
                            f"({a.lo}>={n} and {a.lo}<{S})")
                else:
                    cond = (f"({a.lo}>={S} and {a.lo}<{n + W})" if name == "lt" else
                            f"({a.lo}<{S} or {a.lo}>={n + W})")
        else:
            cond = f"({a.lo}+{S})%{W}{sym}({b.lo}+{S})%{W}"
        del self.stack[-2:]
        self.push(flag(cond, deps, mem, when))

    def sign(self, bits: int) -> None:
        """i32.extend8_s and extend16_s of the operand on top."""
        a = self.stack.pop()
        if a.top >= 1 << bits:
            a = Value(I32, f"({a.lo}%{1 << bits})", deps=a.deps, mem=a.mem, top=(1 << bits) - 1)
        self.stack.append(a)
        a = self.atom(1)
        self.stack.pop()
        self.push(self.extended(a, bits))

    def unary32(self, op: str) -> None:
        a = self.norm(self.stack[-1])
        if op == "eqz":
            if a.const is not None:
                self.stack[-1] = word(int(a.const == 0))
                return
            cond = negate(a.cond) if a.cond else f"{zero_word(a.lo)}==0"
            self.stack.pop()
            self.push(flag(cond, a.deps, a.mem, self.says(a)[::-1]))
            return
        if op in ("extend8_s", "extend16_s"):
            self.sign(8 if op == "extend8_s" else 16)
            return
        self.stack.pop()
        self.push(Value(I32, f"N.{op}({a.lo})", deps=a.deps, mem=a.mem, top=32))

    def halves(self, k: int) -> tuple[Value, Value]:
        """The two words of an i64 as i32 operands."""
        v = self.stack[len(self.stack) - k]
        top = v.top if v.top != W - 1 else W - 1
        lo = word(int(v.lo)) if v.lo.isdigit() else Value(I32, v.lo, mem=v.mem, top=top)
        hi = word(int(v.hi)) if v.hi.isdigit() else Value(I32, v.hi, mem=v.mem, top=v.htop)
        return lo, hi

    def both(self, op: str, a: Value, b: Value) -> Value:
        """An i32 operation outside of the operand stack, on simple operands."""
        keep, self.stack = self.stack, [a, b]
        self.binary32(op)
        r = self.norm(self.stack[0])
        self.stack = keep
        return r

    def bit_test(self) -> bool:
        """A variable right shift followed by a test of its least significant bit."""
        r = self.r
        if self.here.count + 3 > 512:
            return False
        if r.data.startswith(b"\xa7\x41\x01\x71", r.pos):    # wrap, i32.const 1, and
            test = ">="
        elif r.data.startswith(b"\x42\x01\x83\x50", r.pos):  # i64.const 1, and, eqz
            test = "<"
        else:
            return False
        r.pos += 4
        self.here.count += 3
        self.atom(2)
        self.atom(1)
        v, shift = self.stack[-2:]
        del self.stack[-2:]
        out = self.result_slot(I32)
        # A word read past the end of memory is nil. Both halves must
        # be valid even when we only want a bit in the other half.
        self.emit(f"if not ({v.lo} and {v.hi} and {shift.lo} and {shift.hi}) then M.trap() end")
        # Division by a power of two is exact. The selected bit is the
        # units bit of the quotient, regardless of the fractional part.
        n = shift.lo
        self.emit(f"{out.lo}=({n}%64<32 and {v.lo} or {v.hi})/P[{n}%32]%2")
        self.push(flag(f"{out.lo}{test}1", out.deps))
        return True

    def binary64(self, op: str) -> None:
        # Keep the XORs visible to zero_pair until the following i64.eqz.
        # Their arguments were already put in registers by the XOR itself.
        if op == "or" and self.r.data[self.r.pos] == 0x50:
            a, b = self.stack[-2:]
            if all(w.startswith("N.bxor(") for w in (a.lo, a.hi, b.lo, b.hi)):
                del self.stack[-2:]
                self.push(Value(I64, f"N.bor({a.lo},{b.lo})", f"N.bor({a.hi},{b.hi})"))
                return
        if op in ("and", "or", "xor"):
            self.atom(2)
            self.atom(1)
            # The rules loader XORs each byte into a running product.
            # Leave other XORs visible to zero_pair and its load checks.
            if op == "xor" and self.r.data[self.r.pos] == 0x42:  # i64.const
                x, y = self.stack[-2:]
                if x.top < 256 and x.htop == 0:
                    x, y = y, x
                if y.top < 256 and y.htop == 0:
                    probe = Reader(self.r.data)
                    probe.pos = self.r.pos + 1
                    probe.constant(0x42)
                    if probe.byte() == 0x7e:  # i64.mul
                        # Only the low byte changes. O holds byte AND.
                        lo = f"({x.lo}+{y.lo}-2*O[{x.lo}%256*256+{y.lo}])"
                        del self.stack[-2:]
                        self.push(Value(I64, lo, x.hi, htop=x.htop))
                        return
            (al, ah), (bl, bh) = self.halves(2), self.halves(1)
            lo, hi = self.both(op, al, bl), self.both(op, ah, bh)
            del self.stack[-2:]
            self.push(Value(I64, lo.lo, hi.lo, top=lo.top, htop=hi.top))
            return
        if op in ("eq", "ne"):
            a, b = self.stack[-2], self.stack[-1]
            j = "and" if op == "eq" else "or"
            c = "==" if op == "eq" else "~="
            cond = f"({a.lo}{c}{b.lo} {j} {a.hi}{c}{b.hi})"
            deps, mem = a.deps | b.deps, a.mem or b.mem
            if b.lo == b.hi == "0" or a.lo == a.hi == "0":
                value = a if b.lo == b.hi == "0" else b
                test = zero_pair(value.lo, value.hi)
                cond = test if op == "eq" else negate(test)
            elif a.hi == b.hi == "0":
                cond = f"{a.lo}{c}{b.lo}"
            del self.stack[-2:]
            self.push(flag(cond, deps, mem))
            return
        name, _, sign = op.partition("_")
        if name in ("lt", "gt", "le", "ge"):
            self.atom(2)
            self.atom(1)
            a, b = self.stack[-2], self.stack[-1]
            deps = a.deps | b.deps
            ah, bh = a.hi, b.hi
            if sign == "s":
                if bh == "0" and b.lo == "0" and name in ("lt", "ge"):
                    cond = f"{ah}{'>=' if name == 'lt' else '<'}{S}"
                    del self.stack[-2:]
                    self.push(flag(cond, deps))
                    return
                flip = lambda t: str((int(t) + S) % W) if t.isdigit() else f"({t}+{S})%{W}"
                sh, th = flip(ah), flip(bh)
            else:
                sh, th = ah, bh
                if ah == bh == "0":
                    del self.stack[-2:]
                    self.push(flag(f"{a.lo}{COMPARE[name]}{b.lo}", deps))
                    return
            strict = "<" if name in ("lt", "le") else ">"
            cond = f"({sh}{strict}{th} or {ah}=={bh} and {a.lo}{COMPARE[name]}{b.lo})"
            del self.stack[-2:]
            self.push(flag(cond, deps))
            return
        a, b = self.stack[-2], self.stack[-1]
        if op == "shr_u" and not b.lo.isdigit() and self.bit_test():
            return
        if name in ("shl", "shr", "rotl", "rotr") and b.lo.isdigit():
            n = int(b.lo) % 64
            self.stack.pop()
            if n == 0:
                return
            if name == "rotr":
                name, n = "rotl", (64 - n) % 64
            v = self.atom(1)
            l, h = self.halves(1)
            if name == "rotl":
                if n >= 32:
                    l, h, n = h, l, n - 32
                if n:
                    q, p = 1 << (32 - n), 1 << n
                    lo = f"({l.lo}%{q}*{p}+({h.lo}-{h.lo}%{q})/{q})"
                    hi = f"({h.lo}%{q}*{p}+({l.lo}-{l.lo}%{q})/{q})"
                else:
                    lo, hi = l.lo, h.lo
            elif name == "shl":
                if n >= 32:
                    lo, hi = "0", l.lo if n == 32 else self.both("shl", l, word(n - 32)).lo
                else:
                    x = self.both("shl", h, word(n))
                    y = self.both("shr_u", l, word(32 - n))
                    lo = self.both("shl", l, word(n)).lo
                    hi = f"({x.lo}+{y.lo})" if y.lo != "0" else x.lo
            elif sign == "u" or v.hi.isdigit() and int(v.hi) < S:
                if n >= 32:
                    lo, hi = self.both("shr_u", h, word(n - 32)).lo if n > 32 else h.lo, "0"
                else:
                    x = self.both("shl", h, word(32 - n))
                    y = self.both("shr_u", l, word(n))
                    lo = f"({x.lo}+{y.lo})" if x.lo != "0" else y.lo
                    hi = self.both("shr_u", h, word(n)).lo
            else:
                fill = f"({h.lo}>={S} and {W-1} or 0)"
                if n >= 32:
                    lo, hi = self.both("shr_s", h, word(n - 32)).lo if n > 32 else h.lo, fill
                else:
                    x = self.both("shl", h, word(32 - n))
                    y = self.both("shr_u", l, word(n))
                    lo = f"({x.lo}+{y.lo})"
                    hi = self.both("shr_s", h, word(n)).lo
            self.stack.pop()
            self.push(Value(I64, lo, hi))
            return
        if op == "shl" and a.lo == "1" and a.hi == "0":
            # A one-bit mask needs a power of two in just one word.
            # Capture the count before overwriting either result slot.
            b = self.atom(1)
            del self.stack[-2:]
            out = self.result_slot(I64)
            if b.hi != "0":
                self.emit(f"if not ({b.lo} and {b.hi}) then M.trap() end")
            self.emit(f"{out.lo}={b.lo}%64")
            self.emit(f"if {out.lo}<32 then {out.lo}=P[{out.lo}] {out.hi}=0 "
                      f"else {out.hi}=P[{out.lo}-32] {out.lo}=0 end")
            self.stack.append(out)
            return
        # For a known small factor the carry fits exactly, as in N.mul64.
        # The high sum is at most (W-1)*(bl+bh) + bl <= 2**53. Read both
        # words before overwriting the low result in the same stack slot.
        if (name == "mul" and b.lo.isdigit() and b.hi.isdigit()
                and int(b.lo) + int(b.hi) <= EXACT // W):
            a = self.atom(2)
            del self.stack[-2:]
            out = self.result_slot(I64)
            self.temps = True
            self.emit(f"x={a.lo}*{b.lo}")
            self.emit(f"y={a.lo}*{b.hi}+{a.hi}*{b.lo}")
            self.emit(f"{out.lo}=x%{W}")
            self.emit(f"{out.hi}=(y+(x-{out.lo})/{W})%{W}")
            self.stack.append(out)
            return
        if name in ("add", "sub"):
            i = len(self.stack) - 2
            del self.stack[-2:]
            out = self.result_slot(I64)
            if a.hi == b.hi == "0" and name == "add":
                self.temps = True
                self.emit(f"x={a.lo}+{b.lo}")
                self.emit(f"{out.lo}=x%{W}")
                self.emit(f"{out.hi}=(x-{out.lo})/{W}")
            else:
                sym = "+" if name == "add" else "-"
                self.temps = True
                self.emit(f"x={a.lo}{sym}{b.lo}")
                # The high words are read before either slot is written.
                self.emit(f"y={a.hi}{sym}{b.hi}" if b.hi != "0" else f"y={a.hi}")
                self.emit(f"{out.lo}=x%{W}")
                self.emit(f"{out.hi}=(y+(x-{out.lo})/{W})%{W}")
            self.stack.append(out)
            return
        if (op in ("div_u", "rem_u") and a.hi == "0" and b.hi == "0"
                and b.lo.isdigit() and int(b.lo) > 0):
            k64 = int(b.lo)
            if op == "rem_u":
                del self.stack[-2:]
                self.push(Value(I64, f"({a.lo}%{k64})", "0", deps=a.deps, mem=a.mem,
                                top=min(a.top, k64 - 1), htop=0))
            else:
                a = self.atom(2)
                del self.stack[-2:]
                self.push(Value(I64, f"(({a.lo}-{a.lo}%{k64})/{k64})", "0", deps=a.deps,
                                mem=a.mem, top=a.top // k64, htop=0))
            return
        # Everything else goes through a helper with two results.
        del self.stack[-2:]
        out = self.result_slot(I64)
        fn = f"N.{op}64"
        self.emit(f"{out.lo},{out.hi}={fn}({a.lo},{a.hi},{b.lo},{b.hi})")
        self.stack.append(out)

    def numeric(self, name: str) -> None:
        ty, op = name[:3], name[4:]
        if ty == "i32":
            if op in ("eqz", "clz", "ctz", "popcnt", "extend8_s", "extend16_s"):
                self.unary32(op)
            elif op == "wrap_i64":
                a = self.stack.pop()
                self.push(word(int(a.lo)) if a.lo.isdigit() else Value(I32, a.lo, deps=a.deps, mem=a.mem, top=a.top))
            elif op == "reinterpret_f32":
                a = self.stack.pop()
                self.push(Value(I32, f"N.bits32({a.lo})", deps=a.deps, mem=a.mem))
            elif op.startswith("trunc"):
                a = self.stack.pop()
                self.push(Value(I32, f"N.i32_{op}({a.lo})", deps=a.deps, mem=a.mem))
            else:
                self.binary32(op)
            return
        if ty == "i64":
            if op == "eqz":
                a = self.stack.pop()
                cond = zero_pair(a.lo, a.hi)
                self.push(flag(cond, a.deps, a.mem))
            elif op == "extend_i32_u":
                a = self.norm(self.stack.pop())
                self.push(Value(I64, a.lo, "0", deps=a.deps, mem=a.mem, top=a.top))
            elif op in ("extend_i32_s", "extend32_s", "extend8_s", "extend16_s"):
                if op in ("extend8_s", "extend16_s"):
                    a = self.stack.pop()
                    self.stack.append(Value(I32, a.lo, deps=a.deps, mem=a.mem, top=a.top))
                    self.sign(8 if op == "extend8_s" else 16)
                a = self.atom(1)
                self.stack.pop()
                hi = "0" if a.ty == I32 and a.top < S else f"({a.lo}>={S} and {W-1} or 0)"
                if a.lo.isdigit():
                    hi = str(W - 1) if int(a.lo) >= S else "0"
                self.push(Value(I64, a.lo, hi, deps=a.deps, mem=a.mem))
            elif op in ("clz", "ctz", "popcnt"):
                a = self.stack.pop()
                self.push(Value(I64, f"N.{op}64({a.lo},{a.hi})", "0", deps=a.deps, mem=a.mem, top=64))
            elif op == "reinterpret_f64" or op.startswith("trunc"):
                a = self.stack.pop()
                out = self.result_slot(I64)
                fn = "bits64" if op == "reinterpret_f64" else "i64_" + op
                self.emit(f"{out.lo},{out.hi}=N.{fn}({a.lo})")
                self.stack.append(out)
            else:
                self.binary64(op)
            return
        # Floating point
        kind = F32 if ty == "f32" else F64
        if op in COMPARE:
            self.atom(2)
            self.atom(1)
            a, b = self.stack[-2:]
            del self.stack[-2:]
            # In parentheses of its own: with a NaN neither a comparison nor
            # its opposite holds, so negating it needs `not`.
            self.push(flag(REAL[op].format(a=a.lo, b=b.lo), a.deps | b.deps, a.mem or b.mem))
            return
        if NUMERIC_ARITY[name] == 2:
            a, b = self.stack[-2:]
            del self.stack[-2:]
            deps, mem = a.deps | b.deps, a.mem or b.mem
            sym = {"add": "+", "sub": "-", "mul": "*", "div": "/"}.get(op)
            if sym and not (number(a.lo) and number(b.lo)):
                text = f"({a.lo}{sym}{b.lo})"
            elif sym:
                text = f"N.f64_{op}({a.lo},{b.lo})"
            else:
                text = f"N.f64_{op}({a.lo},{b.lo})"
            if kind == F32 and sym:
                text = f"N.f32({text})"
            self.push(Value(kind, text, deps=deps, mem=mem))
            return
        if op == "convert_i32_s":
            self.atom(1)
        a = self.stack.pop()
        if op in ("convert_i64_u", "convert_i64_s", "reinterpret_i64"):
            if op == "reinterpret_i64":
                text = f"N.f64({a.lo},{a.hi})"
            elif kind == F64 and op == "convert_i64_u":
                text = a.lo if a.hi == "0" else f"({a.hi}*{W}+{a.lo})"
            else:
                text = f"N.{ty}_{op}({a.lo},{a.hi})"
        else:
            self.norm(a)
            if op == "convert_i32_u" and kind == F64 or op == "promote_f32":
                text = a.lo
            elif op == "convert_i32_s" and kind == F64 and a.top < S:
                text = a.lo
            elif op == "reinterpret_i32":
                text = f"N.f32_bits({a.lo})"
            elif op in ("convert_i32_u", "demote_f64"):
                text = f"N.f32({a.lo})"
            elif op == "convert_i32_s":
                text = f"({a.lo}>={S} and {a.lo}-{W} or {a.lo})"
                text = text if kind == F64 else f"N.f32({text})"
            elif op == "neg":
                text = f"(-{a.lo})" if not number(a.lo) else f"N.f64_neg({a.lo})"
            elif op == "sqrt" and kind == F32:
                text = f"N.f32(N.f64_sqrt({a.lo}))"
            else:
                text = f"N.f64_{op}({a.lo})"
        self.push(Value(kind, text, deps=a.deps, mem=a.mem))

    def write(self, i: int) -> None:
        """local.set: whoever still reads the old value takes it first."""
        lo, hi, _, pair = local_names(i)
        for q in range(len(self.stack) - 1):
            if not pair.isdisjoint(self.stack[q].deps):
                self.spill(q)
        v = self.stack.pop()
        far = None
        if self.leaves(v) and self.r.pos not in self.strict:
            far = v.wide
            v.wide = v.base = None
            v.low, v.top, v.sites = 0, W - 1, NONE
        self.norm(v)
        if i >= self.params:
            fact = self.seen[i]
            # The stack pointer only if the entry block sets it, before any use.
            fact.sp &= fact.set or self.here is self.blocks[0]
            fact.set = True
            fact.top, fact.htop = max(fact.top, v.top), max(fact.htop, v.htop)
            fact.zeros, fact.sp = min(fact.zeros, v.zeros), fact.sp and v.sp
        self.here.writes |= 1 << i
        if self.types[i] == I32:
            climb = NONE
            if v.base and 0 <= v.base[1] <= CLIMB and v.base[0] in self.known:
                climb = self.known[v.base[0]][3]
            self.known[i] = ((*far, v.zeros, NONE, frozenset((self.r.pos,))) if far else
                             (v.low, v.top, v.zeros, climb, NONE))
        lines = self.here.lines
        wide = self.types[i] == I64
        old = f"{v.lo},{v.hi}=" if wide else f"{v.lo}="
        own = v.lo[0] == "s" and simple(v.lo) and (not wide or v.hi[0] == "t")
        # A result on its way to a local need not pass through the slot.
        if own and lines and lines[-1].startswith(old):
            lines[-1] = (f"{lo},{hi}=" if wide else f"{lo}=") + lines[-1][len(old):]
        elif own and wide and len(lines) > 1 and lines[-2].startswith(v.lo + "=") \
                and lines[-1].startswith(v.hi + "=") and lo not in NAME.findall(lines[-1]):
            lines[-2] = f"{lo}=" + lines[-2][len(v.lo) + 1:]
            lines[-1] = f"{hi}=" + re.sub(rf"\b{v.lo}\b", lo, lines[-1][len(v.hi) + 1:])
        else:
            self.assign(lo, hi if wide else None, v)
        self.names.add(lo)
        if wide:
            self.names.add(hi)

    def zero_byte_mask(self, i: int) -> bool:
        """After local.tee i, recognize the 64-bit mask ~i & (i - ones) & high_bits."""
        # Keep the eight operations together only if they fit before
        # the next possible split. Count them for the planner's UI yields.
        r = self.r
        if self.types[i] != I64 or self.here.count + 8 > 512:
            return False
        # i64.const -1, i64.xor, local.get. Read ahead without advancing
        # the real reader unless the entire sequence uses the same local.
        if not r.data.startswith(b"\x42\x7f\x85\x20", r.pos):
            return False
        probe = Reader(r.data)
        probe.pos = r.pos + 4
        if (probe.leb() != i or probe.byte() != 0x42
                or probe.constant(0x42) != 2**64 - 0x0101010101010101
                or probe.byte() != 0x7c or probe.byte() != 0x83  # i64.add, i64.and
                or probe.byte() != 0x42
                or probe.constant(0x42) != 0x8080808080808080
                or probe.byte() != 0x83):
            return False
        r.pos = probe.pos
        self.here.count += 8
        v = self.local(i)
        out = self.result_slot(I64)
        self.emit(f"{out.lo},{out.hi}=N.zero_byte_mask({v.lo},{v.hi})")
        self.stack.append(out)
        return True

    def read(self) -> None:
        r = self.r
        for _ in range(r.leb()):
            n, ty = r.leb(), r.byte()
            if ty not in (124, 125, 126, 127):
                raise ValueError("non-numeric local")
            self.types += [ty] * n
        self.seen = [Fact() for _ in self.types]
        self.labels = [Label(0, 0, self.result, Block())]
        self.start(Block(), ())
        while self.labels:
            op = r.byte()
            if self.here is not None:
                # Split very long straight-line code as well as branches.
                # A generated page or a single Lua jump must fit even after
                # inlining, and a long basic block must still yield to the UI.
                if self.here.count >= 512:
                    self.sync()
                    types = [v.ty for v in self.stack]
                    after = Block(loop=True)
                    self.here.targets = [after]
                    self.start(after, types)
                self.here.count += 1
            if op == 0xfc:
                op = 0xfc00 + r.leb()
            if op == 0:
                if self.here:
                    self.emit("M.trap()")
                    self.here = None
            elif op == 1:
                continue
            elif op in (2, 3, 4):
                self.open(op)
            elif op in (5, 11):
                self.close(op)
            elif 12 <= op <= 15:
                self.branch(op)
            elif op in (16, 17):
                self.invoke(op == 17)
            elif op == 26:
                if self.here:
                    self.stack.pop()
            elif op == 27:
                if self.here:
                    self.select()
            elif 32 <= op <= 36:
                index = r.leb()
                if self.here:
                    if op == 32:
                        self.push(self.local(index))
                    elif op == 35 and index == 0 and self.module.stack:
                        self.push(Value(I32, "m.g0", deps=NONE, mem=True, top=self.module.stack, zeros=4, sp=True))
                    elif op == 35:
                        self.push(Value(self.module.globals[index][0], f"m.g{index}", deps=NONE, mem=True))
                    elif op == 36:
                        v = self.norm(self.stack.pop())
                        self.settle()
                        self.emit(f"m.g{index}={v.lo}")
                    else:
                        self.write(index)
                        if op == 34 and not self.zero_byte_mask(index):
                            self.push(self.local(index))
            elif 0x28 <= op <= 0x3e:
                self.memory(op)
            elif op in (0x3f, 0x40):
                r.check(r.leb(), 0)
                if self.here:
                    if op == 0x3f:
                        self.push(Value(I32, "m.size", deps=NONE, mem=True, top=65536))
                    else:
                        pages = self.norm(self.stack.pop())
                        self.settle()
                        out = self.result_slot(I32)
                        self.emit(f"{out.lo}=M.grow(m,{pages.lo})")
                        self.stack.append(out)
            elif 0x41 <= op <= 0x44:
                value = r.constant(op)
                if self.here:
                    if op == 0x41:
                        self.push(word(value))
                    elif op == 0x42:
                        self.push(Value(I64, str(value % W), str(value >> 32), deps=NONE, top=value % W))
                    else:
                        self.push(Value(F32 if op == 0x43 else F64, real(value), deps=NONE))
            elif op in NUMERIC:
                if self.here:
                    self.numeric(NUMERIC[op][1])
            elif op in (0xfc0a, 0xfc0b):
                r.check(r.leb(), 0)
                if op == 0xfc0a:
                    r.check(r.leb(), 0)
                if self.here:
                    dest, value, size = (self.norm(v).lo for v in self.stack[-3:])
                    del self.stack[-3:]
                    self.settle()
                    if op == 0xfc0a and size in ("48", "72", "120"):
                        self.emit(f"M.copy{size}(m,{dest},{value})")
                    else:
                        operation = "copy" if op == 0xfc0a else "fill"
                        self.emit(f"M.{operation}(m,{dest},{value},{size})")
            else:
                raise ValueError(f"unsupported opcode {op:#x} at byte {r.pos}")
        if self.here:
            v = self.stack[0] if self.result else None
            self.emit("return " + (v.lo + ("," + v.hi if v.hi else "") if v else ""))
        r.done()

    def select(self) -> None:
        c = self.norm(self.stack[-1])
        a, b = self.norm(self.stack[-3]), self.norm(self.stack[-2])
        if a.ty == I64:
            if not c.lo.isdigit() and len(c.lo) > 24:
                c = self.atom(1)
            a, b = self.stack[-3], self.stack[-2]
        cond = self.test(c)
        deps, mem = a.deps | b.deps | c.deps, a.mem or b.mem or c.mem
        yes, no = self.says(c)
        del self.stack[-3:]
        if a.ty == I64:
            lo = a.lo if a.lo == b.lo else f"({cond} and {a.lo} or {b.lo})"
            hi = a.hi if a.hi == b.hi else f"({cond} and {a.hi} or {b.hi})"
            self.push(Value(I64, lo, hi, deps=deps, mem=mem, top=max(a.top, b.top),
                            htop=max(a.htop, b.htop), split=mem))
        elif a.ty == I32:
            # Each is taken only when the condition says so.
            (l, h), (p, q) = within_facts(a, yes), within_facts(b, no)
            self.push(Value(I32, f"({cond} and {a.lo} or {b.lo})", deps=deps, mem=mem,
                            low=min(l, p), top=max(h, q), zeros=min(a.zeros, b.zeros)))
        else:
            self.push(Value(a.ty, f"({cond} and {a.lo} or {b.lo})", deps=deps, mem=mem))


NUMERIC_ARITY = {name: arity for arity, name in NUMERIC.values()}


def number(text: str) -> bool:
    """A literal, which the Lua compiler would fold."""
    return re.fullmatch(r"\(?-?[\d.e+-]+\)?|\(-?[01]/[\w.]+\)", text) is not None


def fold(op: str, a: int, b: int) -> int | None:
    sa, sb = a - W if a >= S else a, b - W if b >= S else b
    if op == "add":
        return (a + b) % W
    if op == "sub":
        return (a - b) % W
    if op == "mul":
        return a * b % W
    if op == "and":
        return a & b
    if op == "or":
        return a | b
    if op == "xor":
        return a ^ b
    if op == "shl":
        return (a << b % 32) % W
    if op == "shr_u":
        return a >> b % 32
    if op == "shr_s":
        return (sa >> b % 32) % W
    name, _, sign = op.partition("_")
    if name in COMPARE:
        x, y = (sa, sb) if sign == "s" else (a, b)
        return int({"eq": x == y, "ne": x != y, "lt": x < y, "gt": x > y, "le": x <= y, "ge": x >= y}[name])
    return None
