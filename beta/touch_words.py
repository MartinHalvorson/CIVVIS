#!/usr/bin/env python3
"""Let a finger read the hovers of every page of a lane.

    touch_words.py <lane directory>

The charts explain their figures and symbols in hovers, which a phone does not
have. `web/assets/app_touch.js` shows those words to a finger that holds or
taps, and the viewer loads it as a file. Every other page is one file with no
shared script, so it gets the same text here, once, at the end of its head. A
new page needs nothing.
"""

from __future__ import annotations

import pathlib
import sys

SCRIPT = "assets/app_touch.js"
MARK = '<script data-touch-words>'


def with_words(page: str, script: str) -> str:
    """`page` with the script, or as it was when it has it or has no head."""
    if SCRIPT in page or MARK in page or "</head>" not in page:
        return page
    return page.replace("</head>", f"{MARK}\n{script}</script>\n</head>", 1)


def main(lane: pathlib.Path) -> int:
    source = lane / SCRIPT
    if not source.is_file():
        print("touch_words: this lane has no app_touch.js; its hovers stay a mouse's")
        return 0
    script, given = source.read_text(encoding="utf-8"), 0
    for path in sorted(lane.rglob("*.html")):
        text = path.read_text(encoding="utf-8")
        new = with_words(text, script)
        if new != text:
            path.write_text(new, encoding="utf-8")
            given += 1
    print(f"   {given} page(s) let a finger read their hovers")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(pathlib.Path(sys.argv[1])))
