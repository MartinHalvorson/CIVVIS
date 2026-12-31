"""Close over immutable callees instead of indexing F at every direct call."""
from collections import Counter
from collections.abc import Iterable
import re
from string import ascii_letters

from .templates import CAPTURES

_HEAD = re.compile(r"^(?:F\[\d+\]|L\[\d+\]\[\d+\])=function\(m\b")
_CALL = re.compile(r"(?<![\w.:])(F\[\d+\])\(")
_UNSAFE = re.compile(r"""["']|--|\[\[|\by[a-zA-Z]\b""")
# These fragments can sit between two functions without introducing any
# page locals. Leave their contents and their order unchanged.
_DEFINITIONS = ("F[", "L[", "J[", "D.make", "do\nlocal function f(")
# One setter per block. It closes over F and at most 52 names. The bodies
# themselves get the same budget as templates, never both sets of captures.
_NAMES = ["y" + c for c in ascii_letters]


def _block(group, slots, limit):
    # Wait for all pages, including any aliases and native wrappers. Calling
    # the setters once then also resolves forward calls and mutual recursion.
    names = ",".join(slots.values())
    head = (f"do\nlocal {names}\nD.ready[#D.ready+1]=function() "
            f"{names}={','.join(slots)} end\n")
    parts = [head]
    for code, direct in group:
        if direct:
            code = _CALL.sub(lambda m: slots[m[1]] + "(" if m[1] in direct else m[0], code)
        parts.append(code)
    parts.append("end\n")
    if sum(map(len, parts)) <= limit:
        yield "".join(parts)
    else:
        # Adding the bindings must never push an existing body over the cap.
        for code, _ in group:
            yield code


def bind_calls(chunks: Iterable[str], limit: int) -> Iterable[str]:
    """Share a small set of callees across adjacent complete functions."""
    group, slots, size = [], {}, 0
    for code in chunks:
        if not code:
            continue
        direct = {}
        safe = code.startswith(_DEFINITIONS) and not _UNSAFE.search(code)
        if safe and _HEAD.match(code):
            direct = dict(Counter(_CALL.findall(code)).most_common(CAPTURES))
        # Keep groups small so page breaks don't waste much space. A single
        # large function can still use up to the entire page.
        if group and (not safe or len(slots.keys() | direct.keys()) > len(_NAMES)
                      or size + len(code) > 32768):
            yield from _block(group, slots, limit)
            group, slots, size = [], {}, 0
        if not direct and not group:
            yield code
            continue
        for target in direct:
            if target not in slots:
                slots[target] = _NAMES[len(slots)]
        group.append((code, direct))
        size += len(code)
    if group:
        yield from _block(group, slots, limit)
