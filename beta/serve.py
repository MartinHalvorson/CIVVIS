#!/usr/bin/env python3
"""Serve the local WASM channel."""

import functools
import http.server
import socketserver
import sys
import urllib.parse



# Operator 2026-11-26: "maybe change the url for this to be of the form:
# civvis.ai/edge-of-tomorrow. the others can be civvis.ai/debugger and
# civvis.ai/doctor-strange".
SIMULATOR_PAGES = ("/debugger", "/doctor-strange", "/doctor-strange-debugger", "/edge-of-tomorrow", "/moneyball", "/three-fronts", "/at-worlds-end")


def channel_path(path):
    """Map the local /wasm channel onto the published viewer.

    The viewer sits at the lane root now — publish.sh emits one complete
    lane per revision, viewer at its root with /home and /download beside it
    — so the channel maps straight onto the root rather than a test/
    subdirectory.
    """
    parsed = urllib.parse.urlsplit(path)
    if parsed.path == "/wasm":
        mapped = "/"
    elif parsed.path.startswith("/wasm/"):
        mapped = "/" + parsed.path.removeprefix("/wasm/")
    else:
        mapped = parsed.path
    # The simulator's own pages are the viewer at addresses of their own, as
    # beta/_worker.js serves them (`SIMULATOR_PAGES`): the page reads which
    # one it is off the address the browser holds, and is the root's file
    # (the file itself, not the folder, which would be answered with a
    # forward to an address with a slash on the end).
    if mapped in SIMULATOR_PAGES:
        mapped = "/index.html"
    if mapped == parsed.path:
        return path
    return urllib.parse.urlunsplit(("", "", mapped, parsed.query, parsed.fragment))


class Handler(http.server.SimpleHTTPRequestHandler):
    # Python's table has no entry for wasm, and `instantiateStreaming` refuses
    # anything that is not application/wasm.
    extensions_map = {
        **http.server.SimpleHTTPRequestHandler.extensions_map,
        ".wasm": "application/wasm",
        ".js": "text/javascript",
        ".json": "application/json",
        ".webp": "image/webp",
    }

    def translate_path(self, path):
        return super().translate_path(channel_path(path))

    def end_headers(self):
        self.send_header("Cache-Control", "no-store")
        super().end_headers()

    def log_message(self, fmt, *args):
        sys.stderr.write("  %s\n" % (fmt % args))


class Server(socketserver.ThreadingTCPServer):
    allow_reuse_address = True
    daemon_threads = True


def main():
    # The rating-host arguments are retired with the league (#2357); a
    # launcher that still passes them is served rather than refused, so an
    # older installed bundle keeps working across the transition.
    if len(sys.argv) not in (3, 5):
        raise SystemExit("usage: serve.py SITE_ROOT PORT")
    root, port = sys.argv[1], int(sys.argv[2])
    handler = functools.partial(Handler, directory=root)
    with Server(("127.0.0.1", port), handler) as server:
        server.serve_forever()


if __name__ == "__main__":
    main()
