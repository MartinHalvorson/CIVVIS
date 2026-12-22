#!/usr/bin/env python3
"""Strip comments and redundant whitespace from published HTML pages.

Cloudflare re-encodes every HTML response on the fly at brotli quality 4
(beta/publish.sh), and HTML is never immutably cached, so every comment and
indented line in web/index.html (~115 KB of CSS comments alone) and beta/*.html
travels over the wire on every visit.

This pass runs on the assembled copy in beta/dist — never on tracked sources —
and uses the same pinned esbuild binary beta/publish.sh already uses for
assets/*.js to minify inline <style> CSS and inline JavaScript <script> blocks
safely (--minify-whitespace --charset=utf8 --legal-comments=none, preserving all
identifiers). <pre>, <textarea>, <script src=...>, and non-JS scripts such as
<script type="application/json"> are kept verbatim. When esbuild is unavailable
the script still strips HTML comments and line indentation.
"""

from __future__ import annotations

import argparse
import pathlib
import re
import shutil
import subprocess
import tempfile

ESBUILD = "esbuild@0.24.0"

# Match raw-text / comment regions in HTML in one left-to-right scan so HTML
# comments inside <script> or <style> strings are never misinterpreted as markup.
TOKEN_RE = re.compile(
    r"<!--[\s\S]*?-->"
    r"|(<style\b[^>]*>)([\s\S]*?)(</style\s*>)"
    r"|(<script\b[^>]*>)([\s\S]*?)(</script\s*>)"
    r"|(<pre\b[^>]*>[\s\S]*?</pre\s*>)"
    r"|(<textarea\b[^>]*>[\s\S]*?</textarea\s*>)",
    re.IGNORECASE,
)

ATTR_TYPE_RE = re.compile(
    r"""\btype\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+))""",
    re.IGNORECASE,
)
ATTR_SRC_RE = re.compile(r"\bsrc\s*=", re.IGNORECASE)
INDENT_RE = re.compile(r"[ \t]*\r?\n(?:[ \t]*\r?\n)*[ \t]*")

JS_MIME_TYPES = {
    "",
    "text/javascript",
    "application/javascript",
    "application/ecmascript",
    "text/ecmascript",
    "module",
}


def is_inline_js(open_tag: str) -> bool:
    if ATTR_SRC_RE.search(open_tag):
        return False
    if "data-engine-prefetch" in open_tag.lower():
        return False
    m = ATTR_TYPE_RE.search(open_tag)
    if not m:
        return True
    mime = (m.group(1) or m.group(2) or m.group(3) or "").strip().lower()
    mime = mime.split(";", 1)[0].strip()
    return mime in JS_MIME_TYPES


def collapse_html_whitespace(text: str) -> str:
    """Drop indentation and blank lines while preserving one newline as inline space."""
    return INDENT_RE.sub("\n", text)


def split_html(html: str) -> tuple[list[str], list[tuple[int, str, str]]]:
    """Return (parts, blocks) where each block is (part_index, ext, content)."""
    parts: list[str] = []
    blocks: list[tuple[int, str, str]] = []
    pos = 0
    for m in TOKEN_RE.finditer(html):
        if m.start() > pos:
            parts.append(collapse_html_whitespace(html[pos : m.start()]))
        if m.group(1) is not None:
            # <style>...</style>
            parts.append(m.group(1))
            body = m.group(2)
            if body.strip():
                blocks.append((len(parts), ".css", body))
                parts.append(body)
            else:
                parts.append("")
            parts.append(m.group(3))
        elif m.group(4) is not None:
            # <script>...</script>
            open_tag, body, close_tag = m.group(4), m.group(5), m.group(6)
            parts.append(open_tag)
            if is_inline_js(open_tag) and body.strip():
                blocks.append((len(parts), ".js", body))
                parts.append(body)
            else:
                parts.append(body)
            parts.append(close_tag)
        elif m.group(7) is not None:
            # <pre>...</pre>
            parts.append(m.group(7))
        elif m.group(8) is not None:
            # <textarea>...</textarea>
            parts.append(m.group(8))
        else:
            # <!-- comment -->: keep a newline if it stood between two lines so
            # adjacent tokens cannot merge.
            if "\n" in m.group(0):
                parts.append("\n")
        pos = m.end()
    if pos < len(html):
        parts.append(collapse_html_whitespace(html[pos:]))
    return parts, blocks


def run_esbuild_blocks(
    entries: list[tuple[str, str]],
    esbuild_bin: list[str] | None,
) -> list[str | None]:
    """Minify (ext, content) pairs in one esbuild pass; None keeps the original."""
    if not entries or not esbuild_bin:
        return [None] * len(entries)
    with tempfile.TemporaryDirectory(prefix="civvis-html-min-") as td:
        root = pathlib.Path(td)
        src_dir = root / "in"
        out_dir = root / "out"
        src_dir.mkdir()
        out_dir.mkdir()
        files: list[pathlib.Path] = []
        for idx, (ext, content) in enumerate(entries):
            p = src_dir / f"b{idx}{ext}"
            p.write_text(content, encoding="utf-8")
            files.append(p)
        cmd = [
            *esbuild_bin,
            *[str(p) for p in files],
            "--minify-whitespace",
            "--minify-syntax",
            "--minify-identifiers",
            "--charset=utf8",
            "--legal-comments=none",
            "--log-level=warning",
            f"--outdir={out_dir}",
        ]
        res = subprocess.run(cmd, capture_output=True, text=True)
        if res.returncode != 0:
            return [None] * len(entries)
        results: list[str | None] = []
        for p, (ext, original) in zip(files, entries):
            out_p = out_dir / p.name
            if not out_p.is_file():
                results.append(None)
                continue
            minified = out_p.read_text(encoding="utf-8").strip()
            # Guard against ever breaking out of a closing HTML tag.
            close_needle = "</script" if ext == ".js" else "</style"
            if close_needle in minified.lower() and close_needle not in original.lower():
                results.append(None)
            elif minified:
                results.append(minified)
            else:
                results.append(None)
        return results


def default_esbuild_cmd() -> list[str] | None:
    npx = shutil.which("npx")
    if not npx:
        return None
    return [npx, "--yes", ESBUILD]


def lane_html_files(lane: pathlib.Path) -> list[pathlib.Path]:
    found: list[pathlib.Path] = []
    for path in sorted(lane.rglob("*.html")):
        rel = path.relative_to(lane)
        if rel.parts and rel.parts[0] == "assets":
            continue
        if rel == pathlib.Path("404.html"):
            continue
        found.append(path)
    return found


def minify_lane(
    lane: pathlib.Path,
    esbuild_cmd: list[str] | None = None,
    use_esbuild: bool = True,
) -> tuple[int, int, int]:
    """Minify every HTML file in `lane`. Returns (file_count, bytes_before, bytes_after)."""
    pages = lane_html_files(lane)
    if not pages:
        return 0, 0, 0
    if esbuild_cmd is None and use_esbuild:
        esbuild_cmd = default_esbuild_cmd()

    parsed: list[tuple[pathlib.Path, list[str], list[tuple[int, str, str]], int]] = []
    all_entries: list[tuple[str, str]] = []
    before_total = 0

    for page in pages:
        raw = page.read_text(encoding="utf-8")
        before_total += len(raw.encode("utf-8"))
        parts, blocks = split_html(raw)
        start_idx = len(all_entries)
        for _, ext, body in blocks:
            all_entries.append((ext, body))
        parsed.append((page, parts, blocks, start_idx))

    minified_blocks = run_esbuild_blocks(all_entries, esbuild_cmd)

    after_total = 0
    for page, parts, blocks, start_idx in parsed:
        for offset, (part_idx, _, _) in enumerate(blocks):
            replacement = minified_blocks[start_idx + offset]
            if replacement is not None:
                parts[part_idx] = replacement
        out = "".join(parts)
        # Collapse any repeated blank lines introduced by stripped comments.
        out = re.sub(r"\n{2,}", "\n", out)
        page.write_text(out, encoding="utf-8")
        after_total += len(out.encode("utf-8"))

    return len(pages), before_total, after_total


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("lane", type=pathlib.Path)
    parser.add_argument("--no-esbuild", action="store_true")
    args = parser.parse_args()
    count, before, after = minify_lane(args.lane, use_esbuild=not args.no_esbuild)
    print(f"   minified {count} HTML page(s): {before:,} -> {after:,} bytes")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
