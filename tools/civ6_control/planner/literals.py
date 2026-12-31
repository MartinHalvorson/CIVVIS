"""Use spare Lua registers for repeated numeric operands in large functions."""
from collections import Counter
import re
from string import ascii_letters, ascii_lowercase

_HEAD = re.compile(r"^(?:F\[\d+\]|L\[\d+\]\[\d+\])=function\(m(?:,\w+)*\)\n")
_LOCALS = re.compile(r"\blocal ([\w,]+)")
_NAME = re.compile(r"\b(?:[a-zA-Z]|k[a-z])\b")
# Match complete numbers, including a decimal exponent's sign. The compiler
# spells a few whole integer constants as powers that Lua folds exactly.
_NUMBER = re.compile(r"(?<![\w.])(?:2\^(?:16|24|31|32|53)|(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?)(?![\w.])")


def local_numbers(code: str) -> str:
    """For a single generated function, after _compact excludes strings and comments.

    Lua 5.1's luaK_exp2RK stops using constant operands for numerals after
    256 distinct constants, even for 0 and 1. Each later addition, test or
    subscript can then cost an extra LOADK. A local needs just one load.
    """
    if len(code) < 3000 or not (head := _HEAD.match(code)):
        return code
    numbers = list(_NUMBER.finditer(code, head.end()))
    # Estimate the cutoff. Field names use slots too, and Lua folds some
    # expressions. Being a little early or late only affects the cost.
    seen = set()
    for i, m in enumerate(numbers):
        seen.add(m[0])
        if len(seen) == 210:
            break
    else:
        return code
    tail = numbers[i + 1:]
    if len(seen.union(m[0] for m in tail)) < 245:
        return code

    def operand(m):
        # Keep fractions, standalone literals and unary signs as they were.
        if not (m[0].isdigit() or "^" in m[0]) or code.startswith("^", m.end()):
            return False
        before = m.start() - 1
        op, left = code[before], code[before - 1]
        return (op in "+*/%<>[" or (op == "=" and left in "~=<>")
                or (op == "-" and (left.isalpha() or left in ")]")))

    # Stay within the emitter's register budget. The most frequent numbers
    # get single letters, but only ones unused anywhere in this function.
    used = 1 + head[0].count(",") + sum(1 + decl.count(",") for decl in _LOCALS.findall(code))
    if used >= 150:
        return code
    hits = Counter(m[0] for m in tail if operand(m))
    hot = [n for n, count in hits.most_common(min(14, 150 - used)) if count >= 6]
    if not hot:
        return code
    taken = set(_NAME.findall(code))
    names = list(ascii_letters) + ["k" + c for c in ascii_lowercase]
    slots = dict(zip(hot, (n for n in names if n not in taken)))
    if not slots:
        return code
    out = [head[0], "local ", ",".join(slots.values()), "=", ",".join(slots), "\n"]
    at = head.end()
    for m in tail:
        if m[0] in slots and operand(m):
            out.extend((code[at:m.start()], slots[m[0]]))
            at = m.end()
    return "".join(out) + code[at:]
