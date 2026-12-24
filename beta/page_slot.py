"""The slot a page keeps for its data, and the one way to fill it.

A page of the site is committed with an empty slot,
`<script type="application/json" id="NAME">null</script>`, and its builder
(`*_page.py`) writes the record into it when the site is published. The page's
own script reads the slot, so the figures are never written into the markup.
"""

from __future__ import annotations

import json
import re


def named(name: str) -> re.Pattern[str]:
    """The slot with this `id`: the opening tag, what the slot holds, the closing tag."""
    return re.compile(rf'(<script type="application/json" id="{re.escape(name)}">)(.*?)(</script>)', re.S)


def fill(slot: re.Pattern[str], page: str, data: object) -> str | None:
    """`page` with `data` in its `slot`, or `None` when it has no such slot."""
    # `<` is escaped so no name or sentence can close the script element.
    text = json.dumps(data, ensure_ascii=False, separators=(",", ":")).replace("<", "\\u003c")
    filled, count = slot.subn(lambda m: m[1] + text + m[3], page, count=1)
    return filled if count else None
