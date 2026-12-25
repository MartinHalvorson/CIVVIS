#!/usr/bin/env python3
"""Open the site in Safari's engine and name what stands in the wrong place.

    python3 tools/safari_check.py                       # /test, on a Mac
    python3 tools/safari_check.py --site https://civvis.ai/ --out pictures

Every other check of the pages runs in Chrome. From 2026-12-23 to 25 the
standings' headings stood over other columns than their own, and the turn
number ran into the "/ 250" beside it, in Safari only (#9892, #9895); every
visitor with a Mac saw it and nothing here did.

Both were one kind of fault. WebKit had the right style and the right text, and
kept a layout it had made of older ones. So the question is put to the browser
itself: note where every element stands, take the whole page out of the layout
and put it back, and note it again. An element that moved stood in the wrong
place before. Chrome moves none on these pages.

Each page is asked several times while its game plays on. A page fails when an
element moved by more than two pixels, when a script failed or a file did not
load, when it gave no answer, and when a game that plays by itself stood still.

It takes a Mac with Apple's command line tools (`swiftc`). The program that
opens the page is `tools/safari_page.swift`; `.github/workflows/
safari-auto-6h.yml` runs this on a machine of GitHub's before each promotion.
"""

from __future__ import annotations

import argparse
import json
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from typing import NamedTuple

TOOLS = Path(__file__).resolve().parent


class View(NamedTuple):
    page: str
    width: int
    height: int
    phone: bool = False
    #: The game goes on without anybody pressing anything.
    plays: bool = False

    @property
    def name(self) -> str:
        return f"{self.page or 'front page'} {self.width}x{self.height}{' phone' if self.phone else ''}"


VIEWS = (
    View("", 1440, 900, plays=True),
    View("", 1000, 700, plays=True),
    View("", 390, 844, phone=True, plays=True),
    View("debugger", 1440, 900),
    View("debugger", 844, 390, phone=True),
    View("edge-of-tomorrow", 1440, 900),
)
#: Seconds to wait before each question. The turn number gains a digit at turn
#: 10 and at turn 100; GitHub's Mac was at turn 80 after 32 s.
WAITS = (8, 8, 12, 16)

#: What a browser says when a box it was watching changed size once more while it
#: told the page so. It tells the rest a picture later; nothing is wrong.
HARMLESS = "ResizeObserver loop"

#: What moves by itself is left out: an animation starts again when its element
#: comes back, and the clocks count. The rest is asked in one go, so no turn is
#: played between the two readings.
QUESTION = """(() => {
  const animated = () => new Set(document.getAnimations().map(x => x.effect && x.effect.target).filter(Boolean));
  const all = [...document.querySelectorAll("body *")].filter(e =>
    !(e.closest("svg") && e.tagName !== "svg") && !e.closest("[data-live-time], .live-fraction"));
  const boxes = () => all.map(e => { const r = e.getBoundingClientRect(); return [r.left, r.top, r.width, r.height]; });
  const moving = animated(), before = boxes(), body = document.body, shown = body.style.display;
  // WebKit keeps the place of a scrolled list by itself, but not of one that is
  // a size container, as the command deck is.
  const scrolled = all.filter(e => e.scrollTop || e.scrollLeft).map(e => [e, e.scrollTop, e.scrollLeft]);
  body.style.display = "none"; body.offsetWidth; body.style.display = shown;
  for (const [e, top, left] of scrolled) { e.scrollTop = top; e.scrollLeft = left; }
  const after = boxes(), moved = [];
  for (const e of animated()) moving.add(e);
  const byItself = e => { for (; e; e = e.parentElement) if (moving.has(e)) return true; return false; };
  all.forEach((e, i) => {
    const px = Math.max(...before[i].map((v, k) => Math.abs(v - after[i][k])));
    if (px <= 2 || byItself(e)) return;
    moved.push({ px: Math.round(px), text: (e.textContent || "").trim().replace(/\\s+/g, " ").slice(0, 24),
      element: e.tagName.toLowerCase() + (e.id ? "#" + e.id : "") + [...e.classList].slice(0, 2).map(c => "." + c).join("") });
  });
  moved.sort((x, y) => y.px - x.px);
  const turn = document.querySelector("#phone-turn, .turn-progress strong"), phone = document.querySelector("#phone-turn");
  return { boxes: all.length, moved: moved.length, worst: moved.slice(0, 6),
    turn: ((phone && phone.textContent.trim() ? phone : turn) || {}).textContent || "" };
})()"""


def faults(view: View, lines: list[dict]) -> list[str]:
    """What is wrong with a page, from what `safari_page` printed about it."""
    answers = [line["answer"] for line in lines if line.get("answer")]
    found = [f"after {line['at']:.0f} s: {line['failed']}" for line in lines if "failed" in line]
    if not answers:
        found.append("the page never answered")
    elif max(answer["boxes"] for answer in answers) < 100:
        found.append(f"only {max(answer['boxes'] for answer in answers)} elements on the page")
    for line in lines:
        answer = line.get("answer")
        if answer and answer["moved"]:
            worst = ", ".join(f"{w['element']} \"{w['text']}\" by {w['px']} px" for w in answer["worst"][:3])
            found.append(f"after {line['at']:.0f} s {answer['moved']} of {answer['boxes']} elements stood in the wrong place: {worst}")
    if view.plays and answers and len({answer["turn"] for answer in answers}) < 2:
        found.append(f"the game stood still at \"{answers[-1]['turn'].strip()}\"")
    ends = [line["messages"] for line in lines if "messages" in line]
    if not ends:
        found.append("the browser ended before its time")
    for message in dict.fromkeys(message for end in ends for message in end):
        if not message.startswith(HARMLESS):
            found.append(f"the page said: {message}")
    return found


def report(site: str, results: list[tuple[View, list[dict], list[str]]]) -> str:
    bad = sum(1 for _, _, found in results if found)
    rows = [f"## {site} in Safari's engine: {f'{bad} of {len(results)} pages are wrong' if bad else 'nothing is out of place'}", "",
            "| page | elements | out of place, each time asked | turn |", "|---|---|---|---|"]
    for view, lines, _ in results:
        answers = [line["answer"] for line in lines if line.get("answer")]
        rows.append(f"| {view.name} | {max((a['boxes'] for a in answers), default=0):,} | "
                    f"{', '.join(str(a['moved']) for a in answers) or 'no answer'} | {' → '.join(a['turn'].strip() for a in answers)} |")
    for view, _, found in results:
        rows += ["", f"**{view.name}**", *(f"- {fault}" for fault in found)] if found else []
    return "\n".join(rows) + "\n"


def look(program: Path, question: Path, site: str, view: View, out: Path | None) -> list[dict]:
    picture = str(out / view.name.replace(" ", "-")) if out else "-"
    command = [str(program), site + view.page, str(view.width), str(view.height), "1" if view.phone else "0",
               picture, str(question), *map(str, WAITS)]
    limit = sum(WAITS) + 60 * len(WAITS)
    try:
        text = subprocess.run(command, capture_output=True, text=True, timeout=limit).stdout
    except subprocess.TimeoutExpired as late:
        text = late.stdout.decode() if isinstance(late.stdout, bytes) else late.stdout or ""
    lines = []
    for line in text.splitlines():
        try:
            lines.append(json.loads(line))
        except ValueError:      # WebKit's own remarks, and a line cut short
            continue
    return [line for line in lines if isinstance(line, dict)]


def build(directory: Path) -> tuple[Path, Path]:
    program, question = directory / "safari_page", directory / "question.js"
    question.write_text(QUESTION, encoding="utf-8")
    subprocess.run(["swiftc", "-O", "-o", str(program), str(TOOLS / "safari_page.swift")], check=True)
    return program, question


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n", 1)[0])
    parser.add_argument("--site", default="https://civvis.ai/test/", help="the lane to open (default: %(default)s)")
    parser.add_argument("--out", type=Path, help="keep a picture of each page here, one for each question")
    parser.add_argument("--jobs", type=int, default=2, help="pages open at once (default: %(default)s)")
    options = parser.parse_args(argv)
    if sys.platform != "darwin":
        print("safari_check: Safari's engine is on a Mac only", file=sys.stderr)
        return 2
    site = options.site.rstrip("/") + "/"
    if options.out:
        options.out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as directory:
        program, question = build(Path(directory))
        with ThreadPoolExecutor(max(1, options.jobs)) as pool:
            seen = list(pool.map(lambda view: look(program, question, site, view, options.out), VIEWS))
    results = [(view, lines, faults(view, lines)) for view, lines in zip(VIEWS, seen)]
    print(report(site, results))
    return 1 if any(found for _, _, found in results) else 0


if __name__ == "__main__":
    sys.exit(main())
