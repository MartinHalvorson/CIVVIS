#!/usr/bin/env python3
"""Give every published build dependency a content-addressed URL.

A lane's HTML is a moving pointer and is always revalidated. Once that fresh
page arrives, these query versions make the browser request a new URL for every
JS, WASM, or atlas whose bytes changed. Unchanged files keep the same URL and
remain safely reusable from cache.

The lane is the whole unit: the viewer at its root and the landing page's
photographs under home/ are versioned by the same pass, so no page in the lane
carries a hand-maintained hash. A reference that already has a `?v=` (an older
pinned revision's hand-written one) is re-derived from the actual bytes.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import pathlib
import re


ASSET_REFERENCE = re.compile(r'(["\'])(assets/[^"\'?#]+)(?:\?v=[0-9a-f]+)?\1')


def content_version(path: pathlib.Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def replace_regex_once(text: str, pattern: str, replacement, label: str) -> str:
    matches = list(re.finditer(pattern, text))
    if len(matches) != 1:
        raise ValueError(f"expected exactly one unversioned {label}; found {len(matches)}")
    m = matches[0]
    body = replacement(m) if callable(replacement) else replacement
    return text[:m.start()] + body + text[m.end():]


WORKER_SOURCE_RE = re.compile(r"(const\s+|,\s*)WORKER_SOURCE\s*=\s*null(?=[;,])")


def carry_worker(shim: str, worker: str) -> str:
    """Write worker.js into the shim that starts it, as a string of its text.

    A browser asks for a worker's script at its lowest priority, so on the
    site it was the last file of the page to arrive, after the engine it
    exists to compile. Carried in the shim there is nothing to ask for:
    the engine's thread starts when the shim runs. `json.dumps` writes a
    JavaScript string literal (every character outside ASCII escaped), and
    `</script` cannot occur in a file served as a script of its own."""
    matches = list(WORKER_SOURCE_RE.finditer(shim))
    if not matches:
        return shim
    if len(matches) != 1:
        raise ValueError(f"expected exactly one unversioned worker source slot in shim.js; found {len(matches)}")
    m = matches[0]
    prefix = m.group(1)
    space = " " if prefix.startswith("const") else ""
    replacement = f"{prefix}WORKER_SOURCE{space}={space}{json.dumps(worker)}"
    return shim[:m.start()] + replacement + shim[m.end():]


def replace_once(text: str, needle: str, replacement: str, label: str) -> str:
    count = text.count(needle)
    if count != 1:
        raise ValueError(f"expected exactly one unversioned {label}; found {count}")
    return text.replace(needle, replacement, 1)


def version_references(page_path: pathlib.Path, base: pathlib.Path) -> int:
    """Rewrite every assets/ reference in one file to a content-addressed URL.

    `base` is the directory the file's relative references resolve against —
    the file's own directory for a page, the lane root for the viewer script.
    Returns how many references were versioned; a reference to a file that
    does not exist on disk fails the build.
    """
    versioned = 0

    def version_asset(match: re.Match[str]) -> str:
        nonlocal versioned
        quote, relative = match.groups()
        asset_path = base / relative
        if not asset_path.is_file():
            raise FileNotFoundError(f"{page_path.name} references missing {relative}")
        versioned += 1
        return f"{quote}{relative}?v={content_version(asset_path)}{quote}"

    text = page_path.read_text(encoding="utf-8")
    text = ASSET_REFERENCE.sub(version_asset, text)
    page_path.write_text(text, encoding="utf-8")
    return versioned


def version_lane(lane: pathlib.Path) -> None:
    page_path = lane / "index.html"
    shim_path = lane / "shim.js"
    worker_path = lane / "worker.js"
    wasm_path = lane / "civvis.wasm"
    # The viewer's scripts moved out of the page into assets/*.js (#1289, and
    # further carves since). A lane pinned to a revision from before that — the
    # stable lane routinely is — keeps the script inline in index.html and ships
    # none of them, so an empty list is a shape, not an error.
    #
    # ⚠ EVERY SCRIPT, NOT `app.js`. Naming one file meant a later carve's atlas
    # references were never content-versioned, so a stale atlas could be served
    # from cache after the art changed — the exact staleness this module exists
    # to prevent.
    script_paths = sorted((lane / "assets").glob("*.js")) if (lane / "assets").is_dir() else []
    for required in (page_path, shim_path, worker_path, wasm_path):
        if not required.is_file():
            raise FileNotFoundError(f"published lane is missing {required.name}")

    wasm_version = content_version(wasm_path)
    worker_version = content_version(worker_path)

    # The page versions shim.js, while the shim versions its own two build
    # dependencies. Including those dependency hashes in the generated shim
    # also changes the shim's hash whenever either dependency changes.
    shim = shim_path.read_text(encoding="utf-8")
    shim = replace_regex_once(
        shim,
        r'(const\s+|,\s*)WASM_URL\s*=\s*new URL\("civvis\.wasm",\s*here\)\.href(?=[;,])',
        lambda m: f'{m.group(1)}WASM_URL = new URL("civvis.wasm?v={wasm_version}", here).href',
        "WASM URL in shim.js",
    )
    shim = replace_regex_once(
        shim,
        r'(const\s+|,\s*)WORKER_URL\s*=\s*new URL\("worker\.js",\s*here\)\.href(?=[;,])',
        lambda m: f'{m.group(1)}WORKER_URL = new URL("worker.js?v={worker_version}", here).href',
        "worker URL in shim.js",
    )
    shim = carry_worker(shim, worker_path.read_text(encoding="utf-8"))
    shim_path.write_text(shim, encoding="utf-8")
    shim_version = content_version(shim_path)

    page = page_path.read_text(encoding="utf-8")
    # Only a revision from before its shim could make the engine out of the
    # one a browser holds has the page ask for the engine itself
    # (beta/publish.sh, "The page itself no longer asks for the engine").
    if 'href="civvis.wasm"' in page:
        page = replace_once(
            page,
            'href="civvis.wasm"',
            f'href="civvis.wasm?v={wasm_version}"',
            "WASM preload in index.html",
        )
    page = replace_once(
        page,
        'src="shim.js"',
        f'src="shim.js?v={shim_version}"',
        "shim script in index.html",
    )
    # publish.sh names the shim in a preload link too, so that a server
    # sending the page's preloads ahead of the page sends the shim first
    # ("The shim is named to the server as well"). The link and the tag are
    # one address, or a browser fetches the shim twice.
    if 'href="shim.js"' in page:
        page = replace_once(
            page,
            'href="shim.js"',
            f'href="shim.js?v={shim_version}"',
            "shim preload in index.html",
        )
    page_path.write_text(page, encoding="utf-8")

    # The viewer's scripts carry the atlas references now. Version them inside
    # each script first, so a script's own bytes — and therefore the hash the
    # page requests it by — change whenever any atlas it names changes: the same
    # dependency-hash chaining the generated shim uses for the wasm and worker.
    # In a pre-app.js lane the references sit in the page and the page's own
    # pass covers them.
    referenced_assets = 0
    for script_path in script_paths:
        referenced_assets += version_references(script_path, lane)
    referenced_assets += version_references(page_path, lane)
    if referenced_assets == 0:
        raise ValueError("published viewer contains no unversioned atlas references")

    # The other pages of the lane. The landing page's photographs live in
    # home/assets and are referenced relative to the page; the downloads page
    # references no local assets today, and versioning zero of them is a
    # shape, not an error — verify.py asserts the files themselves ship.
    for page_dir in ("home", "download"):
        lane_page = lane / page_dir / "index.html"
        if lane_page.is_file():
            version_references(lane_page, lane / page_dir)

    prefetch_engine(lane, wasm_version)
    prefetch_pages(lane)


#: What every page of a lane but the simulator carries, so that a visitor who
#: goes on to the simulator finds its engine already in the browser: fetched
#: once the page has loaded and gone idle, at the browser's lowest priority,
#: and not at all on a connection that asks to save data or reports itself as
#: 2G/3G. On a first visit the engine is ~3.2 MB of the ~4 MB the simulator
#: fetches; once it is in the cache the simulator is drawn in well under a
#: second. Its arrival is noted where the simulator's shim reads it
#: (`civvis-engine-seen`), so the simulator then opens on a world of its own
#: rather than a baked one. Of the engine in parts it is noted besides that no
#: simulator has been opened with them (`ahead`): that one opens as a first visit
#: does, which is sooner (`ENGINE_AHEAD` in shim.js, 2027-01-01).
#:
#: Where the lane has its engine in parts (beta/engine_halves.mjs) those are
#: what is fetched, one after the other, and noted as the shim notes them (`civvis-engine-parts`). A visitor who goes on before it is all
#: in has the simulator ask for the first part, which the engine whole is no
#: help with: on a 5 Mbit/s phone, four seconds after the fetch began, the
#: world then played 7.4 s after the press, and 4.3 s with the parts fetched
#: (2026-12-25). A browser that has this engine, in either form, is sent
#: nothing more of it.
#:
#: Before the engine come the files of the simulator's first picture, about
#: 0.6 MB: the scripts its page names, and one of the bank's worlds, drawn by lot
#: here as the shim draws one there, and noted for it (`civvis-world-ahead`,
#: `WORLD_AHEAD_KEY` in shim.js). On a line of 10 Mbit/s they held the picture and
#: the first turn back by 0.45 s when the engine was there (2027-01-01). The
#: scripts are asked for by a browser that has the engine, too: most builds change
#: one of them and not the engine, and those that are unchanged come from its cache.
ENGINE_PREFETCH = """<script data-engine-prefetch>
(() => {
  const line = navigator.connection;
  if (line && (line.saveData || /2g|3g/.test(line.effectiveType || ""))) return;
  const url = new URL("%(up)scivvis.wasm?v=%(version)s", location.href).href;
  const parts = %(parts)s.map((part) => new URL(part, location.href).href);
  const kept = (key) => { try { return localStorage.getItem(key); } catch (_) { return null; } };
  const keep = (key, value) => { try { localStorage.setItem(key, value); } catch (_) {} };
  let held = null;
  try { held = JSON.parse(kept("civvis-engine-parts")); } catch (_) {}
  const scripts = %(scripts)s, worlds = %(worlds)s;
  const named = (note) => [note.first, note.second, note.third, note.fourth, note.fifth].filter(Boolean);
  const has = held && (parts.length ? [held.whole, ...named(held)].join() === [url, ...parts].join() : held.whole === url);
  const seen = kept("civvis-engine-seen") === url, inParts = parts.length > 0 && !seen;
  const fetchAhead = (next, as = "fetch") => new Promise((done) => {
    const hint = document.createElement("link");
    hint.rel = "prefetch";
    hint.as = as;
    if (as === "fetch") hint.crossOrigin = "anonymous";
    hint.href = new URL(next, location.href).href;
    hint.onload = () => done(hint.href);
    hint.onerror = () => done(null);
    document.head.appendChild(hint);
  });
  const begin = async () => {
    const world = has || seen ? undefined : worlds[Math.floor(Math.random() * worlds.length)];
    await Promise.all([...scripts.map((script) => fetchAhead(script, "script")),
      world && fetchAhead(world).then((came) => { if (came) keep("civvis-world-ahead", came); })]);
    if (has) return;
    for (const next of inParts ? parts : [url]) if (!await fetchAhead(next)) return;
    if (inParts) keep("civvis-engine-parts", JSON.stringify({ whole: url, first: parts[0], second: parts[1], third: parts[2], fourth: parts[3], fifth: parts[4], ahead: true }));
    else keep("civvis-engine-seen", url);
  };
  const idle = () => window.requestIdleCallback
    ? requestIdleCallback(begin, { timeout: 4000 }) : setTimeout(begin, 1500);
  if (document.readyState === "complete") idle();
  else addEventListener("load", idle, { once: true });
})();
</script>
"""


#: The table engine_halves.mjs writes into the shim, as it writes it and as
#: the minifier leaves it. A lane from before 2026-12-31 has two parts, and those
#: of that day three and four.
ENGINE_HALVES = re.compile(r'\bENGINE_HALVES\s*=\s*\{\s*"?first"?:\s*"([^"]+)",\s*"?second"?:\s*"([^"]+)"'
                           r'(?:,\s*"?third"?:\s*"([^"]+)")?(?:,\s*"?fourth"?:\s*"([^"]+)")?'
                           r'(?:,\s*"?fifth"?:\s*"([^"]+)")?')


def engine_parts(lane: pathlib.Path) -> list[str]:
    """The addresses of the lane's engine in parts, from its root, or none
    for a lane that has it whole only."""
    shim = lane / "shim.js"
    found = ENGINE_HALVES.search(shim.read_text(encoding="utf-8")) if shim.is_file() else None
    return [part for part in found.groups() if part] if found else []


#: The scripts the simulator's page loads by itself, as `version_lane` leaves them.
PAGE_SCRIPT = re.compile(r'<script\b[^>]*\ssrc="([\w./-]+\.js\?v=[0-9a-f]+)"')
#: The worlds of the bank `bake_openings.mjs` writes into the shim: a seed and the
#: version of its file. Its own come before those of the simulator's other pages (`modes`).
OPENING_BANK = re.compile(r'\bOPENING_BANK\s*=\s*\{(?:(?!\bmodes\b).)*?\bseeds"?:\s*\{([^}]*)\}', re.S)


def first_picture(lane: pathlib.Path) -> tuple[list[str], list[str]]:
    """The addresses, from the lane's root, of what the simulator draws its first
    picture with: every script its page names, and every world of the bank."""
    page, shim = lane / "index.html", lane / "shim.js"
    scripts = list(dict.fromkeys(PAGE_SCRIPT.findall(page.read_text(encoding="utf-8")))) if page.is_file() else []
    bank = OPENING_BANK.search(shim.read_text(encoding="utf-8")) if shim.is_file() else None
    worlds = re.findall(r'"?(\d+)"?:\s*"([0-9a-f]+)"', bank.group(1)) if bank else []
    return scripts, [f"assets/openings/{seed}.json.gz?v={version}" for seed, version in worlds]


def prefetch_engine(lane: pathlib.Path, wasm_version: str) -> int:
    """Give every page of the lane but the simulator the engine prefetch, and
    with it that of the simulator's first picture.

    Discovered, not listed: any `index.html` below the lane root is a page.
    The engine's address is the lane root's, as many directories up as the
    page is deep. Each file is written with those directories in front of it:
    what a page names is looked for from where the page is, by the checks of a
    publish too (`check_pictures` in verify.py, held_versions.py), and a name
    from the lane's root failed every publish of 2026-12-26. Returns how many
    pages carry it."""
    carried = 0
    parts = engine_parts(lane)
    scripts, worlds = first_picture(lane)
    for page_path in sorted(lane.glob("*/**/index.html")):
        relative = page_path.relative_to(lane)
        if relative.parts[0] == "assets":
            continue
        text = page_path.read_text(encoding="utf-8")
        if "data-engine-prefetch" in text:
            continue
        up = "../" * (len(relative.parts) - 1)
        snippet = ENGINE_PREFETCH % {"up": up, "version": wasm_version,
                                     **{name: json.dumps([up + file for file in files])
                                        for name, files in (("parts", parts), ("scripts", scripts), ("worlds", worlds))}}
        end = text.rfind("</body>")
        text = text[:end] + snippet + text[end:] if end != -1 else text + snippet
        page_path.write_text(text, encoding="utf-8")
        carried += 1
    return carried


#: What every page of a lane carries, so that the page a visitor is about to
#: open is already in the browser when they press: speculation rules that
#: fetch a page of this site once the pointer has rested on its link (Chrome
#: and Edge at `moderate`: about 200 ms of hover, or the press itself on a
#: touch screen). A page here is HTML with everything it draws inside it, so
#: with the document in hand the next page is drawn at once. Measured
#: 2026-12-23 in Chrome against a server that answers in 300 ms with this
#: site's own `Cache-Control` (`max-age=0, must-revalidate`): the next page's
#: first paint fell from 320 ms to 12 ms.
#:
#: It is `prefetch`, the document alone, and never `prerender`: a prerendered
#: simulator would start its world and its WebGL context on a hover. No page
#: is fetched for a link that opens elsewhere, downloads, or carries a query
#: (an address that asks for something). The browser keeps two such pages at
#: most, fetches none when the visitor has asked it to save data or has
#: turned preloading off, and a browser that does not know the rules reads
#: past them.
PAGE_PREFETCH = """<script type="speculationrules" data-page-prefetch>
{"prefetch":[{"where":{"and":[{"href_matches":"/*"},{"not":{"href_matches":"/*\\\\?(.+)"}},{"not":{"selector_matches":"[download], [target=_blank]"}}]},"eagerness":"moderate"}]}
</script>
"""


def prefetch_pages(lane: pathlib.Path) -> int:
    """Give every page of the lane the rules that fetch the next page ahead
    (`PAGE_PREFETCH`), the simulator's included: its links to the other pages
    are a visitor's way on from it. Discovered, not listed, as
    `prefetch_engine` does. Returns how many pages carry them."""
    carried = 0
    for page_path in sorted(lane.glob("**/index.html")):
        if page_path.relative_to(lane).parts[0] == "assets":
            continue
        text = page_path.read_text(encoding="utf-8")
        if "data-page-prefetch" in text:
            continue
        end = text.rfind("</body>")
        text = text[:end] + PAGE_PREFETCH + text[end:] if end != -1 else text + PAGE_PREFETCH
        page_path.write_text(text, encoding="utf-8")
        carried += 1
    return carried


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("lane", type=pathlib.Path)
    args = parser.parse_args()
    version_lane(args.lane)
    print(f"   content-versioned build files in {args.lane}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
