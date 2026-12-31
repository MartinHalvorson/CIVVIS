#!/usr/bin/env python3
"""Build the globe's vector fill and write it into the script that runs it.

    python3 tools/globe_fill.py            build tools/globe_fill.rs into web/assets/app_setup.js
    python3 tools/globe_fill.py --check    say whether the script holds the build of the source there is

It needs `rustc` with the `wasm32-unknown-unknown` target, which building the
site's engine needs too. A page and its tests need neither: the eight kilobytes
are kept in the script (`PLANET_SOFT_FILL`), with the first of the source's
SHA-256 beside them, and `beta/globe_soft_test.py` asks the `--check` question.
"""

from __future__ import annotations

import base64
import hashlib
import pathlib
import re
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
SOURCE = ROOT / "tools" / "globe_fill.rs"
SCRIPT = ROOT / "web" / "assets" / "app_setup.js"
HELD = re.compile(r'^const PLANET_SOFT_FILL_OF = "([0-9a-f]*)", PLANET_SOFT_FILL =\n  "([A-Za-z0-9+/=]*)";$', re.M)


def named() -> str:
    """The source by its content."""
    return hashlib.sha256(SOURCE.read_bytes().replace(b"\r\n", b"\n")).hexdigest()[:16]


def built() -> bytes:
    with tempfile.TemporaryDirectory() as work:
        out = pathlib.Path(work) / "globe_fill.wasm"
        subprocess.run(
            ["rustc", "--edition", "2021", "--crate-type", "cdylib", "--target", "wasm32-unknown-unknown",
             "-C", "target-feature=+simd128", "-C", "opt-level=3", "-C", "panic=abort", "-C", "lto=fat",
             "-C", "strip=symbols", "-C", "link-arg=-zstack-size=4096", "-C", "link-arg=--export=__heap_base",
             # A panic location in the module should not name the checkout.
             "-o", str(out), str(SOURCE.relative_to(ROOT))], cwd=ROOT, check=True)
        return out.read_bytes()


def main(asked: list[str]) -> int:
    script = SCRIPT.read_text(encoding="utf-8")
    held = HELD.search(script)
    if held is None:
        print("web/assets/app_setup.js has no PLANET_SOFT_FILL to write", file=sys.stderr)
        return 2
    if asked == ["--check"]:
        same = held[1] == named()
        print("the script holds this source's build" if same else "tools/globe_fill.rs changed: run tools/globe_fill.py")
        return 0 if same else 1
    if asked:
        print(__doc__, file=sys.stderr)
        return 2
    code = built()
    now = f'const PLANET_SOFT_FILL_OF = "{named()}", PLANET_SOFT_FILL =\n  "{base64.b64encode(code).decode()}";'
    SCRIPT.write_text(script[:held.start()] + now + script[held.end():], encoding="utf-8")
    print(f"{len(code)} bytes written into {SCRIPT.relative_to(ROOT)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
