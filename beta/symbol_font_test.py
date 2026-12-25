#!/usr/bin/env python3
"""The game page names the font its icon characters come from.

A browser that finds no glyph for ◆ or ⚔ in the interface font looks through
the computer's other fonts for one, and it does so once for nearly every icon
on the page. `web/index.html` gives the icons a font by name instead
("CIVVIS Symbols", Windows' own Segoe UI Symbol). The rule must cover every
icon the page uses, or a new one brings the search back; and it must leave out
the characters a browser draws in colour, or ⚡ turns grey.

    python3 beta/symbol_font_test.py
"""

from __future__ import annotations

import pathlib
import re
import unittest

ROOT = pathlib.Path(__file__).resolve().parent.parent
PAGE = (ROOT / "web" / "index.html").read_text(encoding="utf-8")

#: The arrows, technical signs, shapes, dingbats and Braille dots icons are
#: made of. Box drawing and blocks (U+2500-259F) are text, not icons.
ICONS = [*range(0x2190, 0x2500), *range(0x25A0, 0x2C00)]


def spread(*parts: int | tuple[int, int]) -> frozenset[int]:
    return frozenset(
        code
        for part in parts
        for code in (range(part[0], part[1] + 1) if isinstance(part, tuple) else (part,))
    )


#: `Emoji_Presentation=Yes` below U+2C00 (Unicode's emoji-data.txt): drawn in
#: colour without being asked to.
COLOUR = spread(
    (0x231A, 0x231B), (0x23E9, 0x23EC), 0x23F0, 0x23F3, (0x25FD, 0x25FE),
    (0x2614, 0x2615), (0x2648, 0x2653), 0x267F, 0x2693, 0x26A1,
    (0x26AA, 0x26AB), (0x26BD, 0x26BE), (0x26C4, 0x26C5), 0x26CE, 0x26D4,
    0x26EA, (0x26F2, 0x26F3), 0x26F5, 0x26FA, 0x26FD, 0x2705,
    (0x270A, 0x270B), 0x2728, 0x274C, 0x274E, (0x2753, 0x2755), 0x2757,
    (0x2795, 0x2797), 0x27B0, 0x27BF, (0x2B1B, 0x2B1C), 0x2B50, 0x2B55,
)


def covered(page: str) -> frozenset[int]:
    """The characters the page's own rule hands to the symbol font."""
    ranges = re.search(r"unicode-range:([^;}]*)", rule(page))[1]
    ends = [
        [int(end, 16) for end in part.strip().removeprefix("U+").split("-")]
        for part in ranges.split(",")
    ]
    return spread(*((one[0], one[-1]) for one in ends))


def rule(page: str) -> str:
    found = re.findall(r"@font-face\s*\{[^}]*\}", page)
    if len(found) != 1:
        raise AssertionError(f"{len(found)} @font-face rules in web/index.html, not 1")
    return found[0]


class TheIconsHaveAFont(unittest.TestCase):
    def test_the_rule_names_a_font_of_the_computer_and_fetches_nothing(self) -> None:
        self.assertIn('font-family: "CIVVIS Symbols";', rule(PAGE))
        self.assertEqual(re.findall(r"src:([^;]*);", rule(PAGE)), [' local("Segoe UI Symbol")'])
        # A computer without that font shows its own icons meanwhile.
        self.assertIn("font-display: swap;", rule(PAGE))

    def test_the_interface_font_asks_it_second(self) -> None:
        # First, it would take → and ● from the interface font, which has them;
        # last, it would come after all the names Windows does not have.
        stack = re.findall(r"--font-ui:\s*([^;]*);", PAGE)
        self.assertEqual(len(stack), 1)
        self.assertEqual(
            [name.strip() for name in stack[0].split(",")][:2],
            ["system-ui", '"CIVVIS Symbols"'],
        )

    def test_every_icon_is_covered_and_no_colour_one_is(self) -> None:
        self.assertEqual(covered(PAGE), frozenset(ICONS) - COLOUR)

    def test_no_sign_of_the_page_is_a_wide_one(self) -> None:
        # ＋ (U+FF0B) had the browser load a Chinese font for the zoom button.
        markup = re.sub(r"<!--.*?-->", "", PAGE, flags=re.S)
        wide = sorted({char for char in markup if 0xFF01 <= ord(char) <= 0xFF5E})
        self.assertEqual(wide, [])
        self.assertIn('aria-label="Zoom in">+</button>', PAGE)


if __name__ == "__main__":
    unittest.main()
