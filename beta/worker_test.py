#!/usr/bin/env python3
"""Exercise `beta/_worker.js` — the site's routing — without deploying it.

Everything civvis.ai does *before* a file is served lives in that one module:
the forward from the apex to the YouTube channel, the landing page's move to
`/home`, and the password on `/test`. None of it is exercised by opening the
bundle in a browser, because a static server never runs it, so the whole file
is invisible to `verify.py`'s browser check. That is the exact shape of failure
the gate has already had once — written as a Pages `functions/` directory it was
silently left out of a deploy and the test lane was wide open with nothing to say so.

`verify.py --no-gate` skips this class of check entirely, and the full check
needs `npx wrangler`, which means Node — so on a machine without it the routing
is never checked at all. This needs only Chrome and the standard library: the
module is a Workers module, and a Workers module is ES2020 plus `Request`,
`Response`, `Headers` and `crypto.subtle`, all of which a browser has. So it is
imported into a page and *called*, with `env.ASSETS` stubbed to report which
file would have been served.

    ./beta/worker_test.py
    ./beta/worker_test.py --chrome <path>
"""

from __future__ import annotations

import argparse
import functools
import hashlib
import http.server
import json
import pathlib
import re
import secrets
import shutil
import socketserver
import sys
import tempfile
import threading
import time

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from headless import Chrome, Devtools, find_chrome, free_port  # noqa: E402

# The page that loads the worker and hands it fabricated requests.
#
# `env.ASSETS` answers every request with the path it was asked for, so a test
# can tell "served the landing page" from "served the test lane" without any of the
# bundle being present.
HARNESS = """<!doctype html><meta charset="utf-8"><title>worker</title>
<script type="module">
// A browser is a stand-in for the Workers runtime, and it differs in exactly
// one place that matters here: `Cookie` and `Set-Cookie` are *forbidden header
// names* on the web, so a browser drops them from any `Request` or `Response`
// built with them. Workers keeps both — cookies are the whole mechanism there.
// Left alone, that difference makes a perfectly working password gate report
// that it never sets a cookie and never sees one, which is a false alarm and,
// worse, a false all-clear if it ever went the other way.
//
// So both classes are subclassed to carry the headers the browser discards,
// and the module is imported *after* that is in place. This is the harness
// bending to match the runtime, not the module being changed to suit the
// harness — but it does mean the authority on the door is still `verify.py`'s
// `check_gate`, which runs the real thing under wrangler.
const RealRequest = Request;
const RealResponse = Response;

function collect(headers) {
  const out = new Headers();
  if (!headers) return out;
  if (typeof headers.forEach === "function") headers.forEach((v, k) => out.set(k, v));
  else for (const [k, v] of Object.entries(headers)) out.set(k, v);
  return out;
}

globalThis.Request = class extends RealRequest {
  constructor(input, init) {
    super(input, init);
    const kept = collect(super.headers);
    if (init && init.headers) collect(init.headers).forEach((v, k) => kept.set(k, v));
    else if (input instanceof RealRequest && input.__headers) {
      input.__headers.forEach((v, k) => kept.set(k, v));
    }
    this.__headers = kept;
  }
  get headers() { return this.__headers; }
};

globalThis.Response = class extends RealResponse {
  constructor(body, init) {
    super(body, init);
    this.__headers = collect(init && init.headers);
  }
  get headers() { return this.__headers; }
};

const worker = (await import("./_worker.js")).default;

// Each lane states its own build, as the published lanes do, so a check can
// tell which lane's build.json something read.
const laneBuilds = { "/build.json": "stable01", "/test/build.json": "head0002" };
const laneBuilt = { "/build.json": "2026-11-26T17:48:29Z", "/test/build.json": "2026-11-26T18:12:03Z" };

const env = {
  ASSETS: {
    fetch: (request) => {
      const path = new URL(request.url).pathname;
      if (path in laneBuilds) {
        return new Response(JSON.stringify({ short: laneBuilds[path], built_at: laneBuilt[path] }), {
          status: 200,
          headers: { "Content-Type": "application/json" },
        });
      }
      return new Response("asset:" + path, {
        status: 200,
        headers: { "Content-Type": "text/html" },
      });
    },
  },
};

// The report endpoint's outbound call to api.github.com, intercepted: the
// test records what would have been filed and answers with a scripted reply,
// so no real issue is ever opened by a test run.
window.githubCalls = [];
// What the endpoint reads first: the newest reports, none of late.
window.githubReads = [];
window.githubRecent = [];
window.githubReply = {
  status: 201,
  body: { html_url: "https://github.com/someone/civvis/issues/999", number: 999 },
};
const realFetch = globalThis.fetch.bind(globalThis);
globalThis.fetch = async (resource, init) => {
  const target = typeof resource === "string" ? resource : resource.url;
  if (target.startsWith("https://api.github.com/")) {
    const headers = (init && init.headers) || {};
    if (!init || !init.method) {
      window.githubReads.push(target);
      return new Response(JSON.stringify(window.githubRecent), { status: 200 });
    }
    window.githubCalls.push({
      url: target,
      method: (init && init.method) || "GET",
      auth: headers.Authorization || "",
      agent: headers["User-Agent"] || "",
      payload: JSON.parse((init && init.body) || "{}"),
    });
    return new Response(JSON.stringify(window.githubReply.body), { status: window.githubReply.status });
  }
  return realFetch(resource, init);
};

// A deployment that holds `.br` copies: those are real files, anything else is
// the same stand-in as above.
const compressedEnv = {
  ASSETS: {
    fetch: (request) => {
      const path = new URL(request.url).pathname;
      return new Response("asset:" + path, {
        status: 200,
        headers: { "Content-Type": path.endsWith(".br") ? "application/octet-stream" : "text/html" },
      });
    },
  },
};

// A deployment that holds exactly `files`, as Pages answers for one: a file
// it holds with the file, anything else with its 404 page. `bare` is an
// asset layer that says 404 and sends no page with it. A file has a
// validator, and a request that names it is told its copy is still good, as
// Pages tells it: the asset layer answers a conditional request itself.
//
// `retained` is what Pages goes on serving from an earlier deployment: for up
// to a week, an address it has served a file at is answered with that file
// after a deployment has dropped it, with a 200 and nothing to tell it by
// ("asset retention"; seen on civvis.ai on 2026-12-15, the first day a lane's
// engine was left out of the upload). It is kept by the whole address, so
// the same path with another query is answered as this deployment has it.
const deployedEnv = (files, bare, retained = []) => ({
  ASSETS: {
    fetch: (request) => {
      const asked = new URL(request.url);
      const path = asked.pathname;
      if (!files.includes(path) && retained.includes(path + asked.search)) {
        return new Response(request.method === "HEAD" ? null : "retained:" + path,
          { status: 200, headers: { "Content-Type": "application/wasm", ETag: `"retained:${path}"` } });
      }
      if (!files.includes(path)) {
        // "root": a deployment with no 404 page, where Pages sends the root
        // page, as found, for an address with nothing at it.
        if (bare === "root") return new Response("asset:/", { status: 200, headers: { "Content-Type": "text/html; charset=utf-8" } });
        // "down": an asset layer that cannot say, and says so with a page.
        if (bare === "down") return new Response("asset:down", { status: 503, headers: { "Content-Type": "text/html; charset=utf-8" } });
        if (bare) return new Response(null, { status: 404 });
        return new Response("asset:/404.html", { status: 404, headers: { "Content-Type": "text/html; charset=utf-8" } });
      }
      const validator = `"of:${path}"`;
      if (request.headers.get("If-None-Match") === validator) {
        return new Response(null, { status: 304, headers: { ETag: validator } });
      }
      const type = path.endsWith(".wasm") ? "application/wasm"
        : path.endsWith(".js") ? "text/javascript" : "application/octet-stream";
      // A part of the file, as Pages answers a request that names one (a
      // browser resuming a download it was cut off in asks for the rest).
      const whole = "asset:" + path;
      if (request.headers.get("Range") === "bytes=0-5") {
        return new Response(request.method === "HEAD" ? null : whole.slice(0, 6),
          { status: 206, headers: { "Content-Type": type, ETag: validator, "Content-Range": `bytes 0-5/${whole.length}` } });
      }
      return new Response(request.method === "HEAD" ? null : whole,
        { status: 200, headers: { "Content-Type": type, ETag: validator } });
    },
  },
});

// A deployment as Pages serves one: a page leaves the asset layer with a
// `Link` header made from the preload links in its head, and a file that is
// not a page with whatever `Link` header it was given.
const linkedEnv = {
  ASSETS: {
    fetch: (request) => {
      const path = new URL(request.url).pathname;
      if (path in laneBuilds) return env.ASSETS.fetch(request);
      const page = !path.endsWith(".json");
      return new Response("asset:" + path, {
        status: 200,
        headers: {
          "Content-Type": page ? "text/html; charset=utf-8" : "application/json",
          Link: '<shim.js?v=0f0f>; rel="preload"; as=script, <assets/app.js?v=1e1e>; rel="preload"; as=script',
        },
      });
    },
  },
};

// A deployment whose lanes say which pages they carry, as published lanes do
// (`pages` in build.json): `listed` is the list per lane, "" and "/test".
// Every other address is the same stand-in as above, which is the point: the
// stand-in answers anything, as the asset layer answers a page it kept from
// an earlier deployment.
// `simulator` is, per lane, whether its build says it has the simulator's own
// pages at addresses of their own (`simulator_pages`).
const listingEnv = (listed, simulator = {}) => ({
  ASSETS: {
    fetch: (request) => {
      const path = new URL(request.url).pathname;
      if (path in laneBuilds) {
        const lane = path.slice(0, -"/build.json".length);
        const build = { short: laneBuilds[path], pages: listed[lane] };
        if (simulator[lane]) build.simulator_pages = ["debugger", "doctor-strange", "edge-of-tomorrow"];
        return new Response(JSON.stringify(build), {
          status: 200,
          headers: { "Content-Type": "application/json" },
        });
      }
      return new Response("asset:" + path, { status: 200, headers: { "Content-Type": "text/html" } });
    },
  },
});

// A deployment whose lanes have their pages packed ahead, where `packed`
// says so of the lane ("" and "/test"), as `page_copies` in its build.json
// does. Every address is answered, an `index.html.br` too: a lane that does
// not say it has copies is answered with an earlier deployment's.
const packedEnv = (packed) => ({
  ASSETS: {
    fetch: (request) => {
      const path = new URL(request.url).pathname;
      if (path in laneBuilds) {
        const lane = path.slice(0, -"/build.json".length);
        return new Response(JSON.stringify({
          short: laneBuilds[path], built_at: laneBuilt[path], pages: ["home", "charts/general"], page_copies: packed[lane],
        }), { status: 200, headers: { "Content-Type": "application/json" } });
      }
      const copy = path.endsWith(".br");
      return new Response("asset:" + path, {
        status: 200,
        headers: copy ? { "Content-Type": "application/octet-stream", ETag: '"the copy"' } : { "Content-Type": "text/html" },
      });
    },
  },
});

// What a deployment says it holds, by version: each lane's `versions.json`
// (beta/held_versions.py). Every stand-in above holds these files, each at
// `__HELD__`, unless a check says what its lanes hold: `held` is the list
// per lane, "" and "/test", as an object, or as the text of the file where
// a check wants one that is no list; a lane it leaves out has no file, and
// `held: null` is a deployment from before there was one. The file is
// answered ahead of whatever the stand-in would have said of its address,
// and counted: a deployment's list is read once, not once a request.
const heldByDefault = Object.fromEntries([
  "civvis.wasm", "shim.js", "worker.js", "assets/app.js", "assets/app_setup.js", "assets/engine-halves/0123456789abcdef.bin",
  "assets/feature-atlas.webp", "home/assets/civvis-sim.webp", "assets/openings/123.json.gz",
  "assets/openings/0123456789ab-77.json.gz",
  "assets/engine-deltas/abc.bin.gz", "assets/civ6-unit-flags.webp",
].map((name) => [name, "__HELD__"]));
const sayingWhatItHolds = (chosen, held, count) => {
  const lists = held === undefined ? { "": heldByDefault, "/test": heldByDefault } : held;
  const assets = chosen.ASSETS;
  return {
    ...chosen,
    ASSETS: {
      fetch: (request) => {
        const path = new URL(request.url).pathname;
        const lane = path === "/versions.json" ? "" : path === "/test/versions.json" ? "/test" : null;
        if (lane === null) return assets.fetch(request);
        count.lists += 1;
        if (lists && lists[lane] === "down") throw new Error("the asset layer is down");
        if (!lists || lists[lane] === undefined) return assets.fetch(request);
        return new Response(typeof lists[lane] === "string" ? lists[lane] : JSON.stringify(lists[lane]),
          { status: 200, headers: { "Content-Type": "application/json" } });
      },
    },
  };
};

// `again` asks the same deployment that many more times first, the same
// request each time, and `then` is a second address asked of it after (or a
// list of addresses, asked in turn):
// what comes back is the last answer, with `lists`, how many times the
// deployment was asked for a list of what it holds, and `waits`, how many
// times in all a request went on to ask for a file only when it had another.
// `read` is every file the deployment was asked for, those too that are read
// once the answer is on its way (`alone`: there are none).
window.hit = async ({ path, method = "GET", body, json, cookie, env: overrides, accepts, compressed, packed, listed, simulator, ask, linked, deployed, bare, retained, held, again = 0, then, alone }) => {
  const init = { method, redirect: "manual" };
  if (body) init.body = new URLSearchParams(body);
  if (json !== undefined) init.body = JSON.stringify(json);
  if (cookie || ask) init.headers = { ...(cookie ? { Cookie: cookie } : {}), ...(ask || {}) };
  const asking = (address) => {
    const request = new Request("https://civvis.ai" + address, init);
    if (accepts) Object.defineProperty(request, "cf", { value: { clientAcceptEncoding: accepts } });
    // As the edge hands on a request that names no encoding: with one of its
    // own in the header, and no word that the header is not the visitor's.
    if (accepts === "") {
      const get = request.headers.get.bind(request.headers);
      Object.defineProperty(request, "cf", { value: { colo: "MSP" } });
      Object.defineProperty(request.headers, "get", { value: (name) => /^accept-encoding$/i.test(name) ? "br, gzip" : get(name) });
    }
    return request;
  };
  const count = { lists: 0 };
  let asked = 0, waits = 0;
  const read = [], later = [], context = alone ? undefined : { waitUntil: (work) => { later.push(work); } };
  const told = sayingWhatItHolds(
    { ...env, ...(compressed ? compressedEnv : {}), ...(packed ? packedEnv(packed) : {}), ...(listed ? listingEnv(listed, simulator) : {}),
      ...(linked ? linkedEnv : {}), ...(deployed ? deployedEnv(deployed, bare, retained || []) : {}), ...(overrides || {}) },
    held, count,
  );
  // Each of the deployment's files takes as long as the others, a few ms.
  const deployment = { ...told, ASSETS: { fetch: async (request) => {
    read.push(new URL(request.url).pathname);
    if (!asked) waits += 1;
    asked += 1;
    await new Promise((resolve) => setTimeout(resolve, 5));
    asked -= 1;
    return told.ASSETS.fetch(request);
  } } };
  let response = await worker.fetch(asking(path), deployment, context);
  for (let more = 0; more < again; more += 1) {
    await response.body?.cancel();
    response = await worker.fetch(asking(path), deployment, context);
  }
  for (const next of [].concat(then || [])) {
    await response.body?.cancel();
    response = await worker.fetch(asking(next), deployment, context);
  }
  await Promise.all(later);
  return {
    lists: count.lists,
    waits,
    read,
    status: response.status,
    location: response.headers.get("Location"),
    setCookie: response.headers.get("Set-Cookie") || "",
    contentType: response.headers.get("Content-Type"),
    robots: response.headers.get("X-Robots-Tag"),
    cacheControl: response.headers.get("Cache-Control"),
    contentEncoding: response.headers.get("Content-Encoding"),
    vary: response.headers.get("Vary"),
    etag: response.headers.get("ETag"),
    lastModified: response.headers.get("Last-Modified"),
    link: response.headers.get("Link"),
    body: await response.text(),
  };
};
window.ready = true;
</script>
"""


# The version every stand-in deployment holds each of its files at, and the
# address of one asked for by it. A version is a sha256: sixty-four digits.
HELD = "c1" * 32
V = "?v=" + HELD
HARNESS = HARNESS.replace("__HELD__", HELD)


class Quiet(http.server.SimpleHTTPRequestHandler):
    extensions_map = {
        **http.server.SimpleHTTPRequestHandler.extensions_map,
        ".js": "text/javascript",
    }

    def log_message(self, fmt, *args):
        pass


def serve(directory: pathlib.Path, port: int) -> socketserver.TCPServer:
    httpd = socketserver.TCPServer(
        ("127.0.0.1", port), functools.partial(Quiet, directory=str(directory))
    )
    threading.Thread(target=httpd.serve_forever, daemon=True).start()
    return httpd


def format_b36(number: int) -> str:
    digits = "0123456789abcdefghijklmnopqrstuvwxyz"
    out = ""
    while number:
        number, rest = divmod(number, 36)
        out = digits[rest] + out
    return out or "0"


def check(problems: list[str], name: str, condition: bool, detail: str = "") -> None:
    if condition:
        print(f"    ok   {name}")
    else:
        print(f"    FAIL {name} {detail}", file=sys.stderr)
        problems.append(name)


def engine_route_drift(here: pathlib.Path) -> list[str]:
    """Routes the wasm engine answers that the shim would send to the network.

    `src/wasm.rs` and `ENGINE_ROUTES` in `shim.js` describe the same boundary
    from opposite sides, and nothing at build time ties them together. A route
    added engine-side only is not a broken button: the published page's request
    escapes to the real civvis.ai, 404s, and whatever polls it retries for
    ever — the machine-metrics poll shipped exactly that way. The shim is
    allowed routes the engine lacks (it answers `/saves` from browser
    storage), so only the engine-side surplus counts as drift.
    """
    wasm = (here.parent / "src" / "wasm.rs").read_text(encoding="utf-8")
    shim = (here / "shim.js").read_text(encoding="utf-8")
    engine = set(re.findall(r'\("(?:GET|POST)",\s*"(/[^"]+)"\)', wasm))
    listed = re.search(r"ENGINE_ROUTES = new Set\(\[(.*?)\]\)", shim, re.DOTALL)
    shimmed = set(re.findall(r'"(/[^"]+)"', listed.group(1))) if listed else set()
    return sorted(engine - shimmed)


# There is no password in `_worker.js` any more; this is one made up here, new
# each run, purely to prove that setting TEST_PASSWORD still closes the door.
# Written out, it is a password in a public repository to every secret scanner.
PASSWORD = secrets.token_hex(16)

# What a lane lists in its build.json, at revisions between which pages moved.
# The front page can be pinned to any of them while /test/ is at main's.
#: Until 2026-11-23: five pages, at the addresses they had first.
BEFORE_CHARTS = ["home", "tournaments", "research", "performance", "download"]
#: Later that day: three of them under Charts/, and AI Interpretability new.
IN_CHARTS = ["home", "tournaments", "charts/win-analytics", "charts/civvis-performance",
             "charts/ai-interpretability", "download"]
#: Until 2026-11-24, while Tournaments was Auto-Tourneys, at /auto-tourneys/.
AUTO_TOURNEYS = ["home", "auto-tourneys", "charts/win-analytics", "charts/civvis-performance",
                 "charts/ai-interpretability", "download"]
#: Since that day, but for 2026-11-25: AI Insights leads Charts/, and AI
#: Interpretability is Civ AI Interpretability.
INSIGHTS_FIRST = ["home", "tournaments", "charts/ai-insights", "charts/civ-ai-interpretability", "charts/civ-analytics",
                  "charts/win-analytics", "charts/elo-rankings", "charts/civvis-performance", "download"]
#: On 2026-11-25, while Tournaments was Experiments.
EXPERIMENTS = ["home", "experiments", "charts/ai-insights", "charts/civ-ai-interpretability",
               "charts/civ-analytics", "charts/win-analytics", "charts/elo-rankings",
               "charts/civvis-performance", "download"]
#: Since 2026-12-20: Tournaments under Charts/, which General leads.
TOURNAMENTS_IN_CHARTS = ["home", "charts/general", "charts/tournaments", "charts/civ-ai-interpretability",
                         "charts/civ-analytics", "charts/win-analytics", "charts/elo-rankings",
                         "charts/civvis-performance", "download"]
#: The two lanes as they stood on 2026-11-23.
LANES = {"": BEFORE_CHARTS, "/test": IN_CHARTS}

#: A version that is another build's, and three files that are asked for by one.
OTHER = "5e" * 32
SCRIPT, ENGINE, ART = "/test/assets/app.js", "/test/civvis.wasm", "/home/assets/civvis-sim.webp"


def kept_for_ever(got: dict) -> bool:
    return "max-age=31536000" in (got["cacheControl"] or "") and "immutable" in (got["cacheControl"] or "")


def asked_again(got: dict) -> bool:
    return (got["cacheControl"] or "") == "public, max-age=0, must-revalidate"


def for_no_cache(got: dict) -> bool:
    return (got["cacheControl"] or "") == "no-store"


class Hit:
    """Asks the worker in the page for an address: `hit(path="/")` is what a
    visitor is answered. The harness's own `hit` says what else can be asked."""

    def __init__(self, page: Devtools):
        self.page = page

    def __call__(self, **request) -> dict:
        return self.page.evaluate(f"hit({json.dumps(request)})")


#: Every topic, in the order it is written here.
TOPICS = []


def topic(checks):
    """One subject of the routing, run by `main` under a heading that is the
    first line of its docstring. `check(name, condition, detail)` says how each
    of its claims fared."""
    TOPICS.append(checks)
    return checks


@topic
def front_page(hit: Hit, check) -> None:
    """the apex is the stable simulator"""
    root = hit(path="/")
    check(
        "/ serves the stable lane",
        root["status"] == 200 and root["body"].strip() == "asset:/",
        f"got {root['status']} {root['body'][:60]!r}",
    )
    check("/ is indexable", root["robots"] is None, f"got {root['robots']!r}")

    # The root once forwarded to the channel by default; now it only
    # forwards if somebody sets the pointer. A stray ROOT_REDIRECT in the
    # Pages environment is therefore the failure mode to keep visible.
    elsewhere = hit(path="/", env={"ROOT_REDIRECT": "https://example.com/"})
    check("ROOT_REDIRECT turns the root into a forward",
          elsewhere["status"] == 302 and elsewhere["location"] == "https://example.com/",
          f"got {elsewhere['status']} {elsewhere['location']!r}")
    check("that forward is temporary, not permanent", elsewhere["status"] != 301)
    off = hit(path="/", env={"ROOT_REDIRECT": "off"})
    check("ROOT_REDIRECT=off still serves the site",
          off["status"] == 200 and off["body"].strip() == "asset:/")


@topic
def repository_forward(hit: Hit, check) -> None:
    """civvis.ai/github forwards to the repository, which no page names"""
    for asked, expected in (
        ("/github", "https://github.com/someone/civvis"),
        ("/github/issues/new/choose", "https://github.com/someone/civvis/issues/new/choose"),
        ("/github/blob/main/docs/ELO.md", "https://github.com/someone/civvis/blob/main/docs/ELO.md"),
        ("/github.git/info/refs?service=git-upload-pack",
         "https://github.com/someone/civvis.git/info/refs?service=git-upload-pack"),
    ):
        forward = hit(path=asked)
        check(f"{asked} forwards to the same path of the repository",
              forward["status"] == 302 and forward["location"] == expected,
              f"got {forward['status']} {forward['location']!r}")
    check("an address that only starts like it is not forwarded",
          hit(path="/githubber")["location"] is None)
    source = (HERE / "_worker.js").read_text(encoding="utf-8")
    check("the handler in the tree names no repository owner",
          'const REPOSITORY = "__CIVVIS_REPOSITORY__";' in source
          and not re.search(r"github\.com/(?!\$\{REPOSITORY\})[A-Za-z0-9-]+/CIVVIS", source))


@topic
def link_header(hit: Hit, check) -> None:
    """a page's preload list is not left for the edge to send ahead of the next build's page"""
    root = hit(path="/")
    # Pages writes a page's `Link` header from the preload links in its
    # head, and Cloudflare sends the list it kept ahead of the next
    # answer to the address: after a deploy, the build before's scripts
    # (`PAGE_LINK` in _worker.js). The header leaves here as one link
    # that is the same in every build, on every page that had one.
    for path in ("/", "/test/", "/home/", "/test/charts/elo-rankings/"):
        linked = hit(path=path, linked=True)
        check(f"{path} names no script in its Link header",
              linked["status"] == 200 and linked["link"] == "</>; rel=preconnect",
              f"got {linked['status']} {linked['link']!r}")
    check("a page the asset layer gave no Link header has none",
          hit(path="/")["link"] is None, f"got {hit(path='/')['link']!r}")
    told = hit(path="/assets/openings/123.json", linked=True)
    check("a file that is not a page keeps the Link header it was given",
          told["link"] is not None and "shim.js" in told["link"], f"got {told['link']!r}")
    unchanged = hit(path="/", linked=True, ask={"If-None-Match": root["etag"]})
    check("a page answered 304 names no script either",
          unchanged["status"] == 304 and unchanged["link"] == "</>; rel=preconnect",
          f"got {unchanged['status']} {unchanged['link']!r}")


@topic
def validators(hit: Hit, check) -> None:
    """a page asked about again is answered 304 while its lane's build stands"""
    root = hit(path="/")
    # The edge drops the asset layer's ETag from text/html, so the worker
    # gives each page its lane's build as a validator, and a browser that
    # names it is told its copy stands, with no page sent.
    tag, since = root["etag"], root["lastModified"]
    head_page = hit(path="/test/")
    check("a page carries its lane's build as a validator",
          tag == 'W/"stable-stable01-' + format_b36(1795715309) + '"' and since == "Thu, 26 Nov 2026 17:48:29 GMT",
          f"got {tag!r} {since!r}")
    check("each lane's pages have their own validator",
          head_page["etag"] not in (None, tag) and head_page["lastModified"] == "Thu, 26 Nov 2026 18:12:03 GMT",
          f"got {head_page['etag']!r} {head_page['lastModified']!r}")
    again = hit(path="/", ask={"If-None-Match": tag})
    check("the page asked about with its validator is a 304 with no body",
          again["status"] == 304 and again["body"] == "" and again["etag"] == tag
          and "must-revalidate" in (again["cacheControl"] or ""),
          f"got {again['status']} {again['body'][:40]!r} {again['etag']!r} {again['cacheControl']!r}")
    check("a strong copy of the same validator counts too",
          hit(path="/", ask={"If-None-Match": tag.removeprefix("W/")})["status"] == 304)
    check("the stable lane's validator does not hold for the test lane",
          hit(path="/test/", ask={"If-None-Match": tag})["status"] == 200)
    check("another build's validator gets the page",
          hit(path="/", ask={"If-None-Match": 'W/"stable-stable00-0"'})["body"].strip() == "asset:/")
    check("the build's own date is a 304",
          hit(path="/", ask={"If-Modified-Since": since})["status"] == 304)
    # A lane can be promoted back to an older build: a date later than the
    # build's is no proof the copy held is the one served.
    later = hit(path="/", ask={"If-Modified-Since": "Fri, 27 Nov 2026 00:00:00 GMT"})
    check("only the build's own date counts", later["status"] == 200, f"got {later['status']}")
    check("If-None-Match outranks If-Modified-Since",
          hit(path="/", ask={"If-None-Match": 'W/"x"', "If-Modified-Since": since})["status"] == 200)
    nothing = hit(path="/charts/nope/", listed={"": ["home"], "/test": ["home"]})
    check("the 404 page has no validator", nothing["status"] == 404 and nothing["etag"] is None,
          f"got {nothing['status']} {nothing['etag']!r}")


@topic
def brotli_copies(hit: Hit, check) -> None:
    """the game page is served at maximum compression"""
    engine = hit(path="/test/civvis.wasm" + V, accepts="gzip, br", compressed=True)
    check("the engine is served from its .br copy",
          engine["body"] == "asset:/test/civvis.wasm.br" and engine["contentEncoding"] == "br",
          f"got {engine['body']!r} {engine['contentEncoding']!r}")
    check("the compressed engine is still application/wasm",
          engine["contentType"] == "application/wasm", f"got {engine['contentType']!r}")
    check("the compressed engine stays immutable",
          "immutable" in (engine["cacheControl"] or ""), f"got {engine['cacheControl']!r}")
    check("the copy says it varies by encoding",
          engine["vary"] == "Accept-Encoding", f"got {engine['vary']!r}")
    lane = hit(path="/test/assets/app.js" + V, accepts="br", compressed=True)
    check("the test lane has its own copy",
          lane["body"] == "asset:/test/assets/app.js.br" and lane["contentEncoding"] == "br"
          and "javascript" in (lane["contentType"] or ""),
          f"got {lane['body']!r} {lane['contentEncoding']!r} {lane['contentType']!r}")
    plain = hit(path="/test/civvis.wasm" + V, accepts="gzip", compressed=True)
    check("a browser without brotli gets the plain file",
          plain["body"] == "asset:/test/civvis.wasm" and plain["contentEncoding"] is None,
          f"got {plain['body']!r} {plain['contentEncoding']!r}")
    missing = hit(path="/test/civvis.wasm" + V, accepts="br")
    check("a build with no copies falls back to the plain file",
          missing["body"] == "asset:/test/civvis.wasm" and missing["contentEncoding"] is None,
          f"got {missing['body']!r} {missing['contentEncoding']!r}")
    setup = hit(path="/test/assets/app_setup.js" + V, accepts="br", compressed=True)
    check("every viewer script has its copy",
          setup["body"] == "asset:/test/assets/app_setup.js.br"
          and "javascript" in (setup["contentType"] or ""),
          f"got {setup['body']!r} {setup['contentType']!r}")
    shim = hit(path="/shim.js" + V, accepts="br", compressed=True)
    check("and the shim",
          shim["body"] == "asset:/shim.js.br" and "javascript" in (shim["contentType"] or ""),
          f"got {shim['body']!r} {shim['contentType']!r}")
    art = hit(path="/test/assets/civ6-unit-flags.webp" + V, accepts="br", compressed=True)
    check("images, already compressed, look for no copy",
          art["body"] == "asset:/test/assets/civ6-unit-flags.webp", f"got {art['body']!r}")
    landing = hit(path="/home/", accepts="br", compressed=True)
    check("nor does a page outside the game, in a lane that does not say",
          landing["body"] == "asset:/home/", f"got {landing['body']!r}")
    root = hit(path="/civvis.wasm" + V, accepts="br", compressed=True)
    check("the front page serves its own copy",
          root["body"] == "asset:/civvis.wasm.br" and root["contentEncoding"] == "br"
          and root["contentType"] == "application/wasm",
          f"got {root['body']!r} {root['contentEncoding']!r} {root['contentType']!r}")
    renderer = hit(path="/assets/app.js" + V, accepts="br", compressed=True)
    check("and its renderer",
          renderer["body"] == "asset:/assets/app.js.br" and renderer["contentEncoding"] == "br",
          f"got {renderer['body']!r} {renderer['contentEncoding']!r}")
    # Its parts (beta/engine_halves.mjs), by names of their own.
    old = hit(path="/assets/engine-halves/0123456789abcdef.wasm" + V, accepts="gzip, br", compressed=True)
    check("a part of a lane from before 2027-01-01 is too",
          old["body"] == "asset:/assets/engine-halves/0123456789abcdef.wasm.br" and old["contentEncoding"] == "br"
          and old["contentType"] == "application/wasm", f"got {old['body']!r} {old['contentEncoding']!r} {old['contentType']!r}")
    for part in ("/assets/engine-halves/0123456789abcdef.bin", "/test/assets/engine-halves/0123456789abcdef.bin"):
        packed = hit(path=part + V, accepts="gzip, br", compressed=True)
        check(f"{part} is served from its brotli copy",
              packed["body"] == f"asset:{part}.br" and packed["contentEncoding"] == "br"
              and packed["contentType"] == "application/octet-stream" and "immutable" in (packed["cacheControl"] or ""),
              f"got {packed['body']!r} {packed['contentEncoding']!r} {packed['contentType']!r} {packed['cacheControl']!r}")
        itself = hit(path=part + V, accepts="gzip", compressed=True)
        check(f"a browser without brotli gets {part} itself",
              itself["body"] == "asset:" + part and itself["contentEncoding"] is None,
              f"got {itself['body']!r} {itself['contentEncoding']!r}")
    nested = hit(path="/home/civvis.wasm", accepts="br", compressed=True)
    check("a like-named file elsewhere looks for no copy",
          nested["body"] == "asset:/home/civvis.wasm" and nested["contentEncoding"] is None,
          f"got {nested['body']!r}")


@topic
def what_the_edge_may_keep(hit: Hit, check) -> None:
    """a file sent without its brotli copy is for the one who asked, not for the edge to send the next"""
    kept = "public, max-age=31536000, immutable"
    own = "private, max-age=31536000, immutable"
    for path in ("/assets/app.js", "/test/shim.js", "/test/assets/openings/123.json.gz", "/civvis.wasm",
                 "/assets/engine-halves/0123456789abcdef.bin", "/test/assets/engine-deltas/abc.bin.gz"):
        for accepts in ("gzip", "identity", "", None):
            got = hit(path=path + V, accepts=accepts, compressed=True)
            check(f"{path} to a request for {accepts or 'no encoding'}{' at the edge' if accepts == '' else ''} is its asker's to keep",
                  got["status"] == 200 and got["contentEncoding"] != "br" and got["cacheControl"] == own,
                  f"got {got['status']} {got['contentEncoding']!r} {got['cacheControl']!r}")
        got = hit(path=path + V, accepts="gzip, deflate, br, zstd", compressed=True)
        check(f"{path} in brotli is the edge's to keep",
              got["contentEncoding"] == "br" and got["cacheControl"] == kept,
              f"got {got['contentEncoding']!r} {got['cacheControl']!r}")
        # From a build made with no brotli there is no better answer to wait for.
        got = hit(path=path + V, accepts="br")
        check(f"and so is {path} from a build with no copies, to a browser",
              got["contentEncoding"] is None and got["cacheControl"] == kept,
              f"got {got['contentEncoding']!r} {got['cacheControl']!r}")
    for accepts in ("gzip", "br"):
        got = hit(path="/test/assets/civ6-unit-flags.webp" + V, accepts=accepts, compressed=True)
        check(f"a picture, which has no copy, is the edge's to keep ({accepts})", got["cacheControl"] == kept,
              f"got {got['cacheControl']!r}")


@topic
def what_is_read_at_once(hit: Hit, check) -> None:
    """a Worker that has just started asks for all an answer needs at once"""
    for path in ("/shim.js", "/test/assets/app.js", "/assets/engine-halves/0123456789abcdef.bin", "/assets/openings/123.json.gz"):
        got = hit(path=path + V, accepts="gzip, br", compressed=True)
        check(f"{path} and the list of what its lane holds", got["waits"] == 1 and got["lists"] == 1 and kept_for_ever(got),
              f"waited {got['waits']} times, {got['lists']} lists, {got['cacheControl']!r}")
    for path in ("/", "/test/"):
        got = hit(path=path, accepts="gzip, br", packed={"": True, "/test": True}, alone=True)
        check(f"the page {path} and its lane's build", got["waits"] == 1 and got["contentEncoding"] == "br",
              f"waited {got['waits']} times, {got['contentEncoding']!r}")


@topic
def what_a_first_visit_asks_for_next(hit: Hit, check) -> None:
    """the first front page a Worker sends has it read what that visit asks for next"""
    next_asked = ["shim.js", "assets/app.js", "assets/engine-halves/0123456789abcdef.bin", "assets/openings/123.json", "assets/app_setup.js"]
    both = {"": True, "/test": True}
    page = lambda **more: hit(**{"accepts": "gzip, br", "packed": both, **more})
    for lane in ("", "/test"):
        wanted = [f"{lane}/{name}.br" for name in next_asked]
        got = page(path=f"{lane}/")
        ahead = [name for name in got["read"] if name.endswith(".br") and not name.endswith("index.html.br")]
        check(f"{lane}/ and then, in the order they matter, its files", ahead == wanted and got["contentEncoding"] == "br", f"read {ahead}")
        got = page(path=f"{lane}/", again=3)
        check(f"and once only of {lane or 'the stable lane'}", [got["read"].count(name) for name in wanted] == [1] * len(wanted), f"read {got['read']}")
    got = page(path="/", then=["/test/"])
    check("each lane's its own", all(got["read"].count(f"{lane}/shim.js.br") == 1 for lane in both), f"read {got['read']}")
    for name, got in (("another page", page(path="/charts/general/")), ("a file", page(path="/shim.js" + V)),
                      ("a browser that reads no brotli", page(path="/", accepts="gzip")), ("a question about the page", page(path="/", method="HEAD")),
                      ("a deployment with no list", page(path="/", held=None))):
        check(f"nothing for {name}", "/assets/app.js.br" not in got["read"], f"read {got['read']}")
    got = page(path="/", held={"": "down"})
    check("a list that cannot be read stops no page", got["status"] == 200 and got["contentEncoding"] == "br", f"got {got['status']}")


@topic
def banked_openings(hit: Hit, check) -> None:
    """the opening bank and the engine's differences are sent in brotli where it is read"""
    # The bank a first visit's world comes from is gzip
    # the page decodes itself, with each file's text in brotli beside it:
    # a browser that reads brotli is sent that, as the JSON it is.
    for banked in ("/assets/openings/123.json.gz", "/test/assets/openings/123.json.gz",
                   "/test/assets/openings/0123456789ab-77.json.gz"):
        world = hit(path=banked + V, accepts="gzip, br", compressed=True)
        check(f"{banked} is served from its text's brotli copy",
              world["body"] == "asset:" + banked[:-len(".gz")] + ".br" and world["contentEncoding"] == "br"
              and world["contentType"] == "application/json" and world["vary"] == "Accept-Encoding"
              and "immutable" in (world["cacheControl"] or ""),
              f"got {world['body']!r} {world['contentEncoding']!r} {world['contentType']!r} "
              f"{world['vary']!r} {world['cacheControl']!r}")
        gzip_only = hit(path=banked + V, accepts="gzip", compressed=True)
        check(f"a browser without brotli gets {banked} itself",
              gzip_only["body"] == "asset:" + banked and gzip_only["contentEncoding"] is None,
              f"got {gzip_only['body']!r} {gzip_only['contentEncoding']!r}")
        uncopied = hit(path=banked + V, accepts="br")
        check(f"and so does any browser from a build with no copies ({banked})",
              uncopied["body"] == "asset:" + banked and uncopied["contentEncoding"] is None,
              f"got {uncopied['body']!r} {uncopied['contentEncoding']!r}")
    for delta in ("/assets/engine-deltas/abc.bin.gz", "/test/assets/engine-deltas/0123456789abcdef.bin.gz"):
        raw = delta.removesuffix(".gz")
        dcopy = hit(path=delta + V, accepts="gzip, br", compressed=True)
        check(f"{delta} is served from its brotli copy",
              dcopy["body"] == f"asset:{raw}.br" and dcopy["contentEncoding"] == "br"
              and dcopy["contentType"] == "application/octet-stream"
              and dcopy["vary"] == "Accept-Encoding",
              f"got {dcopy['body']!r} {dcopy['contentEncoding']!r} {dcopy['contentType']!r} {dcopy['vary']!r}")
        dgzip = hit(path=delta + V, accepts="gzip", compressed=True)
        check(f"a browser without brotli gets {delta} itself",
              dgzip["body"] == "asset:" + delta and dgzip["contentEncoding"] is None,
              f"got {dgzip['body']!r} {dgzip['contentEncoding']!r}")
        dnone = hit(path=delta + V, accepts="br")
        check(f"and so does any browser from a build with no delta brotli copy ({delta})",
              dnone["body"] == "asset:" + delta and dnone["contentEncoding"] is None,
              f"got {dnone['body']!r} {dnone['contentEncoding']!r}")
    for other in ("/assets/openings/deeper/123.json.gz", "/assets/engine-deltas/deeper/abc.bin.gz",
                  "/home/assets/openings/123.json.gz", "/assets/openings/123.json.gz.sig"):
        unbanked = hit(path=other + V, accepts="br", compressed=True)
        check(f"{other} is no file of the bank and looks for no copy",
              unbanked["body"] == "asset:" + other and unbanked["contentEncoding"] is None,
              f"got {unbanked['body']!r} {unbanked['contentEncoding']!r}")


@topic
def packed_pages(hit: Hit, check) -> None:
    """a page is sent packed ahead only from a lane that has the copies"""
    # A page is sent packed ahead only from a lane that says it has the
    # copies. This deployment says nothing and would answer for one.
    for door in ("/", "/test/", "/test/index.html"):
        page = hit(path=door + "?mode=play", accepts="br", compressed=True)
        check(f"{door} looks for no copy in a lane that does not say it has them",
              page["body"] == "asset:" + door and page["contentEncoding"] is None,
              f"got {page['body']!r} {page['contentEncoding']!r}")
        check(f"{door} is still revalidated on every visit",
              "must-revalidate" in (page["cacheControl"] or ""), f"got {page['cacheControl']!r}")
    both = {"": True, "/test": True}
    for door in ("/", "/test/", "/home/", "/test/home/", "/charts/general/", "/test/charts/general/"):
        plain = hit(path=door, packed=both)
        page = hit(path=door, accepts="gzip, br", packed=both)
        check(f"{door} is sent from its copy, which nothing on the way may pack again",
              page["status"] == 200 and page["body"] == f"asset:{door}index.html.br"
              and page["contentEncoding"] == "br" and page["vary"] == "Accept-Encoding"
              and page["contentType"] == "text/html; charset=utf-8"
              and page["cacheControl"] == "public, max-age=0, must-revalidate, no-transform",
              f"got {page['status']} {page['body']!r} {page['contentEncoding']!r} {page['vary']!r} "
              f"{page['contentType']!r} {page['cacheControl']!r}")
        check(f"{door} says of itself what the page does: its build, its link and its lane",
              bool(page["etag"]) and page["link"] == "</>; rel=preconnect"
              and all(page[said] == plain[said] for said in ("etag", "lastModified", "robots")),
              f"got {page['etag']!r} {page['lastModified']!r} {page['link']!r} {page['robots']!r}")
        again = hit(path=door, accepts="gzip, br", packed=both, ask={"If-None-Match": page["etag"]})
        check(f"{door} asked for again is a 304 and no download",
              again["status"] == 304 and again["body"] == "" and again["contentEncoding"] is None,
              f"got {again['status']} {again['body']!r} {again['contentEncoding']!r}")
        for reads in ("gzip", None):
            other = hit(path=door, accepts=reads, packed=both)
            check(f"{door} is the page itself to what reads {reads or 'no encoding'}",
                  other["body"] == "asset:" + door and other["contentEncoding"] is None
                  and "no-transform" not in other["cacheControl"],
                  f"got {other['body']!r} {other['contentEncoding']!r} {other['cacheControl']!r}")
        asked_about = hit(path=door, method="HEAD", accepts="br", packed=both)
        check(f"{door} asked about and not for (HEAD) is not sent the copy",
              asked_about["contentEncoding"] is None, f"got {asked_about['contentEncoding']!r}")
    none = hit(path="/test/charts/nope/", accepts="br", packed=both)
    check("an address the lane has no page at is the 404 page, and no copy of one",
          none["status"] == 404 and none["contentEncoding"] is None, f"got {none['status']} {none['body']!r}")
    # Pages goes on answering for a file a deployment has dropped, so a
    # lane built with no brotli would be sent an earlier build's page.
    for lane, other in (("", "/test"), ("/test", "")):
        page = hit(path=f"{lane}/home/", accepts="br", packed={lane: False, other: True})
        check(f"{lane}/home/ is the page itself from a build with no copies, whatever the other lane has",
              page["body"] == f"asset:{lane}/home/" and page["contentEncoding"] is None,
              f"got {page['body']!r} {page['contentEncoding']!r}")
    for sidecar in ("/charts/civ-analytics/tables.json", "/test/charts/civ-ai-interpretability/details.json"):
        got = hit(path=sidecar, accepts="gzip, br", packed=both)
        check(f"{sidecar} is served from its precompressed brotli copy",
              got["status"] == 200 and got["body"] == f"asset:{sidecar}.br"
              and got["contentEncoding"] == "br" and got["contentType"] == "application/json"
              and got["vary"] == "Accept-Encoding"
              and got["cacheControl"] == "public, max-age=0, must-revalidate, no-transform",
              f"got {got['status']} {got['body']!r} {got['contentEncoding']!r} {got['contentType']!r} {got['cacheControl']!r}")
        plain_sc = hit(path=sidecar, accepts="gzip", packed=both)
        check(f"{sidecar} falls back to plain JSON without brotli",
              plain_sc["body"] == f"asset:{sidecar}" and plain_sc["contentEncoding"] is None,
              f"got {plain_sc['body']!r} {plain_sc['contentEncoding']!r}")
        unpacked_sc = hit(path=sidecar, accepts="br", packed={"": False, "/test": False})
        check(f"{sidecar} skips brotli copy when page_copies is false",
              unpacked_sc["body"] == f"asset:{sidecar}" and unpacked_sc["contentEncoding"] is None,
              f"got {unpacked_sc['body']!r} {unpacked_sc['contentEncoding']!r}")


@topic
def engine_copies(hit: Hit, check) -> None:
    """the engine is served from whatever the deployment holds of it

    Cloudflare Pages takes no file over 25 MiB, and the engine is on its
    way there. It has a gzip copy beside the brotli one, so that every
    request for it can be answered from a copy, and a deployment need
    not hold the engine itself.
    """
    every = "gzip, deflate, br, zstd"
    for lane in ("", "/test"):
        engine = f"{lane}/civvis.wasm"
        br, gz = engine + ".br", engine + ".gz"
        asked = engine + V

        def served(got, body, encoding, status=200):
            return (got["status"] == status and got["body"] == body
                    and got["contentEncoding"] == encoding
                    and (status != 200 or got["contentType"] == "application/wasm"))

        def said(got):
            return f"got {got['status']} {got['body']!r} {got['contentEncoding']!r} {got['contentType']!r}"

        whole = [engine, br, gz]
        got = hit(path=asked, accepts=every, deployed=whole)
        check(f"{engine}: brotli to a browser that reads it", served(got, "asset:" + br, "br"), said(got))
        got = hit(path=asked, accepts="gzip, deflate", deployed=whole)
        check(f"{engine}: its gzip copy to one that reads gzip and not brotli",
              served(got, "asset:" + gz, "gzip") and got["vary"] == "Accept-Encoding"
              and "immutable" in (got["cacheControl"] or ""), said(got) + f" {got['vary']!r} {got['cacheControl']!r}")
        # The file itself is not what such a deployment is asked for,
        # though it has it: what Pages says of the file cannot be told
        # from what it retains of an earlier deployment (below).
        for accepts in (None, "identity", "deflate"):
            got = hit(path=asked, accepts=accepts, deployed=whole)
            check(f"{engine}: its gzip copy, and said to be, to a request for {accepts or 'no encoding'}",
                  served(got, "asset:" + gz, "gzip") and got["vary"] == "Accept-Encoding", said(got))
        got = hit(path=asked, method="HEAD", accepts=every, deployed=whole)
        check(f"{engine}: HEAD is answered from the gzip copy and has no body",
              got["status"] == 200 and got["body"] == "" and got["contentEncoding"] == "gzip"
              and got["contentType"] == "application/wasm" and got["etag"] == f'"of:{gz}"', said(got) + f" {got['etag']!r}")

        # The deployments of before this copy existed.
        got = hit(path=asked, accepts="gzip", deployed=[engine, br])
        check(f"{engine}: with no gzip copy, the file itself as before",
              served(got, "asset:" + engine, None), said(got))
        got = hit(path=asked, accepts=every, deployed=[engine])
        check(f"{engine}: with no copies, the file itself as before",
              served(got, "asset:" + engine, None), said(got))

        # And a deployment without the engine itself.
        copies = [br, gz]
        got = hit(path=asked, accepts=every, deployed=copies)
        check(f"{engine}, copies alone: brotli", served(got, "asset:" + br, "br"), said(got))
        got = hit(path=asked, accepts="gzip", deployed=copies)
        check(f"{engine}, copies alone: gzip", served(got, "asset:" + gz, "gzip"), said(got))
        for accepts in (None, "identity", "deflate"):
            got = hit(path=asked, accepts=accepts, deployed=copies)
            check(f"{engine}, copies alone: gzip, and said to be, to a request for {accepts or 'no encoding'}",
                  served(got, "asset:" + gz, "gzip") and got["vary"] == "Accept-Encoding", said(got))
        got = hit(path=asked, accepts="br", deployed=[gz])
        check(f"{engine}, its gzip copy alone: that, to a browser that asked for brotli",
              served(got, "asset:" + gz, "gzip"), said(got))
        got = hit(path=asked, method="HEAD", accepts=every, deployed=copies)
        check(f"{engine}, copies alone: HEAD is answered and has no body",
              got["status"] == 200 and got["body"] == "" and got["contentEncoding"] == "gzip"
              and got["contentType"] == "application/wasm", said(got))
        got = hit(path=asked, accepts="gzip", deployed=[br])
        check(f"{engine}, its brotli copy alone: nothing for a browser that cannot read it",
              got["status"] == 404 and got["contentEncoding"] is None, said(got))
        got = hit(path=asked, accepts=every, deployed=[])
        check(f"{engine}: a deployment with none of it answers 404",
              got["status"] == 404 and got["contentEncoding"] is None, said(got))
        # The address names these exact bytes, so the bytes may be kept
        # for ever. That they are not here may not be, for any time at
        # all: a later deployment can have them at the same address, and
        # the one that answers the next request may.
        check(f"{engine}: and no browser is told to keep that answer",
              got["cacheControl"] == "no-store", f"got {got['cacheControl']!r}")
        got = hit(path=asked, accepts="gzip", deployed=[br])
        check(f"{engine}: nor the 404 a browser without brotli gets from a brotli copy alone",
              got["status"] == 404 and "immutable" not in (got["cacheControl"] or ""),
              f"got {got['status']} {got['cacheControl']!r}")
        for accepts, kept in ((every, copies), ("gzip", copies), (None, copies), (every, whole), (None, whole)):
            got = hit(path=asked, accepts=accepts, deployed=kept)
            check(f"{engine}: the engine itself is kept for ever ({accepts or 'no encoding'}, {len(kept)} files)",
                  got["status"] == 200 and "immutable" in (got["cacheControl"] or ""),
                  f"got {got['status']} {got['cacheControl']!r}")
        # The asset layer answers a conditional request itself, and what
        # it says of a file it is asked for is passed on: a browser whose
        # copy is still good is told so, and told again to keep it. The
        # engine is asked for of a deployment with no gzip copy.
        held = {"If-None-Match": f'"of:{engine}"'}
        older = [engine, br]
        for accepts in (None, "identity"):
            got = hit(path=asked, accepts=accepts, deployed=older, ask=held)
            check(f"{engine}, no gzip copy: a copy that is still good is told so and kept ({accepts or 'no encoding'})",
                  got["status"] == 304 and got["body"] == "" and got["contentEncoding"] is None
                  and "immutable" in (got["cacheControl"] or ""), said(got) + f" {got['cacheControl']!r}")
        got = hit(path=engine, accepts=None, deployed=older, ask=held)
        check(f"{engine}, no gzip copy: and at the address with no version, asked about again",
              got["status"] == 304 and "must-revalidate" in (got["cacheControl"] or ""),
              f"got {got['status']} {got['cacheControl']!r}")
        # Where the gzip copy answers, the file's validator is nobody's.
        for kept in (whole, copies):
            got = hit(path=asked, accepts=None, deployed=kept, ask=held)
            check(f"{engine}, {len(kept)} files: a conditional request is sent the gzip copy",
                  served(got, "asset:" + gz, "gzip"), said(got))
        # Pages goes on serving a file at an address it has served it at
        # after a deployment drops it. An engine left out of the upload is
        # such a file, and the engine of an earlier deployment is never
        # what a request for this one's is sent.
        for accepts in (None, "identity", "deflate", "gzip", every):
            got = hit(path=engine, accepts=accepts, deployed=copies, retained=[engine])
            check(f"{engine}, copies alone: an earlier deployment's engine is not sent ({accepts or 'no encoding'})",
                  served(got, "asset:" + (br if accepts == every else gz), "br" if accepts == every else "gzip"), said(got))
        got = hit(path=engine, method="HEAD", accepts=None, deployed=copies, retained=[engine])
        check(f"{engine}, copies alone: nor is it what HEAD is told of",
              got["status"] == 200 and got["contentEncoding"] == "gzip" and got["etag"] == f'"of:{gz}"',
              said(got) + f" {got['etag']!r}")
        got = hit(path=engine, accepts=None, deployed=copies, retained=[engine],
                  ask={"If-None-Match": f'"retained:{engine}"'})
        check(f"{engine}, copies alone: nor is a browser that holds the earlier one told to keep it",
              served(got, "asset:" + gz, "gzip"), said(got))
        # Nor has one with no 404 page, which answers with its root page.
        got = hit(path=asked, accepts=None, deployed=copies, bare="root")
        check(f"{engine}, copies alone: the root page in the engine's place is not the engine",
              served(got, "asset:" + gz, "gzip"), said(got))
        got = hit(path=asked, accepts="gzip", deployed=[br], bare="root")
        check(f"{engine}: and with no copy to send, that deployment's answer stands",
              got["body"] == "asset:/" and got["contentEncoding"] is None, said(got))
        # An asset layer that fails has sent no copy: what it says of the
        # file goes out as it is, and is not an answer to keep.
        got = hit(path=asked, accepts=None, deployed=[br], bare="down")
        check(f"{engine}: a failing asset layer's answer is passed on",
              got["status"] == 503 and got["contentEncoding"] is None
              and "immutable" not in (got["cacheControl"] or ""), said(got) + f" {got['cacheControl']!r}")
        # A 404 is no file, with a page or without one.
        got = hit(path=asked, accepts=every, deployed=[], bare=True)
        check(f"{engine}: a bare 404 is not a copy of the engine",
              got["status"] == 404 and got["contentEncoding"] is None, said(got))
        got = hit(path=asked, accepts=None, deployed=[], bare=True)
        check(f"{engine}: to a request for no encoding either",
              got["status"] == 404 and got["contentEncoding"] is None, said(got))
        got = hit(path=asked, accepts="gzip", deployed=[br], bare=True)
        check(f"{engine}: nor is a bare 404 where the gzip copy would be",
              got["status"] == 404 and got["contentEncoding"] is None, said(got))
        got = hit(path=asked, accepts=every, deployed=[gz], bare=True)
        check(f"{engine}: nor where the brotli copy would be: the gzip copy answers",
              served(got, "asset:" + gz, "gzip"), said(got))


@topic
def gzip_copies(hit: Hit, check) -> None:
    """only the engine is looked for as gzip"""
    # The engine alone: no other file is looked for as gzip.
    script = "/test/assets/app.js"
    got = hit(path=script + V, accepts="gzip", deployed=[script, script + ".gz"])
    check("a script has no gzip copy to be served from",
          got["body"] == "asset:" + script and got["contentEncoding"] is None,
          f"got {got['body']!r} {got['contentEncoding']!r}")
    got = hit(path=script + V, accepts=None, deployed=[script + ".gz"])
    check("nor is one sent in a missing script's place", got["status"] == 404 and got["contentEncoding"] is None,
          f"got {got['status']} {got['contentEncoding']!r}")
    check("and a versioned script that is not there is kept by no cache",
          got["cacheControl"] == "no-store", f"got {got['cacheControl']!r}")
    art = "/home/assets/civvis-sim.webp"
    got = hit(path=art + V, deployed=[art], ask={"If-None-Match": f'"of:{art}"'})
    check("an image whose copy is still good is told so and kept",
          got["status"] == 304 and "immutable" in (got["cacheControl"] or ""),
          f"got {got['status']} {got['cacheControl']!r}")
    got = hit(path=script + V, accepts="gzip", deployed=[script, script + ".br"],
              ask={"If-None-Match": f'"of:{script}"'})
    check("and so is a script's, in a browser that does not read brotli",
          got["status"] == 304 and "immutable" in (got["cacheControl"] or "") and got["contentEncoding"] is None,
          f"got {got['status']} {got['cacheControl']!r} {got['contentEncoding']!r}")
    got = hit(path="/home/civvis.wasm", accepts=None, deployed=["/home/civvis.wasm.gz"])
    check("nor a like-named file's elsewhere", got["status"] == 404 and got["contentEncoding"] is None,
          f"got {got['status']} {got['contentEncoding']!r}")


@topic
def public_pages(hit: Hit, check) -> None:
    """the pages that are meant to be public are public"""
    # /home is a real directory now; the worker just passes it through and
    # Pages resolves home/index.html on its own.
    home = hit(path="/home")
    check(
        "/home passes through to the landing page",
        home["status"] == 200 and home["body"].strip() == "asset:/home",
        f"got {home['status']} {home['body'][:60]!r}",
    )
    # So are the pages of Charts/, in their folder, and Tournaments. An
    # address follows the name in the site list (operator 2026-11-23:
    # "clean up the URL please. standardized. please remove research from
    # the url"), so a page of Charts/ is two names deep.
    for address, name in (
        ("/charts/win-analytics/", "Win Analytics"),
        ("/charts/elo-rankings/", "ELO Rankings"),
        ("/charts/civ-analytics/", "Civ Analytics"),
        ("/charts/civvis-performance/", "CIVVIS Performance"),
        ("/charts/civ-ai-interpretability/", "Civ AI Interpretability"),
        ("/charts/ai-insights/", "AI Insights"),
        ("/charts/unreviewed-gen-ai-charts/", "Unreviewed Gen AI Charts"),
        ("/charts/project-chronology/", "Project Chronology"),
        ("/charts/general/", "General"),
        ("/tournaments/", "Tournaments"),
    ):
        passed = hit(path=address)
        check(
            f"{address} passes through to the {name} page",
            passed["status"] == 200 and passed["body"].strip() == f"asset:{address}",
            f"got {passed['status']} {passed['body'][:60]!r}",
        )

    download = hit(path="/download/")
    check(
        "/download/ is not gated",
        download["status"] == 200 and "asset:/download/" in download["body"],
        f"got {download['status']}",
    )


@topic
def pages_of_a_lane(hit: Hit, check) -> None:
    """a page a lane does not carry is a 404, whatever the asset layer kept of it

    A lane is one commit's site, and its build.json lists the pages it
    has. The router holds an address to that list, because the files in
    the deployment are not the last word: Pages goes on serving a file
    it served before for up to a week after a deployment removes it.
    The AI Interpretability page answered on the front page that way on
    2026-11-23, from a deployment that no longer had it. The stand-in
    asset layer here answers every address, as that cache did.
    """
    for address in ("/interpretability/", "/interpretability", "/interpretability/index.html"):
        kept = hit(path=address, listed=LANES)
        check(f"{address} is a 404 on a front page whose commit has no such page",
              kept["status"] == 404 and "asset:/interpretability" not in kept["body"],
              f"got {kept['status']} {kept['body'][:60]!r}")
    check("it answers with the 404 page, from an address that never had a file",
          kept["body"].strip() == "asset:/__no-such-page__", f"got {kept['body'][:60]!r}")
    check("and is revalidated like any page",
          "max-age=0" in (kept["cacheControl"] or ""), f"got {kept['cacheControl']!r}")
    carried = hit(path="/test/charts/ai-interpretability/", listed=LANES)
    check("the test lane, which has the page, serves it",
          carried["status"] == 200 and carried["body"].strip() == "asset:/test/charts/ai-interpretability/"
          and carried["robots"] == "noindex",
          f"got {carried['status']} {carried['body'][:60]!r}")
    for address in ("/home", "/research/", "/download/index.html", "/test/home/",
                    "/test/charts/win-analytics", "/test/charts/win-analytics/index.html",
                    "/test/tournaments/"):
        page = hit(path=address, listed=LANES)
        check(f"{address} is a page its lane carries",
              page["status"] == 200 and page["body"].strip() == f"asset:{address}",
              f"got {page['status']} {page['body'][:60]!r}")
    # The lanes' own roots and files are no page's address.
    for address in ("/", "/test", "/test/", "/test/index.html", "/build.json", "/test/build.json",
                    "/shim.js", "/test/assets/app.js", "/civvis.wasm"):
        passed = hit(path=address, listed=LANES)
        check(f"{address} is not held to the list of pages",
              passed["status"] == 200, f"got {passed['status']} {passed['body'][:60]!r}")
    # The other way round: a page only the front page still has.
    only_stable = hit(path="/test/home/", listed={"": ["home"], "/test": []})
    check("a page the test lane does not carry is a 404 there",
          only_stable["status"] == 404 and only_stable["robots"] == "noindex",
          f"got {only_stable['status']} {only_stable['robots']!r}")
    check("while the front page keeps its own",
          hit(path="/home/", listed={"": ["home"], "/test": []})["status"] == 200)
    # Wizard Chess was a page at /wizard-chess from 2026-11-23 and was set
    # aside on 2026-11-24 (operator: "lets set aside wizard chess right
    # now. please remove from civvis.ai"). No lane lists it any more, so
    # its address is a 404 in both, whatever Pages kept of the page.
    for address in ("/wizard-chess/", "/wizard-chess", "/wizard-chess/index.html", "/test/wizard-chess/"):
        gone = hit(path=address, listed=LANES)
        check(f"{address} is a 404: Wizard Chess is set aside and no lane lists it",
              gone["status"] == 404 and gone["body"].strip() == "asset:/__no-such-page__",
              f"got {gone['status']} {gone['body'][:60]!r}")


@topic
def viewer_addresses(hit: Hit, check) -> None:
    """the simulator's own pages are the viewer at addresses of their own

    Operator, 2026-11-26: "maybe change the url for this to be of the
    form: civvis.ai/edge-of-tomorrow. the others can be
    civvis.ai/debugger and civvis.ai/doctor-strange". Each is its
    lane's viewer, served at its own address, in a lane whose build
    says it has them.
    """
    both = {"": True, "/test": True}
    for address, viewer in (("/edge-of-tomorrow", "/"), ("/debugger", "/"), ("/doctor-strange", "/"),
                            ("/test/edge-of-tomorrow", "/test/"), ("/test/debugger", "/test/"),
                            ("/test/doctor-strange", "/test/"), ("/test/edge-of-tomorrow?seed=4", "/test/"),
                            # Doctor Strange's Debugger, the two-world screen (operator 2026-12-03).
                            ("/doctor-strange-debugger", "/"), ("/test/doctor-strange-debugger", "/test/")):
        page = hit(path=address, listed=LANES, simulator=both)
        check(f"{address} is the viewer at {viewer}",
              page["status"] == 200 and page["body"].strip() == f"asset:{viewer}"
              and "max-age=0" in (page["cacheControl"] or ""),
              f"got {page['status']} {page['body'][:60]!r} {page['cacheControl']!r}")
    check("and the test lane's are not for search engines",
          hit(path="/test/debugger", listed=LANES, simulator=both)["robots"] == "noindex")
    # No slash ends the address: the viewer's paths are lane-relative, and
    # are the lane's only from the address without one.
    for asked, to in (("/edge-of-tomorrow/", "/edge-of-tomorrow"),
                      ("/test/doctor-strange/index.html", "/test/doctor-strange"),
                      ("/test/debugger/?seed=4", "/test/debugger?seed=4"),
                      ("/test/doctor-strange-debugger/", "/test/doctor-strange-debugger")):
        moved = hit(path=asked, listed=LANES, simulator=both)
        check(f"{asked} forwards to {to}", moved["status"] == 301 and moved["location"] == to,
              f"got {moved['status']} {moved['location']!r}")
    # The old addresses are in links this site does not control: each
    # forwards to the new one, with whatever else was asked.
    for asked, to in (("/?mode=tomorrow", "/edge-of-tomorrow"), ("/test/?mode=strange", "/test/doctor-strange"),
                      ("/test/?mode=play&seed=4", "/test/debugger?seed=4"),
                      ("/test/index.html?seed=4&mode=tomorrow", "/test/edge-of-tomorrow?seed=4")):
        moved = hit(path=asked, listed=LANES, simulator=both)
        check(f"{asked} forwards to {to}", moved["status"] == 301 and moved["location"] == to,
              f"got {moved['status']} {moved['location']!r}")
    for asked, viewer in (("/test/?mode=watch", "/test/"), ("/?players=6", "/")):
        page = hit(path=asked, listed=LANES, simulator=both)
        check(f"{asked} is the viewer, as it was",
              page["status"] == 200 and page["body"].strip() == f"asset:{viewer}",
              f"got {page['status']} {page['body'][:60]!r}")
    # A lane built before its viewer read them: the new address forwards
    # to the old, for now, and the old is served as it was.
    older = {"": False, "/test": True}
    moved = hit(path="/edge-of-tomorrow?seed=4", listed=LANES, simulator=older)
    check("on a lane from before, /edge-of-tomorrow forwards to its old address for now",
          moved["status"] == 302 and moved["location"] == "/?seed=4&mode=tomorrow",
          f"got {moved['status']} {moved['location']!r}")
    page = hit(path="/?mode=tomorrow", listed=LANES, simulator=older)
    check("and its old address is served there",
          page["status"] == 200 and page["body"].strip() == "asset:/", f"got {page['status']} {page['body'][:60]!r}")


@topic
def left_addresses(hit: Hit, check) -> None:
    """an address a page has left forwards to where the lane has the page

    An address a page has left forwards to the page, in a lane that has
    the page at its new address. The old ones are in links this site
    does not control, and nothing a visitor was sent should go dead.
    """
    for old, new in (
        ("/test/research/", "/test/charts/win-analytics/"),
        ("/test/research", "/test/charts/win-analytics/"),
        ("/test/research/index.html", "/test/charts/win-analytics/"),
        ("/test/performance/", "/test/charts/civvis-performance/"),
        ("/test/interpretability/", "/test/charts/ai-interpretability/"),
        ("/test/auto-tourneys/", "/test/tournaments/"),
        # With whatever was asked of the page.
        ("/test/auto-tourneys/?series=7", "/test/tournaments/?series=7"),
        # A folder of the site list opens its first page, as Charts/
        # does in the list: the folder has no page of its own.
        ("/test/charts/", "/test/charts/win-analytics/"),
        ("/test/charts", "/test/charts/win-analytics/"),
    ):
        moved = hit(path=old, listed=LANES)
        check(f"{old} forwards to {new}",
              moved["status"] == 301 and moved["location"] == new and moved["body"] == "",
              f"got {moved['status']} {moved['location']!r} {moved['body'][:60]!r}")
    check("a forward out of the test lane stays in it and is not indexed",
          moved["robots"] == "noindex", f"got {moved['robots']!r}")
    # Which address a lane serves a page at follows the revision promoted
    # to it, and a promotion can go back: a browser must not remember the
    # forward as it would an ordinary permanent one.
    check("and is asked about again each time",
          "max-age=0" in (moved["cacheControl"] or ""), f"got {moved['cacheControl']!r}")
    # A shared Workshop or README link must work before and after promotion.
    original, current = "battle-civvis-ai-in-civ-6", "steam-mod-civvis-ai-fix"
    for lane in ("", "/test"):
        path = f"{lane}/{original}/"
        before = hit(path=path, listed={lane: [original]})
        check(f"{path} still serves the original setup page on an older build",
              before["status"] == 200 and not before["location"], f"got {before['status']}")
        after = hit(path=path + "?from=steam", listed={lane: [current]})
        check(f"{path} forwards to the Steam mod setup in the same lane",
              after["status"] == 301 and after["location"] == f"{lane}/{current}/?from=steam",
              f"got {after['status']} {after['location']!r}")
    # The front page here is pinned before the move, so there the old
    # address IS the page, and the new ones are pages it does not have.
    for address in ("/research/", "/tournaments/", "/performance/"):
        still = hit(path=address, listed=LANES)
        check(f"{address} is still the page on a front page from before the move",
              still["status"] == 200 and still["body"].strip() == f"asset:{address}",
              f"got {still['status']} {still['location']!r} {still['body'][:60]!r}")
    for address in ("/charts/", "/charts/win-analytics/"):
        ahead = hit(path=address, listed=LANES)
        check(f"{address} is a 404 on a front page from before the move",
              ahead["status"] == 404 and not ahead["location"],
              f"got {ahead['status']} {ahead['location']!r}")
    # /auto-tourneys/ is an address the page has left, and the page is
    # at /tournaments/ on that front page too.
    back = hit(path="/auto-tourneys/", listed=LANES)
    check("/auto-tourneys/ forwards to /tournaments/ on a front page from before the move",
          back["status"] == 301 and back["location"] == "/tournaments/",
          f"got {back['status']} {back['location']!r}")
    # Once that revision is promoted the front page forwards too, and
    # there the forward is one a search engine should follow.
    promoted = hit(path="/research/", listed={"": IN_CHARTS, "/test": IN_CHARTS})
    check("/research/ forwards to /charts/win-analytics/ once the move is promoted",
          promoted["status"] == 301 and promoted["location"] == "/charts/win-analytics/"
          and promoted["robots"] is None,
          f"got {promoted['status']} {promoted['location']!r} {promoted['robots']!r}")
    # A page back at an address it once left (Tournaments, at
    # /auto-tourneys/ from 2026-11-23 to 2026-11-24): a lane pinned to a
    # revision from in between keeps the page there, and the address the
    # page is back at forwards to it, as it did then.
    pinned = {"": AUTO_TOURNEYS, "/test": IN_CHARTS}
    kept = hit(path="/auto-tourneys/", listed=pinned)
    check("/auto-tourneys/ is the page on a front page pinned while it was there",
          kept["status"] == 200 and kept["body"].strip() == "asset:/auto-tourneys/",
          f"got {kept['status']} {kept['location']!r} {kept['body'][:60]!r}")
    for old, new in (("/tournaments/", "/auto-tourneys/"), ("/tournaments/?series=7", "/auto-tourneys/?series=7")):
        moved = hit(path=old, listed=pinned)
        check(f"{old} forwards to {new} on that front page",
              moved["status"] == 301 and moved["location"] == new,
              f"got {moved['status']} {moved['location']!r}")
    moved = hit(path="/test/auto-tourneys/", listed=pinned)
    check("while the test lane forwards /test/auto-tourneys/ to /test/tournaments/",
          moved["status"] == 301 and moved["location"] == "/test/tournaments/",
          f"got {moved['status']} {moved['location']!r}")


@topic
def interpretability_moves(hit: Hit, check) -> None:
    """Civ AI Interpretability is found from both addresses it has left

    Since 2026-11-24 AI Insights leads Charts/ (operator: "move ai
    interpretablity to the top of the charts/ then civ analytics, win
    analytics. elo rankings.. civvis performanc", and later that day
    "we want a new ai insights", listed over them), and a lane built
    from main lists the pages in that order, so the folder opens it.
    The page that led the folder until then was named Civ AI
    Interpretability the same day (operator: "please change AI
    interpretability to "Civ AI Interpretability""), and its address
    followed the name.
    """
    named = {"": IN_CHARTS, "/test": INSIGHTS_FIRST}
    for old in ("/test/charts/", "/test/charts"):
        opened = hit(path=old, listed=named)
        check(f"{old} opens AI Insights, the first page of Charts/ now",
              opened["status"] == 301 and opened["location"] == "/test/charts/ai-insights/",
              f"got {opened['status']} {opened['location']!r}")
    # A lane from before AI Insights was written, the same list without
    # it, still opens the page that led the folder then.
    for old in ("/test/charts/", "/test/charts"):
        opened = hit(path=old, listed={"": IN_CHARTS, "/test": INSIGHTS_FIRST[:2] + INSIGHTS_FIRST[3:]})
        check(f"{old} opens Civ AI Interpretability in a lane that has no AI Insights",
              opened["status"] == 301 and opened["location"] == "/test/charts/civ-ai-interpretability/",
              f"got {opened['status']} {opened['location']!r}")
    # So the page has moved twice, and an address it has left is followed
    # move by move to wherever the lane has it. In the lane with the new
    # name both of its old addresses forward to the new one.
    for old, new in (
        ("/test/charts/ai-interpretability/", "/test/charts/civ-ai-interpretability/"),
        ("/test/charts/ai-interpretability", "/test/charts/civ-ai-interpretability/"),
        ("/test/charts/ai-interpretability/?gene=x", "/test/charts/civ-ai-interpretability/?gene=x"),
        ("/test/interpretability/", "/test/charts/civ-ai-interpretability/"),
    ):
        moved_twice = hit(path=old, listed=named)
        check(f"{old} forwards to {new} in a lane with the page's new name",
              moved_twice["status"] == 301 and moved_twice["location"] == new and moved_twice["body"] == "",
              f"got {moved_twice['status']} {moved_twice['location']!r} {moved_twice['body'][:60]!r}")
    served = hit(path="/test/charts/civ-ai-interpretability/", listed=named)
    check("and the page answers at its new address there",
          served["status"] == 200 and served["body"].strip() == "asset:/test/charts/civ-ai-interpretability/",
          f"got {served['status']} {served['body'][:60]!r}")
    # The front page there is pinned to a revision from before the name:
    # the page is still at the address it had, /interpretability/ still
    # forwards to that one, and the new address is a page it does not have.
    still = hit(path="/charts/ai-interpretability/", listed=named)
    check("/charts/ai-interpretability/ is still the page on a front page from before the name",
          still["status"] == 200 and still["body"].strip() == "asset:/charts/ai-interpretability/",
          f"got {still['status']} {still['location']!r} {still['body'][:60]!r}")
    first_move = hit(path="/interpretability/", listed=named)
    check("/interpretability/ forwards to /charts/ai-interpretability/ there, as it did",
          first_move["status"] == 301 and first_move["location"] == "/charts/ai-interpretability/",
          f"got {first_move['status']} {first_move['location']!r}")
    ahead = hit(path="/charts/civ-ai-interpretability/", listed=named)
    check("/charts/civ-ai-interpretability/ is a 404 on a front page from before the name",
          ahead["status"] == 404 and not ahead["location"],
          f"got {ahead['status']} {ahead['location']!r}")
    # And in a lane that has the page at none of them, each is a 404.
    for address in ("/interpretability/", "/charts/ai-interpretability/", "/charts/civ-ai-interpretability/"):
        none = hit(path=address, listed={"": ["home"], "/test": INSIGHTS_FIRST})
        check(f"{address} is a 404 in a lane that has no such page",
              none["status"] == 404 and not none["location"],
              f"got {none['status']} {none['location']!r}")


@topic
def experiments_and_back(hit: Hit, check) -> None:
    """Tournaments is found from each name it has had

    On 2026-11-25 the page was named Experiments (operator: "rename
    tournaments to experiments") and its address followed, and on
    2026-11-26 it took both back (operator: "change experiments back
    to tournaments"). So it has had five: /tournaments/,
    /auto-tourneys/, /tournaments/ again, /experiments/ and
    /tournaments/ once more. A lane built from main has it at the last,
    and the others forward there; the front page, pinned to a revision
    from while it was Experiments until a promotion, still has it at
    /experiments/ and serves it there, and every other address it had
    forwards to that.
    """
    renamed = {"": EXPERIMENTS, "/test": INSIGHTS_FIRST}
    page = hit(path="/test/tournaments/", listed=renamed)
    check("/test/tournaments/ is the page in a lane that has the name back",
          page["status"] == 200 and page["body"].strip() == "asset:/test/tournaments/",
          f"got {page['status']} {page['location']!r} {page['body'][:60]!r}")
    for old, new in (
        ("/test/experiments/", "/test/tournaments/"),
        ("/test/experiments", "/test/tournaments/"),
        ("/test/experiments/?series=7", "/test/tournaments/?series=7"),
        ("/test/auto-tourneys/", "/test/tournaments/"),
    ):
        moved = hit(path=old, listed=renamed)
        check(f"{old} forwards to {new}",
              moved["status"] == 301 and moved["location"] == new and moved["body"] == "",
              f"got {moved['status']} {moved['location']!r} {moved['body'][:60]!r}")
    still = hit(path="/experiments/", listed=renamed)
    check("/experiments/ is still the page on a front page from while it was Experiments",
          still["status"] == 200 and still["body"].strip() == "asset:/experiments/",
          f"got {still['status']} {still['location']!r} {still['body'][:60]!r}")
    for old, new in (
        ("/tournaments/", "/experiments/"),
        ("/tournaments/?series=7", "/experiments/?series=7"),
        # Its moves end at /tournaments/, which that lane has not got,
        # and the page was at /experiments/ in between.
        ("/auto-tourneys/", "/experiments/"),
    ):
        moved = hit(path=old, listed=renamed)
        check(f"{old} forwards to {new} on that front page",
              moved["status"] == 301 and moved["location"] == new and moved["robots"] is None,
              f"got {moved['status']} {moved['location']!r} {moved['robots']!r}")
    promoted = hit(path="/experiments/", listed={"": INSIGHTS_FIRST, "/test": INSIGHTS_FIRST})
    check("/experiments/ forwards to /tournaments/ once the name is promoted",
          promoted["status"] == 301 and promoted["location"] == "/tournaments/" and promoted["robots"] is None,
          f"got {promoted['status']} {promoted['location']!r} {promoted['robots']!r}")
    # And a lane pinned to the days it was Auto-Tourneys still has the
    # page at /auto-tourneys/, where /tournaments/ forwards to it as it
    # did then, and so does /experiments/, an address it had later.
    for old in ("/tournaments/", "/experiments/"):
        moved = hit(path=old, listed={"": AUTO_TOURNEYS, "/test": INSIGHTS_FIRST})
        check(f"{old} forwards to /auto-tourneys/ on a front page pinned while the page was there",
              moved["status"] == 301 and moved["location"] == "/auto-tourneys/",
              f"got {moved['status']} {moved['location']!r}")


@topic
def tournaments_in_charts(hit: Hit, check) -> None:
    """Tournaments is found from where it was before it went under Charts/

    On 2026-12-20 Tournaments became a page of Charts/ (operator: "lets
    move tournaments under charts/") and its address went into the
    folder with it, to /charts/tournaments/. A lane built from main
    has it there, the first page of Charts/ it lists being General, and
    every address the page had forwards to it. The front page, until a
    promotion, still has it at /tournaments/ and serves it there, and
    the address it has not got yet is a page it does not have.
    """
    folded = {"": INSIGHTS_FIRST, "/test": TOURNAMENTS_IN_CHARTS}
    page = hit(path="/test/charts/tournaments/", listed=folded)
    check("/test/charts/tournaments/ is the page in a lane that has it under Charts/",
          page["status"] == 200 and page["body"].strip() == "asset:/test/charts/tournaments/",
          f"got {page['status']} {page['location']!r} {page['body'][:60]!r}")
    for old, new in (
        ("/test/tournaments/", "/test/charts/tournaments/"),
        ("/test/tournaments", "/test/charts/tournaments/"),
        ("/test/tournaments/?series=7", "/test/charts/tournaments/?series=7"),
        # Move by move: to /tournaments/, which that lane has not got,
        # and on to where it has the page.
        ("/test/experiments/", "/test/charts/tournaments/"),
        ("/test/auto-tourneys/", "/test/charts/tournaments/"),
        # The folder opens the first page the lane lists in it.
        ("/test/charts/", "/test/charts/general/"),
    ):
        moved = hit(path=old, listed=folded)
        check(f"{old} forwards to {new} in a lane that has Tournaments under Charts/",
              moved["status"] == 301 and moved["location"] == new,
              f"got {moved['status']} {moved['location']!r}")
    still = hit(path="/tournaments/", listed=folded)
    check("/tournaments/ is still the page on a front page from before it went under Charts/",
          still["status"] == 200 and still["body"].strip() == "asset:/tournaments/",
          f"got {still['status']} {still['location']!r} {still['body'][:60]!r}")
    early = hit(path="/charts/tournaments/", listed=folded)
    check("/charts/tournaments/ is a 404 on a front page from before the page went there",
          early["status"] == 404 and not early["location"],
          f"got {early['status']} {early['location']!r}")
    promoted = hit(path="/tournaments/", listed={"": TOURNAMENTS_IN_CHARTS, "/test": TOURNAMENTS_IN_CHARTS})
    check("/tournaments/ forwards to /charts/tournaments/ once the move is promoted",
          promoted["status"] == 301 and promoted["location"] == "/charts/tournaments/" and promoted["robots"] is None,
          f"got {promoted['status']} {promoted['location']!r} {promoted['robots']!r}")
    # And a lane pinned to the days it was Experiments or Auto-Tourneys
    # still forwards /tournaments/ to where it has the page, as above,
    # although the page has moved on from that address since.
    # A name that is no address any page has had is still a 404.
    nowhere = hit(path="/test/experiment/", listed={"": EXPERIMENTS, "/test": INSIGHTS_FIRST})
    check("/test/experiment/ is a 404",
          nowhere["status"] == 404 and not nowhere["location"],
          f"got {nowhere['status']} {nowhere['location']!r}")


@topic
def not_forwarded(hit: Hit, check) -> None:
    """what is no address a page has left is not forwarded"""
    # Only reading is forwarded: a form posted to an old address is
    # answered as it always was.
    posted_old = hit(path="/test/research/", method="POST", body={"x": "1"}, listed=LANES)
    check("a POST to an address a page has left is not forwarded",
          posted_old["status"] == 200 and not posted_old["location"],
          f"got {posted_old['status']} {posted_old['location']!r}")
    # A name in the folder that is no page is a 404, not a forward.
    stray = hit(path="/test/charts/no-such-chart/", listed=LANES)
    check("a page the folder does not hold is a 404",
          stray["status"] == 404 and not stray["location"],
          f"got {stray['status']} {stray['location']!r}")
    # A lane that does not say what it carries is passed through: a
    # bundle from before lanes listed their pages still serves them.
    unlisted = hit(path="/interpretability/")
    check("a lane with no list is passed through",
          unlisted["status"] == 200 and unlisted["body"].strip() == "asset:/interpretability/",
          f"got {unlisted['status']} {unlisted['body'][:60]!r}")
    # Only reading is held to it; the test lane's password form posts to
    # whatever address it was shown at.
    posted = hit(path="/interpretability/", method="POST", body={"x": "1"}, listed=LANES)
    check("a POST is not answered from the list",
          posted["status"] == 200, f"got {posted['status']}")

    # The old /rust and /wasm build channels are gone; they take no
    # special routing and fall through to the asset layer like any other
    # retired URL, where the deployed 404.html answers for them.
    for retired in ("/rust", "/wasm"):
        gone = hit(path=retired)
        check(f"{retired} is no longer a redirect",
              gone["status"] != 302 and not gone["location"],
              f"got {gone['status']} {gone['location']!r}")


@topic
def test_lane(hit: Hit, check) -> None:
    """so is the test lane, which is the point of publishing it"""
    lane = hit(path="/test/")
    check("/test/ serves the viewer to anyone", lane["body"].strip() == "asset:/test/",
          f"got {lane['status']} {lane['body'][:60]!r}")
    check("/test/ asks for no password", "Test build" not in lane["body"])
    # Open to anyone following a link is not the same as wanting an
    # unfinished build to be the first search result for the project.
    check("the test lane is not indexed", lane["robots"] == "noindex", f"got {lane['robots']!r}")

    # Every page exists in both lanes now, and the /test prefix is the
    # whole of the difference: the worker passes /test/home and
    # /test/download through like any lane file, with the lane's noindex.
    test_home = hit(path="/test/home")
    check("/test/home passes through to the test landing page",
          test_home["status"] == 200 and test_home["body"].strip() == "asset:/test/home",
          f"got {test_home['status']} {test_home['body'][:60]!r}")
    check("the test landing page is not indexed",
          test_home["robots"] == "noindex", f"got {test_home['robots']!r}")
    for address, name in (
        ("/test/tournaments/", "Tournaments"),
        ("/test/charts/win-analytics/", "Win Analytics"),
        ("/test/charts/civvis-performance/", "CIVVIS Performance"),
        ("/test/charts/civ-ai-interpretability/", "Civ AI Interpretability"),
        ("/test/charts/ai-insights/", "AI Insights"),
        ("/test/charts/unreviewed-gen-ai-charts/", "Unreviewed Gen AI Charts"),
        ("/test/charts/project-chronology/", "Project Chronology"),
        ("/test/charts/general/", "General"),
    ):
        passed = hit(path=address)
        check(f"{address} passes through to the test {name} page",
              passed["status"] == 200 and passed["body"].strip() == f"asset:{address}"
              and passed["robots"] == "noindex",
              f"got {passed['status']} {passed['body'][:60]!r} {passed['robots']!r}")
    test_download = hit(path="/test/download/")
    check("/test/download/ passes through to the test downloads page",
          test_download["status"] == 200 and "asset:/test/download/" in test_download["body"],
          f"got {test_download['status']}")

    # /beta — the lane's day-one name — is scrapped: an explicit 404 from
    # the worker itself. It cannot merely fall through, because for an
    # unknown HTML path the asset layer serves the front page (Pages'
    # single-page-app fallback) — the CI routing gate caught the old name
    # answering with a working copy of the site.
    for scrapped_path in ("/beta", "/beta/", "/beta/civvis.wasm"):
        scrapped = hit(path=scrapped_path)
        check(f"{scrapped_path} is scrapped",
              scrapped["status"] == 404 and not scrapped["location"],
              f"got {scrapped['status']} {scrapped['location']!r}")

    # The same cache rules hold in both lanes. Moving entry points and old
    # unversioned dependency URLs revalidate; generated content-addressed
    # URLs are immutable because changed bytes always get a different URL.
    for prefix, which in (("", "the stable lane's"), ("/test", "the test lane's")):
        module = hit(path=f"{prefix}/civvis.wasm")
        check(f"{which} module is served as application/wasm",
              module["contentType"] == "application/wasm", f"got {module['contentType']!r}")
        check(f"{which} module is revalidated rather than trusted",
              "must-revalidate" in (module["cacheControl"] or ""), f"got {module['cacheControl']!r}")
        atlas = hit(path=f"{prefix}/assets/feature-atlas.webp")
        check(f"{which} old atlas URLs are revalidated",
              "must-revalidate" in (atlas["cacheControl"] or ""),
              f"got {atlas['cacheControl']!r}")
        for filename in ("shim.js", "worker.js", "civvis.wasm", "assets/feature-atlas.webp"):
            versioned = hit(path=f"{prefix}/{filename}{V}")
            check(f"{which} versioned {filename} is immutable",
                  "max-age=31536000" in (versioned["cacheControl"] or "")
                  and "immutable" in (versioned["cacheControl"] or ""),
                  f"got {versioned['cacheControl']!r}")


@topic
def versions_held(hit: Hit, check) -> None:
    """a versioned address is kept for ever only when it is answered with that version

    An address that names a version is kept for ever only when it is
    answered with that version. For some seconds after a deploy the
    deployment before answers some requests, and a page left open
    across a deploy asks the new one for the versions it was built
    with: either way the file sent is this deployment's, and a browser
    told to keep it for a year has the wrong bytes at that address for
    a year (seen on the live site on 2026-12-15, of the engine), and so
    has everyone Cloudflare serves from the copy it keeps of that
    answer. Each lane says what it holds (`versions.json`,
    beta/held_versions.py). A file held at another version is for
    this visit and for no cache; where the deployment cannot say, the
    answer is asked about again, as an address with no version is.
    """
    for name, how in (
        (SCRIPT, dict(accepts="br", compressed=True)),
        (SCRIPT, dict(accepts="gzip", deployed=[SCRIPT, SCRIPT + ".br"])),
        (ENGINE, dict(accepts="gzip, br", deployed=[ENGINE + ".br", ENGINE + ".gz"])),
        (ENGINE, dict(accepts=None, deployed=[ENGINE + ".br", ENGINE + ".gz"])),
        (ENGINE, dict(method="HEAD", accepts=None, deployed=[ENGINE + ".br", ENGINE + ".gz"])),
        ("/test/assets/openings/123.json.gz", dict(accepts="gzip, br", compressed=True)),
        (ART, dict(deployed=[ART])),
        (ART, dict(deployed=[ART], ask={"If-None-Match": f'"of:{ART}"'})),
        ("/shim.js", {}),
    ):
        told = ", ".join(f"{key}={value!r}" for key, value in how.items() if key in ("accepts", "method", "ask")) or "as it comes"
        right = hit(path=name + V, **how)
        check(f"{name} at the version held is kept ({told})",
              right["status"] in (200, 304) and kept_for_ever(right), f"got {right['status']} {right['cacheControl']!r}")
        wrong = hit(path=f"{name}?v={OTHER}", **how)
        # The file is sent all the same: for this visit, and for no
        # cache. So is word that a copy is still good (a 304): the copy
        # the browser has is this deployment's file, which is not what
        # the address names, and it is not to be kept either.
        check(f"{name} at another build's version is sent, for no cache ({told})",
              wrong["status"] == right["status"] and wrong["body"] == right["body"]
              and wrong["contentEncoding"] == right["contentEncoding"] and wrong["contentType"] == right["contentType"]
              and for_no_cache(wrong),
              f"got {wrong['status']} {wrong['body']!r} {wrong['contentEncoding']!r} {wrong['cacheControl']!r}")


@topic
def what_is_a_version(hit: Hit, check) -> None:
    """a version is whole, or its first sixteen digits or more"""
    # The bank's files and the engine's differences are asked for by the
    # first sixteen digits of their version, and nothing by fewer.
    for digits, is_kept in ((64, True), (40, True), (16, True), (15, False), (1, False), (0, False)):
        got = hit(path=f"{SCRIPT}?v={HELD[:digits]}")
        check(f"{digits} digits of the version held: {'kept' if is_kept else 'asked about again'}",
              kept_for_ever(got) if is_kept else asked_again(got), f"got {got['cacheControl']!r}")
    # What is no version at all names no build's bytes: a moving pointer.
    for said, version in (
        ("in capitals", HELD.upper()),
        ("with more after it", HELD + "0"),
        ("with a space before it", "%20" + HELD),
        ("that is no hash", "content-hash"),
        ("of letters past f", "g" * 64),
    ):
        got = hit(path=f"{SCRIPT}?v={version}")
        check(f"a version {said} is no version: asked about again", asked_again(got), f"got {got['cacheControl']!r}")
    # And a version that is one, and not the one held, is another build's.
    for said, version in (
        ("that is the held one's digits in another order", HELD[1:] + HELD[:1]),
        ("that ends where the held one does", HELD[-16:] + "00"),
        ("that begins as the held one does and goes on otherwise", HELD[:16] + "00"),
        ("that has the held one inside it", "00" + HELD[:40]),
    ):
        got = hit(path=f"{SCRIPT}?v={version}")
        check(f"a version {said} is not the version held", for_no_cache(got), f"got {got['cacheControl']!r}")
    # `HELD` is "c1" over and over, so every piece of it that starts on a
    # "c" is also its beginning, and its end. A version held that repeats
    # nothing tells a version that begins it from one found elsewhere in it.
    varied = hashlib.sha256(b"a version that repeats nothing").hexdigest()
    for said, version, told, means in (
        ("its first sixteen digits", varied[:16], kept_for_ever, "kept"),
        ("its last sixteen digits", varied[-16:], for_no_cache, "for no cache"),
        ("sixteen digits from inside it", varied[20:36], for_no_cache, "for no cache"),
    ):
        got = hit(path=f"/assets/app.js?v={version}", held={"": {"assets/app.js": varied}})
        check(f"{said} of a version that repeats nothing: {means}", told(got), f"got {got['cacheControl']!r}")
    got = hit(path=f"{SCRIPT}?v={OTHER}&v={HELD}")
    check("the first version an address names is the one it asks for", for_no_cache(got), f"got {got['cacheControl']!r}")
    got = hit(path=f"{SCRIPT}?v={HELD}&v={OTHER}")
    check("and the second is not", kept_for_ever(got), f"got {got['cacheControl']!r}")
    got = hit(path=f"{SCRIPT}?V={HELD}")
    check("`V` is not `v`", asked_again(got), f"got {got['cacheControl']!r}")


@topic
def versions_by_lane(hit: Hit, check) -> None:
    """each lane holds its own build's versions"""
    # Each lane holds its own build, and a file is its lane's.
    lanes = {"": {"assets/app.js": HELD, "test/assets/app.js": OTHER, "test/assets/only.js": HELD, "assets/a b.js": HELD,
                  "assets/\u00e9t\u00e9.js": HELD, "assets/a#b.js": HELD},
             "/test": {"assets/app.js": OTHER}}
    for address, version, told, means in (
        ("/assets/app.js", HELD, kept_for_ever, "kept"), ("/assets/app.js", OTHER, for_no_cache, "for no cache"),
        ("/test/assets/app.js", OTHER, kept_for_ever, "kept"), ("/test/assets/app.js", HELD, for_no_cache, "for no cache"),
        ("/assets/a%20b.js", HELD, kept_for_ever, "kept"), ("/assets/a%20b.js", OTHER, for_no_cache, "for no cache"),
        # A file the lane's list does not name is one it cannot speak of.
        ("/assets/a%2520b.js", HELD, asked_again, "asked about again"),
        ("/assets/%E0%A4%A.js", HELD, asked_again, "asked about again"),
        ("/assets/app_setup.js", HELD, asked_again, "asked about again"),
        ("/assets/app.js/", HELD, asked_again, "asked about again"),
        ("/home/assets/app.js", HELD, asked_again, "asked about again"),
        ("/Assets/app.js", HELD, asked_again, "asked about again"),
        ("/test/test/assets/app.js", OTHER, asked_again, "asked about again"),
        # Nor is the head lane's file the stable lane's to speak of.
        ("/test/assets/only.js", HELD, asked_again, "asked about again"),
        # A name outside ASCII is asked for as its UTF-8, and one with a
        # character an address keeps for itself as its escape.
        ("/assets/%C3%A9t%C3%A9.js", HELD, kept_for_ever, "kept"),
        ("/assets/a%23b.js", HELD, kept_for_ever, "kept"),
    ):
        got = hit(path=f"{address}?v={version}", held=lanes)
        check(f"{address} at {version[:4]}: {means}, by its own lane's list",
              told(got), f"got {got['status']} {got['cacheControl']!r}")

    # A deployment that does not say what it holds is told nothing of to
    # keep for a year: a file asked about again is a round trip, and a
    # wrong file kept is a wrong site. Nor is its file said to be another
    # build's, which it is not known to be: `no-store` of every file of a
    # lane would be the whole site downloaded again on every visit.
    for said, held in (
        ("from before there was a list", None),
        ("whose other lane alone has one", {"": {"assets/app.js": HELD}}),
        ("whose list is no JSON", {"/test": "{"}),
        ("whose list is empty text", {"/test": ""}),
        ("whose list is a list", {"/test": [HELD]}),
        ("whose list is a word", {"/test": '"' + HELD + '"'}),
        ("whose list is null", {"/test": "null"}),
        ("whose list has no such file", {"/test": {"assets/app_setup.js": HELD}}),
        ("whose list has a number for it", {"/test": {"assets/app.js": 7}}),
        ("whose list has a list for it", {"/test": {"assets/app.js": [HELD]}}),
        ("whose list has a short version for it", {"/test": {"assets/app.js": HELD[:40]}}),
        ("whose list has it in capitals", {"/test": {"assets/app.js": HELD.upper()}}),
        ("whose list has more after the version", {"/test": {"assets/app.js": HELD + "0"}}),
        ("whose list has more before the version", {"/test": {"assets/app.js": "0" + HELD}}),
        ("whose asset layer fails at the list", {"/test": "down"}),
    ):
        got = hit(path=SCRIPT + V, held=held)
        check(f"a deployment {said}: the file is sent, and asked about again",
              got["status"] == 200 and got["body"] == "asset:" + SCRIPT and asked_again(got),
              f"got {got['status']} {got['body']!r} {got['cacheControl']!r}")
    # The names every object has are no files of a lane.
    for name in ("constructor", "__proto__", "toString", "hasOwnProperty"):
        got = hit(path=f"/assets/{name}?v={HELD}", held={"": {}})
        check(f"/assets/{name} is not held by a lane that lists nothing", asked_again(got), f"got {got['cacheControl']!r}")
    # A deployment with no 404 page sends its root page for an address
    # with nothing at it, the list's too, and a page is no list.
    got = hit(path=ENGINE + V, accepts=None, deployed=[ENGINE + ".gz"], bare="root", held=None)
    check("a page where the list would be is not a list",
          got["status"] == 200 and got["contentEncoding"] == "gzip" and asked_again(got),
          f"got {got['status']} {got['contentEncoding']!r} {got['cacheControl']!r}")
    # A part of the file (`206`) is of the file's bytes as the whole is.
    for version, told, means in ((HELD, kept_for_ever, "kept"), (OTHER, for_no_cache, "for no cache")):
        got = hit(path=f"{ART}?v={version}", deployed=[ART], ask={"Range": "bytes=0-5"})
        check(f"a part of {ART} at {version[:4]}: {means}", got["status"] == 206 and told(got),
              f"got {got['status']} {got['cacheControl']!r}")


@topic
def missing_files(hit: Hit, check) -> None:
    """an answer that is not the file is not kept"""
    # An answer that is not the file is not one to keep, whatever is held
    # and whatever is asked for: the file may be there the next time.
    # (The list is asked for with the file, so it is read for nothing here.)
    for said, version in (("the held version", HELD), ("another version", OTHER)):
        got = hit(path=f"{SCRIPT}?v={version}", deployed=[])
        check(f"{said} of a file that is not there: the 404, for no cache",
              got["status"] == 404 and for_no_cache(got), f"got {got['status']} {got['cacheControl']!r}")
        got = hit(path=f"{SCRIPT}?v={version}", accepts=None, deployed=[], bare="down")
        check(f"{said} from an asset layer that fails: its answer, asked about again",
              got["status"] == 503 and asked_again(got), f"got {got['status']} {got['cacheControl']!r}")
    # No such file is said for no cache, of a file a build can have: for
    # some seconds after a deploy the deployment before answers, and it
    # has not got what is new. Cloudflare makes `max-age=0` four hours
    # on a script or a picture, 404 or not.
    for address, deployed in (
        ("/assets/app_new.js" + V, ["/assets/app.js"]),
        ("/assets/app_new.js", ["/assets/app.js"]),
        ("/test/assets/app_new.js" + V, ["/test/assets/app.js"]),
        ("/assets/new-atlas.webp" + V, ["/assets/app.js"]),
        ("/assets/engine-deltas/0f1e2d3c4b5a6978.bin.gz?v=" + HELD[:16], ["/assets/app.js"]),
        ("/new.js" + V, ["/shim.js"]),
        ("/test/extra.wasm", ["/test/shim.js"]),
    ):
        for told, bare in (("with the 404 page", False), ("with no page", True)):
            got = hit(path=address, deployed=deployed, bare=bare)
            check(f"{address} is not there, {told}: for no cache",
                  got["status"] == 404 and for_no_cache(got), f"got {got['status']} {got['cacheControl']!r}")
    got = hit(path="/assets/app_new.js" + V, deployed=["/assets/app.js"], ask={"If-None-Match": '"asset:/assets/app.js"'})
    check("nor is it kept when the browser had a copy to ask about",
          got["status"] == 404 and for_no_cache(got), f"got {got['status']} {got['cacheControl']!r}")
    # A page that is not there is a page: asked about again, as it was.
    for address in ("/no-such-page/", "/test/no-such-page/", "/no-such-page.html", "/notes.txt"):
        got = hit(path=address, deployed=["/shim.js"])
        check(f"{address} is not there either, and is asked about again",
              got["status"] == 404 and asked_again(got), f"got {got['status']} {got['cacheControl']!r}")
    # And a file that is there, asked for by no version, as it was too.
    got = hit(path="/assets/app.js", deployed=["/assets/app.js"])
    check("a script that is there, by no version: asked about again",
          got["status"] == 200 and asked_again(got), f"got {got['status']} {got['cacheControl']!r}")


@topic
def lists_read(hit: Hit, check) -> None:
    """a deployment's list of versions is read once"""
    # The list is read once for a deployment, and only for an address
    # that could be told to be kept.
    got = hit(path=SCRIPT + V, again=4)
    check("five requests read the lane's list once", got["lists"] == 1 and kept_for_ever(got),
          f"got {got['lists']} reads, {got['cacheControl']!r}")
    got = hit(path=SCRIPT + V, then="/assets/app.js" + V)
    check("each lane's list is read, once", got["lists"] == 2 and kept_for_ever(got),
          f"got {got['lists']} reads, {got['cacheControl']!r}")
    got = hit(path=SCRIPT + V, again=2, then=ENGINE + V)
    check("and a second file of a lane reads none", got["lists"] == 1 and kept_for_ever(got),
          f"got {got['lists']} reads, {got['cacheControl']!r}")
    got = hit(path=f"{SCRIPT}?v={OTHER}", again=3, then=SCRIPT + V)
    check("nor does a version the lane does not hold read it again", got["lists"] == 1 and kept_for_ever(got),
          f"got {got['lists']} reads, {got['cacheControl']!r}")
    for address, why in ((SCRIPT, "no version"), (f"{SCRIPT}?v=abc", "a version that is no hash"),
                         ("/test/" + V, "a page"), ("/test/build.json" + V, "a file that is never kept"),
                         ("/test/home/" + V, "a page in a folder")):
        got = hit(path=address)
        check(f"an address with {why} reads no list", got["lists"] == 0 and asked_again(got),
              f"got {got['lists']} reads, {got['cacheControl']!r}")
    # One that could not be read is not remembered: the next request for
    # a versioned file reads it again.
    got = hit(path=SCRIPT + V, again=2, held={"/test": "down"})
    check("a list that could not be read is asked for again", got["lists"] == 3 and asked_again(got),
          f"got {got['lists']} reads, {got['cacheControl']!r}")
    got = hit(path=SCRIPT + V, again=2, held={"/test": "{"})
    check("and so is one that was no list", got["lists"] == 3 and asked_again(got),
          f"got {got['lists']} reads, {got['cacheControl']!r}")
    got = hit(path=SCRIPT + V, again=2, held=None)
    check("and so is one that was not there", got["lists"] == 3 and asked_again(got),
          f"got {got['lists']} reads, {got['cacheControl']!r}")
    for said, listed in (("a word", '"' + HELD + '"'), ("a number", "7"), ("a list", [HELD])):
        got = hit(path=SCRIPT + V, again=2, held={"/test": listed})
        check(f"and so is one that was {said}", got["lists"] == 3 and asked_again(got),
              f"got {got['lists']} reads, {got['cacheControl']!r}")
    got = hit(path="/assets/app.js" + V, then=[SCRIPT + V, "/assets/app.js" + V],
              held={"": {"assets/app.js": HELD}, "/test": "down"})
    check("a list one lane could not read costs the other lane's nothing", got["lists"] == 2 and kept_for_ever(got),
          f"got {got['lists']} reads, {got['cacheControl']!r}")
    # A lane whose list could not be written is published with an empty
    # one (beta/publish.sh), so that its file is its own: an address with
    # no file at it would be answered with the list Pages kept of the
    # deployment before. An empty list is a list. Nothing of the lane is
    # kept, nothing is said to be another build's, and it is read once.
    for said, empty in (("as publish.sh writes it", "{}\n"), ("as an object", {})):
        got = hit(path=SCRIPT + V, again=2, then=f"{ENGINE}?v={OTHER}", held={"": empty, "/test": empty})
        check(f"an empty list, {said}: asked about again, and read once",
              got["lists"] == 1 and got["status"] == 200 and asked_again(got),
              f"got {got['lists']} reads, {got['status']} {got['cacheControl']!r}")


@topic
def filed_reports(hit: Hit, check) -> None:
    """the report dialog can file a GitHub issue

    The home page's report dialog files GitHub issues through POST
    /report. The GitHub call itself is stubbed in the harness, so these
    checks see exactly what would have been filed — and no test run can
    open a real issue.
    """
    tokened = {"GITHUB_ISSUE_TOKEN": "a-fine-grained-token"}
    report = {
        "kind": "feature",
        "title": "A sharper minimap",
        "details": "The coastlines smear at small sizes.",
        "reporter": "swift-settler-47",
    }
    unconfigured = hit(path="/report", method="POST", json=report)
    check("no token means an honest 503",
          unconfigured["status"] == 503 and "not configured" in unconfigured["body"],
          f"got {unconfigured['status']} {unconfigured['body'][:60]!r}")
    check("an unconfigured endpoint calls nobody",
          not hit.page.evaluate("githubCalls.length"))

    wrong_verb = hit(path="/report", env=tokened)
    check("/report takes POST only", wrong_verb["status"] == 405,
          f"got {wrong_verb['status']}")

    filed = hit(path="/report", method="POST", json=report, env=tokened)
    check("a report is filed as an issue, linked under /github and not by its owner",
          filed["status"] == 201 and "/github/issues/999" in filed["body"]
          and "someone" not in filed["body"] and "github.com" not in filed["body"],
          f"got {filed['status']} {filed['body'][:80]!r}")
    call = hit.page.evaluate("githubCalls[0]") or {}
    payload = call.get("payload") or {}
    check("the issue lands on the CIVVIS repository",
          call.get("url") == "https://api.github.com/repos/someone/civvis/issues"
          and call.get("method") == "POST",
          f"got {call.get('method')!r} {call.get('url')!r}")
    check("the token rides in the Authorization header",
          call.get("auth") == "Bearer a-fine-grained-token" and call.get("agent"),
          f"got {call.get('auth')!r} agent {call.get('agent')!r}")
    check("a feature request is labelled for triage",
          payload.get("labels") == ["from-site", "enhancement"],
          f"got {payload.get('labels')!r}")
    check("the issue signs the chosen pen name",
          payload.get("title") == "A sharper minimap"
          and "swift-settler-47" in (payload.get("body") or ""),
          f"got {payload.get('body')!r}")
    # Each lane's home page posts to its own lane, so the build an issue
    # names is the one its reporter was looking at: the promoted build
    # from the front page, never the test lane's.
    check("a report from the front page names the stable build",
          "Build: `stable01`" in (payload.get("body") or "")
          and "head0002" not in (payload.get("body") or ""),
          f"got {payload.get('body')!r}")

    bugged = hit(path="/report", method="POST",
                 json={**report, "kind": "issue", "reporter": ""}, env=tokened)
    labels = (hit.page.evaluate("githubCalls[1]") or {}).get("payload", {}).get("labels")
    check("an issue report is labelled a bug",
          bugged["status"] == 201 and labels == ["from-site", "bug"],
          f"got {bugged['status']} {labels!r}")
    check("no reporter signs as anonymous",
          "anonymous" in (hit.page.evaluate("githubCalls[1]") or {}).get("payload", {}).get("body", ""))

    # The honeypot: the dialog ships an off-screen field no person fills.
    # A filled one is a bot, thanked and given nothing.
    honeyed = hit(path="/report", method="POST",
                  json={**report, "website": "https://spam.example"}, env=tokened)
    check("a filled honeypot files nothing",
          honeyed["status"] == 201 and hit.page.evaluate("githubCalls.length") == 2,
          f"got {honeyed['status']} after {hit.page.evaluate('githubCalls.length')} calls")

    untitled = hit(path="/report", method="POST",
                   json={**report, "title": "x"}, env=tokened)
    check("a one-letter title is refused", untitled["status"] == 400,
          f"got {untitled['status']}")
    unparsed = hit(path="/report", method="POST", body={"not": "json"}, env=tokened)
    check("a non-JSON body is refused", unparsed["status"] == 400,
          f"got {unparsed['status']}")

    # The browser line is consent-gated: only a report carrying `device`
    # — the dialog's ticked checkbox — quotes it on the issue, and a
    # report without one records no browser line at all, whatever
    # User-Agent the request itself carried.
    consented = hit(path="/report", method="POST",
                    json={**report, "kind": "issue",
                          "device": "TestBrowser/9.9 (macOS)"},
                    env=tokened)
    quoted = (hit.page.evaluate("githubCalls[2]") or {}).get("payload", {}).get("body", "")
    check("a ticked box quotes the browser on the issue",
          consented["status"] == 201
          and "Browser: TestBrowser/9.9 (macOS)" in quoted,
          f"got {consented['status']} {quoted[-120:]!r}")
    check("an unticked box records no browser line",
          "Browser:" not in (hit.page.evaluate("githubCalls[0]") or {}).get("payload", {}).get("body", ""))

    # The issue is the owner's account speaking. Nothing a stranger types may
    # write to a person, mark another issue or show a picture there.
    calls_before = hit.page.evaluate("githubCalls.length")
    hit(path="/report", method="POST", env=tokened, json={
        **report, "title": "Ask @someone about #12",
        "details": "Hey @someone/team and @x-y, see #34 and a@b.example\n![p](https://x.example/p.png) <img src=x> <!-- -->\n"
                   "# A heading, 3 < 4, C# and done!", "device": "Browser @someone <b>"})
    quietly = (hit.page.evaluate(f"githubCalls[{calls_before}]") or {}).get("payload", {})
    text = quietly.get("title", "") + quietly.get("body", "")
    check("a report calls nobody and shows no picture",
          not re.search(r"@\w|#\d|<[\w/!]|!\[", text), f"got {text!r}")
    check("and reads as it was typed",
          "# A heading, 3 < 4, C# and done!" in text and "Hey @someone/team" in text.replace("\u200b", ""), f"got {text!r}")
    check("the first line says whose words they are",
          quietly.get("body", "").startswith("*A visitor of civvis.ai wrote this"), f"got {quietly.get('body')!r}")

    # Thirty in an hour are no visitors'. The dialog offers GitHub's own form.
    calls_before = hit.page.evaluate("githubCalls.length")
    recent = "githubRecent = Array.from({ length: %d }, () => ({ created_at: new Date(Date.now() - %d * 60000).toISOString() }))"
    hit.page.evaluate(recent % (30, 59))
    flooded = hit(path="/report", method="POST", json=report, env=tokened)
    check("the thirty-first report of an hour is not filed",
          flooded["status"] == 503 and hit.page.evaluate("githubCalls.length") == calls_before, f"got {flooded['status']}")
    check("only the site's own reports are counted, and no more than needed",
          "labels=from-site" in hit.page.evaluate("githubReads[0]") and "per_page=30" in hit.page.evaluate("githubReads[0]"))
    for count, minutes in ((30, 61), (29, 1)):
        hit.page.evaluate(recent % (count, minutes))
        check(f"{count} reports within {minutes} minutes stop nobody",
              hit(path="/report", method="POST", json=report, env=tokened)["status"] == 201)
    hit.page.evaluate("githubRecent = []")

    hit.page.evaluate("githubReply.status = 401")
    refused = hit(path="/report", method="POST", json=report, env=tokened)
    check("GitHub refusing the token surfaces as 502",
          refused["status"] == 502, f"got {refused['status']}")
    hit.page.evaluate("githubReply.status = 201")

    # The test lane's home page files through /test/report, the same
    # endpoint under its own lane, and its issue names the test build.
    calls_before = hit.page.evaluate("githubCalls.length")
    lane_filed = hit(path="/test/report", method="POST", json=report, env=tokened)
    lane_body = (hit.page.evaluate(f"githubCalls[{calls_before}]") or {}).get("payload", {}).get("body", "")
    check("a report from the test lane is filed",
          lane_filed["status"] == 201 and "/github/issues/999" in lane_filed["body"]
          and "someone" not in lane_filed["body"],
          f"got {lane_filed['status']} {lane_filed['body'][:80]!r}")
    check("a report from the test lane names the test build",
          "Build: `head0002`" in lane_body and "stable01" not in lane_body
          and "civvis.ai/test" in lane_body,
          f"got {lane_body!r}")
    check("/test/report takes POST only",
          hit(path="/test/report", env=tokened)["status"] == 405)
    check("the test lane's report endpoint is no page of the lane",
          "asset:" not in hit(path="/test/report", method="POST", json=report)["body"])


@topic
def password(hit: Hit, check) -> None:
    """TEST_PASSWORD closes it again

    The door still exists; it is just not shut unless somebody shuts it.
    This is checked because an unused capability is one that has quietly
    stopped working, and the day it is wanted is not the day to find out.
    """
    gated = {"TEST_PASSWORD": PASSWORD}
    closed = hit(path="/test/", env=gated)
    check("a set password shuts the door", "Test build" in closed["body"],
          f"got {closed['body'][:60]!r}")
    check("a shut door serves no viewer", "asset:" not in closed["body"])
    check("a shut door hides the engine too",
          "asset:" not in hit(path="/test/civvis.wasm", env=gated)["body"])
    check("a shut door covers every test page",
          "asset:" not in hit(path="/test/home", env=gated)["body"]
          and "asset:" not in hit(path="/test/download/", env=gated)["body"])

    wrong = hit(path="/test/", method="POST", body={"password": "0000"}, env=gated)
    check("a wrong password is refused", wrong["status"] == 401, f"got {wrong['status']}")
    check("a wrong password sets no cookie", not wrong["setCookie"])

    right = hit(path="/test/", method="POST", body={"password": PASSWORD}, env=gated)
    check("the password is accepted", right["status"] == 303, f"got {right['status']}")
    cookie = (right["setCookie"] or "").split(";")[0]
    check("the cookie is HttpOnly and Secure",
          "HttpOnly" in (right["setCookie"] or "") and "Secure" in (right["setCookie"] or ""))
    # What the cookie carries has to be proof of the password, never the
    # password: it is readable by anything that can read the response.
    check("the cookie is not the password itself", PASSWORD not in cookie, f"got {cookie!r}")
    check("the cookie opens it",
          hit(path="/test/", cookie=cookie, env=gated)["body"].strip() == "asset:/test/")
    check("a forged cookie does not",
          "asset:" not in hit(path="/test/", cookie="civvis_test=" + "0" * 64, env=gated)["body"])


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--chrome", default=find_chrome())
    args = parser.parse_args(argv)

    print("==> the shim intercepts every route the engine answers")
    drift = engine_route_drift(HERE)
    if drift:
        print(
            f"    FAIL shim.js ENGINE_ROUTES is missing {', '.join(drift)}",
            file=sys.stderr,
        )
        return 1
    print("    ok   ENGINE_ROUTES covers src/wasm.rs")

    if not pathlib.Path(args.chrome).exists():
        print(f"no Chrome at {args.chrome}", file=sys.stderr)
        return 1

    stage = pathlib.Path(tempfile.mkdtemp(prefix="civvis-worker-"))
    # As publish.sh stages it: the repository's `owner/name` written over the
    # placeholder. A made-up one, so that nothing here names the real owner.
    (stage / "_worker.js").write_text(
        (HERE / "_worker.js").read_text(encoding="utf-8").replace(
            "__CIVVIS_REPOSITORY__", "someone/civvis"),
        encoding="utf-8",
    )
    (stage / "index.html").write_text(HARNESS, encoding="utf-8")

    port = free_port()
    httpd = serve(stage, port)
    chrome = Chrome("worker", "--disable-gpu", url=f"http://127.0.0.1:{port}/", binary=args.chrome)
    problems: list[str] = []
    try:
        dev = chrome.dev
        dev.call("Runtime.enable")
        dev.call("Page.enable")

        deadline = time.time() + 30
        while time.time() < deadline and not dev.evaluate("window.ready === true"):
            time.sleep(0.3)
        if not dev.evaluate("window.ready === true"):
            detail = "; ".join(dev.console[-3:]) or "no error reported"
            print(f"_worker.js did not load: {detail}", file=sys.stderr)
            return 1
        print("==> _worker.js parses and exports a fetch handler")

        hit = Hit(dev)
        for checks in TOPICS:
            print(f"==> {checks.__doc__.splitlines()[0]}")
            checks(hit, functools.partial(check, problems))
    finally:
        chrome.close()
        httpd.shutdown()
        shutil.rmtree(stage, ignore_errors=True)

    print()
    if problems:
        print(f"FAILED: {len(problems)} routing checks — {', '.join(problems)}", file=sys.stderr)
        return 1
    print("the site routes correctly.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
