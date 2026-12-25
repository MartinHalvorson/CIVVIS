#!/usr/bin/env python3
"""Give every page of a lane the title and picture a shared link shows.

    link_preview.py <lane directory>

A chat or a social site draws a pasted link from the page's `og:` tags and
runs none of its scripts. Until 2026-12-25 the simulator and the home page had
them and twelve pages did not, "Battle CIVVIS AI in Civ 6" among them, so
their links showed as bare text. A page that states its address (its
canonical link) and has no tags of its own gets them here, from its own title
and description, with the home page's picture. A new page needs nothing.
"""

from __future__ import annotations

import pathlib
import re
import sys

ADDRESS = re.compile(r'<link rel="canonical" href="(https://civvis\.ai/[^"]*)">')
TITLE = re.compile(r"<title>([^<]+)</title>")
WORDS = re.compile(r'<meta name="description" content="([^"]+)">')
PICTURE = re.compile(r'<meta (?:property="og:image(?::[a-z]+)?"|name="twitter:card") content="[^"]*">')


def with_preview(page: str, picture: str) -> str:
    """`page` with its tags after its address, or as it was when it has some
    or does not say what they need."""
    address, title, words = ADDRESS.search(page), TITLE.search(page), WORDS.search(page)
    if "og:title" in page or not (address and title and words):
        return page
    # The title and the description are escaped already: they are the page's own.
    tags = "\n".join((
        '<meta property="og:site_name" content="CIVVIS.ai">',
        '<meta property="og:type" content="website">',
        f'<meta property="og:url" content="{address[1]}">',
        '<meta property="og:title" content="%s">' % title[1].strip().replace('"', "&quot;"),
        f'<meta property="og:description" content="{words[1]}">',
        picture))
    return page[:address.end()] + "\n" + tags + page[address.end():]


def main(lane: pathlib.Path) -> int:
    pages = {path: path.read_text(encoding="utf-8") for path in sorted(lane.rglob("*.html"))}
    # The picture is the one the home page shows, so it is named in one place.
    home = next((text for text in pages.values()
                 if "og:image" in text and ADDRESS.search(text)), "")
    picture = "\n".join(PICTURE.findall(home))
    if not picture:
        print("link_preview: no page of this lane names a picture; links stay as they are")
        return 0
    given = 0
    for path, text in pages.items():
        new = with_preview(text, picture)
        if new != text:
            path.write_text(new, encoding="utf-8")
            given += 1
    print(f"   {given} page(s) given a link preview")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(pathlib.Path(sys.argv[1])))
