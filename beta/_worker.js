// The whole site's request handler.
//
// The site is the same set of pages twice — one complete lane per build:
//
//   /              the STABLE lane — the promoted build, deliberately chosen:
//                  the viewer at /, the landing page at /home, the pages of
//                  Charts/ under /charts (Tournaments among them since
//                  2026-12-20, at /charts/tournaments; /tournaments
//                  forwards there), the native binaries at /download
//   /test/...      the HEAD lane — the same pages, republished automatically
//                  from the latest main: /test, /test/home, /test/download
//
// Both lanes are relative-pathed, so each works at its mount point without
// rewrites, and every link inside a lane stays inside the lane — reviewing
// /test means clicking around /test and never landing in prod. A lane is one
// commit's site and nothing else (its pages, their figures, the viewer's
// scripts, the engine), and each states its commit and its pages in its own
// build.json.
//
// It does not see every request. Each run of this file counts against the free
// plan's 100,000 a day, and `_routes.json` lists the addresses Pages answers
// without it: build.json, `/github/...` (`_redirects`), what scanners ask for.
//
// This file and 404.html are the exception, and the only one: a deployment
// has a single request handler, so they are main's for both lanes, and a
// change here reaches the front page without a promotion. Keep what is in
// here to routing and headers.
//
// One piece of that routing holds the lanes apart: a page a lane does not
// list in its build.json answers 404 here (`pageAnswer`), whatever the asset
// layer still remembers of it from an earlier deployment. And an address a
// page has left forwards to where the lane has the page now (`MOVED`).
//
// **This is a `_worker.js`, deliberately, and it must stay one.** Cloudflare
// Pages also supports a `functions/` directory, and that is the obvious way to
// write this — but `functions/` is resolved relative to the *working
// directory* wrangler is invoked from, not the directory being deployed. Run
// the deploy from anywhere but the project root and the gate is silently left
// behind: the upload succeeds, the site works, and the test lane is wide open with
// nothing to show that anything went wrong. It happened once here already,
// which is why `verify.py` now proves the routing answers rather than assuming
// it is there. A `_worker.js` sits *inside* the deployed directory and cannot
// be separated from it.

const COOKIE = "civvis_test";

// Where the source lives, said once and in no page.
//
// The repository's address on GitHub starts with its owner's account name,
// and an account name is a person's. So no page, script or document of the
// site spells it: they link `https://civvis.ai/github/...`, and this forwards
// each to the same path of the repository, wherever it is today. `publish.sh`
// writes the real `owner/name` over the placeholder when it copies this file
// into a deployment (the workflow's own `GITHUB_REPOSITORY`, or the
// publishing checkout's origin), so moving the repository moves every link
// without an edit, and the tree never carries the name.
const REPOSITORY = "__CIVVIS_REPOSITORY__";

/// `/github`, `/github/<anything>` and `/github.git/<anything>` (a clone's
/// first request follows a forward), query string kept. A 302: the address
/// behind it is allowed to move. On the site `_redirects` answers these before
/// a request gets here (`_routes.json`); this is the same answer for a
/// deployment that lost either file.
function sourceAnswer(url) {
  const asked = /^\/github(\.git)?(\/.*)?$/.exec(url.pathname);
  if (!asked) return null;
  // A build published from a clone with no GitHub origin never had the
  // placeholder written over: say so rather than forward to nowhere.
  if (!REPOSITORY.includes("/")) {
    return new Response("Not found", {
      status: 404,
      headers: { "Cache-Control": "no-store", "X-Robots-Tag": "noindex" },
    });
  }
  return new Response(null, {
    status: 302,
    headers: {
      Location: `https://github.com/${REPOSITORY}${asked[1] || ""}${asked[2] || ""}${url.search}`,
      "Cache-Control": "public, max-age=300",
      "X-Robots-Tag": "noindex",
    },
  });
}
const WEEK = 60 * 60 * 24 * 7;

/// What the cookie carries: proof of the password rather than the password.
async function token(password) {
  const digest = await crypto.subtle.digest(
    "SHA-256",
    new TextEncoder().encode(`civvis.ai/test:${password}`),
  );
  return [...new Uint8Array(digest)].map((b) => b.toString(16).padStart(2, "0")).join("");
}

/// Compare without leaking where two strings first differ.
function sameToken(a, b) {
  if (typeof a !== "string" || typeof b !== "string" || a.length !== b.length) return false;
  let differences = 0;
  for (let i = 0; i < a.length; i++) differences |= a.charCodeAt(i) ^ b.charCodeAt(i);
  return differences === 0;
}

function cookieValue(request, name) {
  const header = request.headers.get("Cookie") || "";
  for (const part of header.split(";")) {
    const [key, ...rest] = part.trim().split("=");
    if (key === name) return rest.join("=");
  }
  return null;
}

function askForIt(wrong) {
  const page = `<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="robots" content="noindex">
<title>CIVVIS — test build</title>
<style>
  :root { color-scheme: dark; }
  * { box-sizing: border-box; }
  body {
    margin: 0; min-height: 100vh; display: flex; align-items: center; justify-content: center;
    background: radial-gradient(ellipse at 50% 0%, #10231d 0%, #07110f 60%);
    color: #e8e2d2; font-family: Georgia, "Times New Roman", serif; padding: 24px;
  }
  main { width: 100%; max-width: 340px; }
  form { width: 100%; text-align: center; }
  h1 { margin: 0; font-size: 34px; font-weight: 400; letter-spacing: 0.34em; text-indent: 0.34em; color: #d7b66a; }
  p { margin: 10px 0 30px; font-size: 12px; letter-spacing: 0.2em; text-transform: uppercase; color: #93aba0; }
  input {
    width: 100%; padding: 13px 16px; font-size: 17px; font-family: inherit; text-align: center;
    letter-spacing: 0.3em; color: #e8e2d2; background: #0d1a17;
    border: 1px solid #24413a; border-radius: 7px; outline: none;
  }
  input::placeholder { color: #8ba398; opacity: 1; }
  input:focus { border-color: #d7b66a; }
  input:focus-visible { outline: 2px solid #d7b66a; outline-offset: 2px; }
  button {
    width: 100%; margin-top: 12px; padding: 12px; font-size: 13px; font-family: inherit;
    letter-spacing: 0.24em; text-transform: uppercase; cursor: pointer;
    color: #15221c; background: #d7b66a; border: 0; border-radius: 7px;
  }
  button:hover { background: #f6e4ac; }
  button:focus-visible { outline: 2px solid #f6e4ac; outline-offset: 2px; }
  .wrong { margin-top: 16px; font-size: 12px; letter-spacing: 0.14em; color: #e5a695; }
</style></head>
<body>
  <main><form method="POST">
    <h1>CIVVIS</h1>
    <p>Test build</p>
    <input name="password" type="password" autofocus autocomplete="current-password"
           aria-label="Password" placeholder="password">
    <button type="submit">Enter</button>
    ${wrong ? '<div class="wrong" role="alert">That is not the password.</div>' : ""}
  </form></main>
</body></html>`;
  return new Response(page, {
    status: wrong ? 401 : 200,
    headers: {
      "Content-Type": "text/html; charset=utf-8",
      "Cache-Control": "no-store",
      "X-Robots-Tag": "noindex",
    },
  });
}

/// File a visitor's report as a GitHub issue.
///
/// The home page's "Report Issue / Suggest Feature" dialog posts here for the
/// visitors who chose *not* to use a GitHub account — the site itself opens
/// the issue on their behalf, under a token the Pages environment names as
/// `GITHUB_ISSUE_TOKEN`. Without that token the answer is an honest 503 and
/// the dialog falls back to offering the prefilled GitHub form, so an
/// unconfigured deployment degrades to "bring your own account" rather than
/// swallowing reports.
///
/// The issue carries a `from-site` label (plus `bug` or `enhancement`), so
/// triage is one filter, and the body states the reporter's chosen name, the
/// deployed build and — only with the reporter's permission — the browser:
/// the dialog sends `device` when its checkbox is ticked, and a report
/// without one records nothing about the machine it came from. The request's
/// own User-Agent header is deliberately never quoted.
///
/// `lane` is where the report was filed from: "" for the front page's
/// dialog, "/test" for the test lane's. Each lane's home page posts to its
/// own lane, so the build named on the issue is the one the reporter was
/// looking at.
///
/// The issue is opened by the owner's account, so what a stranger typed must
/// not act for it: `quiet` keeps it to the letters it is made of, and the
/// first line says whose words follow. `tooManyReports` stops the form at
/// `REPORTS_AN_HOUR`; the dialog then offers GitHub's own form with the
/// report in it, as it does for any 5xx.
const REPORTS_AN_HOUR = 30;

// An `@name` would write to that person, a `#12` would leave a mark on that
// issue, a tag or `![` would put a stranger's picture on the page. A space of
// no width after the sign stops each, and reads as nothing.
function quiet(text) {
  return text.replace(/[@#<](?=[\w/!-])|!(?=\[)/g, "$&\u200b");
}

async function tooManyReports(headers) {
  try {
    const recent = await fetch(
      `https://api.github.com/repos/${REPOSITORY}/issues?labels=from-site&state=all&sort=created&direction=desc&per_page=${REPORTS_AN_HOUR}`,
      { headers });
    const issues = recent.ok ? await recent.json() : [];
    return issues.length >= REPORTS_AN_HOUR && Date.now() - Date.parse(issues[REPORTS_AN_HOUR - 1].created_at) < 3_600_000;
  } catch {
    return false;
  }
}

async function fileReport(request, env, url, lane) {
  const token = env.GITHUB_ISSUE_TOKEN;
  const answer = (status, payload) =>
    new Response(JSON.stringify(payload), {
      status,
      headers: { "Content-Type": "application/json", "Cache-Control": "no-store" },
    });
  if (!token) return answer(503, { error: "reporting is not configured" });

  // A report is a couple of paragraphs. Refuse anything that is not, before
  // parsing it, and cap every field again after: limits here, the honeypot
  // and `REPORTS_AN_HOUR` are the whole spam defence, so they are tight.
  const raw = await request.text();
  if (raw.length > 20_000) return answer(413, { error: "too long" });
  let report;
  try {
    report = JSON.parse(raw);
  } catch {
    return answer(400, { error: "not JSON" });
  }
  // The dialog ships an off-screen "website" field no person ever fills.
  // A filled one is a bot, told "thanks" and given nothing.
  if (report.website) return answer(201, { url: "" });
  const kind = report.kind === "feature" ? "feature" : "issue";
  const title = String(report.title || "").trim();
  const details = String(report.details || "").trim();
  // The name is rendered as an identity claim in the issue body, so it gets
  // word characters only — a "pen name" must not smuggle markdown, links or
  // an @-mention into bold type.
  const reporter =
    String(report.reporter || "").replace(/[^\w. -]/g, "").trim().slice(0, 60) || "anonymous";
  if (title.length < 3 || title.length > 140) return answer(400, { error: "title must be 3–140 characters" });
  if (details.length > 5000) return answer(400, { error: "details must stay under 5000 characters" });

  // One report per address per minute, kept in the edge cache. Best-effort —
  // the cache is per-colo and may evict early — but it prices out the only
  // cheap abuse: a loop hammering this endpoint from one machine.
  const ip = request.headers.get("CF-Connecting-IP") || "unknown";
  const cooldown = new Request(`https://civvis.ai/__report-cooldown/${ip}`);
  const cache = typeof caches !== "undefined" ? caches.default : null;
  if (cache) {
    if (await cache.match(cooldown)) return answer(429, { error: "one report a minute, please" });
    await cache.put(cooldown, new Response("held", { headers: { "Cache-Control": "max-age=60" } }));
  }

  const github = {
    Authorization: `Bearer ${token}`,
    Accept: "application/vnd.github+json",
    // GitHub refuses any request that does not say who is asking.
    "User-Agent": "civvis.ai report dialog",
  };
  if (await tooManyReports(github)) return answer(503, { error: "too many reports at once" });

  // Stamp the report with the build it was filed against — the lane's own
  // build.json says which commit it serves, and a bug without a commit is a
  // guessing game. Absence (old bundle, test harness) is fine: unstamped.
  let build = "";
  try {
    const shipped = await laneBuild(env, url, lane);
    if (shipped) build = shipped.short || "";
  } catch {}

  // The browser line is consent-gated: `device` arrives only when the
  // dialog's checkbox was ticked. Control characters out, length capped —
  // it is quoted verbatim on a public issue.
  const device = String(report.device || "").replace(/[^\x20-\x7E]/g, " ").trim().slice(0, 400);
  const body =
    `*A visitor of civvis.ai${lane} wrote this in the site's report form, without a GitHub account. Name given: **${reporter}***\n\n---\n\n` +
    `${quiet(details) || "(no details given)"}\n\n---\n` +
    (build ? `Build: \`${build}\`\n` : "") +
    (device ? `Browser: ${quiet(device)}` : "");
  const filed = await fetch(`https://api.github.com/repos/${REPOSITORY}/issues`, {
    method: "POST",
    headers: { ...github, "Content-Type": "application/json" },
    body: JSON.stringify({
      title: quiet(title),
      body,
      labels: ["from-site", kind === "feature" ? "enhancement" : "bug"],
    }),
  });
  if (!filed.ok) return answer(502, { error: "GitHub would not take the issue" });
  const issue = await filed.json();
  // Not `issue.html_url`: that address spells the repository's owner, and
  // this reply is shown to whoever filed the report. The same issue under
  // /github, which `sourceAnswer` forwards.
  return answer(201, {
    url: issue.number ? new URL(`/github/issues/${issue.number}`, url).href : "",
    number: issue.number,
  });
}

// Every compressible file of the game page but the page itself, which has
// its own rule (`PAGE_COPY`). publish.sh writes a `.br` beside each at
// brotli's slowest setting, and build.json's `download_bytes` — the Build
// size the viewer shows — counts those copies;
// Cloudflare's own on-the-fly compression favours speed and comes out about
// 30% larger on the engine.
//
// The engine's parts are `.bin` since 2027-01-01. Cloudflare's edge keeps a file
// by the ending of its address: `.js`, `.gz`, `.bin` and pictures are on its list and
// `.wasm` is not, so each visit's every part was a run of this Worker, 40 to 75 ms
// where a kept file takes 25, and 424 ms the first time. A lane from before has them
// as `.wasm`.
const PRECOMPRESSED =
  /^(?:\/test)?\/(?:civvis\.wasm|shim\.js|worker\.js|assets\/[^/]+\.(?:js|json|css)|assets\/engine-halves\/[^/]+\.(?:bin|wasm))$/;
// And the bank a first visit's world comes from
// (beta/bake_openings.mjs). Its files are gzip the page decodes itself, so
// that any static host can serve them, and each has its text again in brotli
// beside it: `<name>.json.br` beside `<name>.json.gz`. A browser that reads
// brotli is sent that in the gzip file's place, as the JSON it is, and
// decodes it on the way in; the shim has always read such a file as gzip or
// as its text. A world is 140 KB that way where it is 190 KB in gzip
// (2026-12-06).
const BANKED = /^((?:\/test)?\/assets\/openings\/[^/]+\.json)\.gz$/;
// Engine deltas (`beta/engine_delta.mjs`) also carry a brotli copy beside each
// `.bin.gz`: `<hash16>.bin.br`, compressed from the raw CVD1 bytes at brotli
// quality 11. `worker.js` already checks for gzip magic before gunzipping, so a
// browser that accepts brotli receives raw CVD1 bytes after transport decode,
// saving ~20-25% over the wire and skipping client-side gunzip.
const DELTA = /^((?:\/test)?\/assets\/engine-deltas\/[^/]+\.bin)\.gz$/;

// A page's copy: `index.html.br` beside `index.html`, for every page of a
// lane. The edge packs a page itself at brotli's quality 4, a quarter larger
// than the slowest setting makes it: on 2026-12-23 the site's eleven pages
// were 629 KB that way and 508 KB the other. It did so to a page sent ready
// packed too (2026-11-18: an 85,864-byte copy went out as 109,582 bytes).
// Cloudflare documents that it leaves the packing of an answer alone where
// the answer says `no-transform`, so a page's copy says so, and
// `beta/live_check.py` says after each publish whether it was left alone.
//
// Only a page's own address, the one with the slash: Pages forwards the
// others to it. And only in a lane whose build.json says it has the copies
// (`page_copies`). For up to a week Pages answers an address a deployment has
// no file at with the file an earlier one had there (the note at `ENGINE`),
// and a lane built with no brotli would be sent that build's pages.
const PAGE_COPY = /^(\/test)?\/(?:[a-z][a-z0-9-]*\/){0,2}$/;
// A chart or lane page's JSON sidecar (e.g. `/charts/civ-analytics/tables.json`):
// precompressed at brotli quality 11 alongside the page's `index.html.br` and
// gated on `page_copies` for the same retention reason as `PAGE_COPY`.
const PAGE_SIDECAR =
  /^(\/test)?\/(?!assets\/)((?:[a-z][a-z0-9-]*\/){1,2})[a-z0-9][a-z0-9._-]*\.json$/;
const PAGE_CACHE = "public, max-age=0, must-revalidate";

/// The file whose brotli copy answers a request, if publish.sh may have
/// written one: the file asked for, or the text of one of the bank's or a
/// delta's raw CVD1 bytes.
function precompressedPath(pathname) {
  if (PRECOMPRESSED.test(pathname)) return pathname;
  const banked = BANKED.exec(pathname);
  if (banked) return banked[1];
  const delta = DELTA.exec(pathname);
  return delta ? delta[1] : null;
}

// The engine is the one file that also has a gzip copy, `civvis.wasm.gz`
// (publish.sh), and the one file a deployment may hold in no other form:
// beta/upload_tree.py leaves the engine itself out of what is uploaded, for
// the /test lane every time and for any lane whose engine is too large.
//
// Cloudflare Pages takes no file over 25 MiB. The engine was 17.9 MB on
// 2026-12-15 and growing by about a megabyte a day, and past 25 MiB the
// file itself cannot be uploaded at all: a publish that tried would fail,
// and nothing would reach the site until the engine shrank. Its brotli copy
// was 3.8 MB that day and its gzip copy 5.9 MB, and every browser reads one
// or the other. So the engine is answered from a copy: the brotli copy to
// what reads brotli, and the gzip copy to everything else, said to be gzip,
// which a request that names no encoding has agreed to take (RFC 9110,
// 12.5.3), and which costs no CPU here where decoding 18 MB would. (The edge
// in front of this Worker decodes a copy for a client that did not ask for
// its encoding: seen on the live site that day, where a request naming no
// encoding was answered from the brotli copy with the engine's 17,895,104
// bytes.)
//
// The file itself is asked for only of a deployment that has no gzip copy,
// which is one built before there was such a copy. A deployment that has the
// copy is never asked for the file, whether it holds it or not, because what
// Pages says of the file cannot be told from what it keeps of an earlier
// deployment. For up to a week Pages goes on answering an address it has
// served a file at with that file, after a deployment has dropped it, with
// a 200 and nothing that says so. On 2026-12-15, the first day the /test
// engine was left out of the upload, a request at /test/civvis.wasm that
// read neither encoding was sent 18,121,334 bytes, an earlier deployment's
// engine, where the lane's engine was 18,204,805: this Worker had asked for
// the file first and taken the gzip copy only on a 404, which never came.
// (The same address with a query it had not been asked with got the 404.)
// The copies are in every deployment, and each is that deployment's engine
// byte for byte: upload_tree.py proves both before it leaves an engine out.
const ENGINE = /^(?:\/test)?\/civvis\.wasm$/;

/// The file of the deployment at `pathname`, or null. Pages answers an
/// unknown path with a page (its 404 page, or the root page), never with
/// nothing, so only what is not a page counts as a file.
async function deployedFile(env, url, pathname) {
  const file = new URL(url);
  file.pathname = pathname;
  file.search = "";
  const found = await env.ASSETS.fetch(new Request(file, {
    method: "GET",
    headers: { "Accept-Encoding": "identity" },
  }));
  if (found.ok && !/text\/html/.test(found.headers.get("Content-Type") || "")) return found;
  await found.body?.cancel();
  return null;
}

/// Whether the visitor's browser reads brotli. Workers rewrites a request's
/// own `Accept-Encoding`, so what the browser actually said comes from
/// `request.cf`. A request that said nothing has nothing there, and has
/// brotli in the header all the same: it was sent the brotli copy, which the
/// edge unpacked for it and kept so. An engine's difference went to every
/// browser after it at 2,659 KB for 1,124 (2026-12-31).
function readsBrotli(request) {
  const said = request.cf ? request.cf.clientAcceptEncoding : request.headers.get("Accept-Encoding");
  return /\bbr\b/.test(said ?? "");
}

/// The harder-compressed copy of this file, if there is one and the browser
/// can read it: `{ copy, encoding }`. A build made on a machine without
/// brotli has no `.br` copies.
async function precompressedCopy(request, env, url) {
  const page = PAGE_COPY.exec(url.pathname);
  const direct = page ? null : precompressedPath(url.pathname);
  const sidecar = !page && !direct ? PAGE_SIDECAR.exec(url.pathname) : null;
  const path = page ? `${url.pathname}index.html` : (direct || (sidecar ? url.pathname : null));
  if (request.method !== "GET" || !path) return null;
  if (!readsBrotli(request)) return null;
  const gatedLane = page ? (page[1] || "") : (sidecar ? (sidecar[1] || "") : null);
  // Both asked for at once: a copy of this Worker that has just started has read
  // no build.json yet, and a page waited for the one and then for the other.
  const reading = deployedFile(env, url, `${path}.br`);
  reading.catch(() => {});
  if (gatedLane !== null && (await laneBuild(env, url, gatedLane))?.page_copies !== true) {
    reading.then((file) => file?.body?.cancel()).catch(() => {});
    return null;
  }
  const copy = await reading;
  return copy ? { copy, encoding: "br", page: Boolean(page), sidecar: Boolean(sidecar) } : null;
}

/// The engine for a request its brotli copy did not answer: the gzip copy,
/// as gzip, from any deployment that has one, whatever the request reads
/// and whether it asks for the engine or only about it (HEAD). Null from a
/// deployment with no such copy, which is then asked for the file. The copy
/// is asked for first and the file not at all: see the note at `ENGINE`.
async function engineFromItsGzipCopy(request, env, url) {
  if (!ENGINE.test(url.pathname) || (request.method !== "GET" && request.method !== "HEAD")) return null;
  const copy = await deployedFile(env, url, `${url.pathname}.gz`);
  return copy ? { copy, encoding: "gzip" } : null;
}

// A file asked for by its version (`civvis.wasm?v=<sha256>`) is told to be
// kept for a year, because the version is the file's own bytes hashed
// (beta/cache_bust.py): changed bytes always have another address. That is
// true of the deployment the page came from, and it is not always the one
// that answers.
//
// For some seconds after a deploy the deployment before goes on answering
// some requests. On 2026-12-15 the publish's check of the live site
// (beta/live_check.py) asked for /test/civvis.wasm?v=72de4c7f..., six
// seconds after the deploy step ended and after both lanes' build.json
// showed the new build. It was sent 18,942,357 bytes with the sha256
// 61d12372...: the engine of the deployment before, byte for byte by that
// deployment's own record, and told to keep it for a year. Twenty seconds
// later the same address had the engine it names. A browser in those
// seconds keeps the older file under the newer address, and of a file that
// changes seldom goes on using it until the file changes again.
//
// The other way round needs no such seconds. A page left open across a
// deploy asks the new deployment for the versions it was built with, and
// was sent the new files under the old addresses to keep: wrong for that
// browser from the day a lane is promoted back to the build that had them.
//
// And it is not one browser's matter. Cloudflare, in front of this Worker,
// keeps an answer for a `.js`, a picture or a `.gz` at its edge as long as
// the answer says it may be kept, and sends that copy to whoever asks next
// without asking here (2026-12-15: 21 of the 55 versioned files the site's
// pages ask for came from such a copy, the oldest 18 hours old). A wrong
// file told to be kept for a year is everyone's who is served from there.
//
// So each lane says what it holds, by version: `versions.json` at its root
// (beta/held_versions.py writes it last, of every file such an address can
// name). Every deployment that has this rule has the file, an empty list
// where it could not be written (beta/publish.sh), so what is read here is
// this deployment's own and never one Pages kept of an earlier deployment
// (the note at `ENGINE`). An answer is one to keep only when the version
// asked for is the one held.
//
// Where the lane holds the file at another version, what is sent is known
// not to be what the address names, and nothing is to keep it: `no-store`.
// Asked about again is not enough there. Cloudflare turns a `max-age=0` on
// such a file into four hours for the browser (`max-age=14400,
// must-revalidate`, as /shim.js was answered that day), and four hours of
// an older script under a newer page is a site that stays broken through
// a reload. Where this deployment cannot say (no list, a file the list
// does not name, a `v` that is no version) the answer is the moving
// pointer it always was, asked about again.
//
// A version is the file's whole sha256, or its first sixteen digits or
// more: the opening bank and the engine's differences are asked for by
// sixteen (beta/bake_openings.mjs, beta/engine_delta.mjs).
const VERSION = /^[0-9a-f]{16,64}$/;
const LANE_FILE = /^(\/test)?\/(.+)$/;

// The lists read, by the asset layer they were read of and then by lane:
// one read for as long as this copy of the Worker lives. A copy of the
// Worker serves one deployment, and its asset layer is that deployment's.
// A list that could not be read is not remembered, so the next request
// reads it again. What is remembered is a list once read, never a read in
// flight: a read belongs to the request that began it, and a request that
// ends (a visitor who goes away) takes what it was reading with it, so
// another request waiting on the same read could be left with no answer.
// Requests that come together before the first read is done each read it.
const HELD = new WeakMap();

// The lane build manifests read, by asset layer and then by lane: one read
// for as long as this copy of the Worker lives, mirroring `HELD` above. A
// manifest that could not be read is not remembered, and only the resolved
// object (never an in-flight read) is cached so a cancelled visitor request
// cannot strand another request.
const BUILDS = new WeakMap();

async function readBuild(env, url, lane) {
  const shipped = await env.ASSETS.fetch(new Request(new URL(`${lane}/build.json`, url)));
  if (!shipped.ok) return null;
  const parsed = await shipped.json();
  return parsed && typeof parsed === "object" && !Array.isArray(parsed) ? parsed : null;
}

async function laneBuild(env, url, lane) {
  let lanes = BUILDS.get(env.ASSETS);
  if (!lanes) BUILDS.set(env.ASSETS, lanes = new Map());
  if (lanes.has(lane)) return lanes.get(lane);
  const build = await readBuild(env, url, lane).catch(() => null);
  if (build) lanes.set(lane, build);
  return build;
}

/// What `lane` of this deployment holds, a Map of each file's address in
/// the lane to its sha256, or null from a deployment that does not say.
async function readHeld(env, url, lane) {
  const found = await deployedFile(env, url, `${lane}/versions.json`);
  if (!found) return null;
  const listed = await found.json();
  if (!listed || typeof listed !== "object" || Array.isArray(listed)) return null;
  const held = new Map();
  for (const [name, version] of Object.entries(listed)) {
    if (typeof version === "string" && /^[0-9a-f]{64}$/.test(version)) held.set(name, version);
  }
  return held;
}

async function heldVersions(env, url, lane) {
  let lanes = HELD.get(env.ASSETS);
  if (!lanes) HELD.set(env.ASSETS, lanes = new Map());
  if (lanes.has(lane)) return lanes.get(lane);
  const held = await readHeld(env, url, lane).catch(() => null);
  if (held) lanes.set(lane, held);
  return held;
}

// What a first visit to a lane's front page asks for after the page, by address in
// the lane: its scripts, the engine's parts and the worlds one of which it opens on.
// A file nobody near a data center has asked for since the deploy takes 0.13 to 0.37 s to
// come there, and 0.03 to 0.05 s after that (2027-01-01, /test just published: the
// engine's five parts 374, 343, 206, 230 and 324 ms, five worlds 133 to 254). A first visit waited
// for that four times, one after the other: the page, its scripts, the engine's
// first part, its second. On a site with few visitors and a deploy every few hours
// many a visitor is the first one there. So the first front page a copy of this Worker
// sends is also the word to read the rest, and they are there when the browser asks.
const FIRST_VISIT = [/^shim\.js$/, /^assets\/app\.js$/, /^assets\/engine-halves\/[^/]+$/, /^assets\/openings\/\d+\.json\.gz$/, /^assets\/app_[a-z_]+\.js$/];
const READ_AHEAD = new WeakMap();

async function readFirstVisit(env, url, lane) {
  let lanes = READ_AHEAD.get(env.ASSETS);
  if (!lanes) READ_AHEAD.set(env.ASSETS, lanes = new Set());
  if (lanes.has(lane)) return;
  lanes.add(lane);
  const held = await heldVersions(env, url, lane);
  if (!held) { lanes.delete(lane); return; }
  const files = FIRST_VISIT.flatMap((kind) => [...held.keys()].filter((name) => kind.test(name)));
  // To its end: what is given up half way may not be kept.
  await Promise.allSettled(files.map(async (name) => {
    await (await deployedFile(env, url, `${precompressedPath(`${lane}/${name}`)}.br`))?.arrayBuffer();
  }));
}

/// What this deployment holds of the file a versioned address names:
/// "asked" when it is the version asked for, "other" when the lane holds
/// the file at another, and null when it cannot say.
async function versionHeld(env, url) {
  const version = url.searchParams.get("v") || "";
  const file = LANE_FILE.exec(url.pathname);
  if (!VERSION.test(version) || !file) return null;
  let name;
  try {
    name = decodeURIComponent(file[2]);
  } catch {
    return null;
  }
  const held = (await heldVersions(env, url, file[1] || ""))?.get(name);
  if (!held) return null;
  return held.startsWith(version) ? "asked" : "other";
}

// The address of one of a lane's pages: `<lane>/<name>` or, for a page in a
// folder of the site list (the pages of Charts/), `<lane>/<folder>/<name>`,
// with or without the trailing slash or `index.html`. The lane is "" for the
// stable lane and "/test" for the head lane; `/test` itself is the head
// lane's viewer, not a page of the stable lane named "test".
const PAGE_ADDRESS =
  /^(\/test)?\/([a-z][a-z0-9-]*(?:\/[a-z][a-z0-9-]*)?)(?:\/(?:index\.html)?)?$/;

// Where the pages that have moved are now, by the address each had.
//
// Until 2026-11-23 four pages answered at addresses that were not their
// names: Win Analytics at /research (what the page was called the day it was
// written), CIVVIS Performance and AI Interpretability beside it at the top
// of the site although the site list keeps them under Charts/, and
// Auto-Tourneys at /tournaments. An address now follows the list (operator:
// "clean up the URL please. standardized. please remove research from the
// url"): the name as the list shows it, in lower case with hyphens, under
// charts/ for a page of Charts/.
//
// The old addresses are in links this site does not control (video
// descriptions, issues, search results), so each forwards to its page. Only
// in a lane that has the page at its new address, though: a lane pinned to a
// revision from before the move still serves its pages where they were, and
// there the old address is the page.
//
// Tournaments was Auto-Tourneys from 2026-11-22 and at /auto-tourneys from
// 2026-11-23, and on 2026-11-24 it took its first name back, and with it
// its first address (operator: "change auto-outnrye to Tournaments.
// Auto-tourney suggests some self imrpvoing tourney thing"). So
// /auto-tourneys is an address it has left like the others. On 2026-11-25
// the page was named Experiments (operator: "rename tournaments to
// experiments") and its address followed the name, to /experiments, and on
// 2026-11-26 it took its name and its address back once more (operator:
// "change experiments back to tournaments"). So /experiments is one more
// address it has left, and /tournaments was where it was until 2026-12-20,
// when it became a page of Charts/ (operator: "lets move tournaments under
// charts/") and its address followed the list once more, to
// /charts/tournaments. So /tournaments is an address it has left as well.
//
// AI Interpretability was named Civ AI Interpretability on 2026-11-24
// (operator: "please change AI interpretability to "Civ AI
// Interpretability""), and its address followed the name once more. So this
// is a table of single moves, and an address a page has left twice
// (/interpretability) is followed move by move to wherever the lane has the
// page: /charts/ai-interpretability in a lane pinned to a revision from
// before the new name, /charts/civ-ai-interpretability in one from after.
//
// Random AI Charts was named Unreviewed Gen AI Charts on 2026-11-27
// (operator: "change random ai charts to unreviewed gen AI charts"), and its
// address followed the name.
const MOVED = {
  "battle-civvis-ai-in-civ-6": "steam-mod-civvis-ai-fix",
  research: "charts/win-analytics",
  performance: "charts/civvis-performance",
  interpretability: "charts/ai-interpretability",
  "charts/ai-interpretability": "charts/civ-ai-interpretability",
  experiments: "tournaments",
  "auto-tourneys": "tournaments",
  tournaments: "charts/tournaments",
  "charts/random-ai-charts": "charts/unreviewed-gen-ai-charts",
};

// A page that went back to an address it had left, by that address, and the
// addresses it had in between: Tournaments was at /auto-tourneys from
// 2026-11-23 to 2026-11-24 and at /experiments from 2026-11-25 to
// 2026-11-26. A lane pinned to a revision from in between has the page at
// the address it had then, and the address the page went back to forwards
// to it, as it did then: the front page, until the name is promoted, has the
// page at /experiments. This is asked of every address on the way an
// address's moves take (the address asked first), once the lane has the
// page at none of them, so /auto-tourneys reaches /experiments in such a
// lane as well. Until 2026-12-20 it was asked only of the address the moves
// end at, which was the address gone back to; the page has moved on from it
// since. Once no lane can be pinned to such a revision the entry can go.
const BETWEEN = {
  tournaments: ["auto-tourneys", "experiments"],
};

// An address no deployment has ever had a file at, so what the asset layer
// answers for it is the 404 page and nothing it kept from an earlier
// deployment.
const NO_SUCH_PAGE = "/__no-such-page__";

// The simulator's own pages, by address, and the mode each is (operator
// 2026-11-26: "maybe change the url for this to be of the form:
// civvis.ai/edge-of-tomorrow. the others can be civvis.ai/debugger and
// civvis.ai/doctor-strange. adopt this notatin please going forwad"). Until
// then each was the viewer's own address with a mode asked of it:
// `?mode=play`, `?mode=strange`, `?mode=tomorrow`.
//
// Each is its lane's viewer, served at its own address as it stands, and the
// page reads which one it is off that address (`CIVVIS_PAGE_MODE`, in
// web/index.html and beta/shim.js, which hold this same table; a test holds
// the three to one another). No slash ends the address: the viewer's paths
// are lane-relative, and from `/test/edge-of-tomorrow` they are the lane's
// (`/test/assets/...`) where from `/test/edge-of-tomorrow/` they would not be,
// so an address asked with one forwards to the address without.
//
// A lane says it has these addresses (`simulator_pages` in its build.json):
// one built before its viewer read them has not, and there each forwards to
// the old address, which is that viewer's way to the page. An old address
// forwards the other way, in a lane that has the new one: the old addresses
// are in links this site does not control.
const SIMULATOR_PAGES = {debugger: "play", "doctor-strange": "strange", "doctor-strange-debugger": "strange", "edge-of-tomorrow": "tomorrow", moneyball: "moneyball", "three-fronts": "fronts", "at-worlds-end": "worldsend"};
const SIMULATOR_ADDRESS = /^(\/test)?\/(debugger|doctor-strange|doctor-strange-debugger|edge-of-tomorrow|moneyball|three-fronts|at-worlds-end)(\/(?:index\.html)?)?$/;
const VIEWER_ADDRESS = /^(\/test)?\/(?:index\.html)?$/;

/// What one of the simulator's pages answers, asked at its address or at the
/// old one: `{ moved, status }` for a forward, `{ viewer }` for the lane's
/// viewer to be served as it stands, and `null` for everything else.
async function simulatorAnswer(request, env, url) {
  if (request.method !== "GET" && request.method !== "HEAD") return null;
  const asked = SIMULATOR_ADDRESS.exec(url.pathname);
  const rest = new URLSearchParams(url.search);
  let lane, name;
  if (asked) {
    [, lane = "", name] = asked;
  } else {
    const root = VIEWER_ADDRESS.exec(url.pathname);
    if (!root) return null;
    lane = root[1] || "";
    const mode = rest.get("mode");
    name = Object.keys(SIMULATOR_PAGES).find((page) => SIMULATOR_PAGES[page] === mode);
    if (!name) return null;
    rest.delete("mode");
  }
  let carried = false;
  try {
    const shipped = await laneBuild(env, url, lane);
    if (shipped) carried = Array.isArray(shipped.simulator_pages);
  } catch {
    carried = false;
  }
  const query = (params) => (String(params) ? `?${params}` : "");
  if (!asked) {
    // The old address, in a lane that has the new one. A permanent move.
    return carried ? { moved: `${lane}/${name}${query(rest)}`, status: 301 } : null;
  }
  if (!carried) {
    // A lane from before: its viewer finds the page by the old address. Not
    // permanent, because the lane's next build will have the new one.
    const old = new URLSearchParams(url.search);
    old.set("mode", SIMULATOR_PAGES[name]);
    return { moved: `${lane}/${query(old)}`, status: 302 };
  }
  if (asked[3]) return { moved: `${lane}/${name}${url.search}`, status: 301 };
  return { viewer: `${lane}/` };
}

/// What a page address answers in its lane, when it is not simply the file
/// there: `{ absent: true }` for a page the lane does not carry, `{ moved:
/// "<path>" }` for an address whose page the lane has somewhere else, and
/// `null` for everything that is served as it is asked for.
///
/// A lane is one commit's site, and its own `build.json` lists the pages it
/// has (`pages`, by address). The deployed directory already holds exactly
/// those, but the directory is not the last word on what an address answers:
/// **Pages keeps serving a file it has served before for up to a week after a
/// deployment removes it**, from each data center's cache ("asset
/// retention"). So a page that left a lane goes on answering there, a week at
/// a time, for every reader near a data center that had served it. That is
/// how the AI Interpretability page was still on the front page on
/// 2026-11-23, after the deployment that took it out: a 404 on
/// `civvis.pages.dev`, a 404 with a query string, and the old page, two hours
/// stale, at the address itself.
///
/// So the lane's list is asked here, where the answer cannot be a kept copy.
/// A lane that does not say what it carries (a bundle from before lanes
/// listed their pages, or a `build.json` that cannot be read) is passed
/// through as before.
///
/// An address the lane does not list is then one of three things. An address
/// its page has left (`MOVED`) forwards to the page, when this lane has the
/// page at an address it moved to since: the first one it lists, following
/// the moves in order, or else at one it had in between two stays at an
/// address on the way (`BETWEEN`). A folder of the site list (`/charts`) opens the first page the
/// lane lists in it, as Charts/ does in the list itself: the folder has no
/// page of its own. Anything else is a page the lane does not have.
async function pageAnswer(request, env, url) {
  if (request.method !== "GET" && request.method !== "HEAD") return null;
  const address = PAGE_ADDRESS.exec(url.pathname);
  if (!address) return null;
  const [, lane = "", name] = address;
  if (!lane && name === "test") return null;
  let pages;
  try {
    const shipped = await laneBuild(env, url, lane);
    if (!shipped) return null;
    pages = shipped.pages;
  } catch {
    return null;
  }
  if (!Array.isArray(pages) || pages.includes(name)) return null;
  let now = name;
  const way = [name];
  if (Object.hasOwn(MOVED, name)) {
    // Move by move, to the first address this lane has the page at. No
    // address is in the table twice over (a test holds it to that), so the
    // walk ends; the count is only so that a mistake here cannot spin.
    for (let moves = 0; Object.hasOwn(MOVED, now) && moves < 16; moves += 1) {
      now = MOVED[now];
      if (pages.includes(now)) return { moved: `${lane}/${now}/` };
      way.push(now);
    }
  }
  // Or the lane is from days between two stays at an address on the way
  // (the address asked first): the page is where it was then.
  const back = way.find((address) => Object.hasOwn(BETWEEN, address));
  if (back !== undefined) {
    const away = BETWEEN[back].find((page) => pages.includes(page));
    return away ? { moved: `${lane}/${away}/` } : { absent: true };
  }
  if (now !== name) return { absent: true };
  const first = pages.find((page) => typeof page === "string" && page.startsWith(`${name}/`));
  if (first) return { moved: `${lane}/${first}/` };
  return { absent: true };
}

// A page's validator: the build its lane was published from.
//
// A page is a moving pointer (`max-age=0, must-revalidate`), so a browser
// asks for it again on every visit. It went out with nothing to ask about:
// the edge drops the asset layer's `ETag` from every text/html response (it
// rewrites them), so each visit downloaded the whole page again, ~120 KB
// over the wire, 477 KB of it raw, before the browser could find what the
// page loads. Nothing about a page changes between publishes, so the lane's
// build is what it is: one build, one validator, for every page of the lane.
//
// A page asked about with the validator it went out with is answered `304`.
// Only an exact match counts: a lane can be promoted back to an older build,
// and an `If-Modified-Since` later than that build is not proof the copy the
// browser holds is still the one served.
const STAMPS = new WeakMap();

async function laneStamp(env, url) {
  const lane = url.pathname === "/test" || url.pathname.startsWith("/test/") ? "/test" : "";
  try {
    const build = await laneBuild(env, url, lane);
    if (!build) return null;
    if (STAMPS.has(build)) return STAMPS.get(build);
    const id = String(build.commit || build.short || "").slice(0, 12);
    const at = Date.parse(build.built_at || "");
    if (!id && !Number.isFinite(at)) {
      STAMPS.set(build, null);
      return null;
    }
    const when = Number.isFinite(at) ? Math.floor(at / 1000) : null;
    const stamp = {
      etag: `W/"${[lane.slice(1) || "stable", id, when === null ? "" : when.toString(36)].filter(Boolean).join("-")}"`,
      lastModified: when === null ? null : new Date(when * 1000).toUTCString(),
    };
    STAMPS.set(build, stamp);
    return stamp;
  } catch {
    return null;
  }
}

/// Whether the browser's copy is the page this build serves: its
/// `If-None-Match` names the lane's validator (weakly compared, as a GET may
/// be) or, when it sends none, its `If-Modified-Since` is the build's own date.
function unchanged(request, stamp) {
  const tags = request.headers.get("If-None-Match");
  if (tags !== null) {
    const bare = (tag) => tag.trim().replace(/^W\//, "");
    return tags.trim() === "*" || tags.split(",").some((tag) => bare(tag) === bare(stamp.etag));
  }
  const since = request.headers.get("If-Modified-Since");
  return Boolean(since && stamp.lastModified && since.trim() === stamp.lastModified);
}

/// What a page's `Link` header is replaced with before it leaves here.
///
/// Pages writes that header from the `<link rel="preload">` elements in a
/// page's head, and Cloudflare keeps the list from one answer to an address
/// and sends it ahead of the next answer to that address (103 Early Hints),
/// in each of its data centres by itself. The viewer's head names its
/// scripts by the hash of their bytes. After a deploy the list kept is
/// therefore the build before's, until somebody has asked for that address
/// through that data centre again: the first visit to each was sent a list
/// of scripts no page asks for any more, and fetched every one that had
/// changed, ahead of the ones its own page names.
///
/// Measured 2026-12-06 on civvis.ai. Five of the simulator's pages on /test,
/// asked for once each: the list sent ahead named the build before's
/// `app.js`, `app_debugger.js` and `app_setup.js`, 385 KB that a browser
/// with nothing of the site fetches and never runs, a second of a 3 Mbit/s
/// line; asked for again, each list was the page's own. A first visit to
/// /test/three-fronts through that line, its list a build old: the shim in
/// at 1.66 s and the world drawn at 3.5 s, where a visit whose list was the
/// page's own has the shim in by 0.6 s and the world drawn at 2.0 to 2.5 s.
/// What a list that is the page's own buys is the time the page's answer
/// takes after it, 60 to 110 ms the same day. A site with few visitors and
/// a deploy every few hours has more first visits of the first kind.
///
/// So the list stays where the browser reads it with the page's first
/// bytes, in the page, and the header carries one link that is the same in
/// every build and asks nothing of a browser: a connection to the origin it
/// is already talking to. The header is replaced and not dropped so that
/// what Cloudflare has kept is replaced too: it keeps what the latest
/// answer's `Link` header says, and its documentation does not say that an
/// answer without one clears what it kept.
const PAGE_LINK = "</>; rel=preconnect";

/// Serve a file, with the headers a `_headers` file would have carried — that
/// file is ignored once a `_worker.js` exists, so the rules live here instead.
async function asset(request, env, gated, context) {
  let url = new URL(request.url);
  // One of the simulator's pages is the lane's viewer, at an address of its
  // own (`SIMULATOR_PAGES`), or a forward to or from that address.
  const simulator = await simulatorAnswer(request, env, url);
  if (simulator?.moved) {
    const headers = new Headers({
      Location: simulator.moved,
      "Cache-Control": PAGE_CACHE,
    });
    if (gated) headers.set("X-Robots-Tag", "noindex");
    return new Response(null, { status: simulator.status, headers });
  }
  if (simulator?.viewer) {
    url = new URL(simulator.viewer, url);
    request = new Request(url, { method: request.method, headers: request.headers });
  }
  const answer = await pageAnswer(request, env, url);
  // An address whose page has moved forwards to it, query and all (a
  // fragment never reaches a server; the browser carries it across). It is
  // a permanent move, so a search engine drops the old address for the new
  // one, but one a browser asks about again each time: which address a lane
  // serves a page at follows the revision promoted to it, and a promotion
  // can go back as well as forward.
  if (answer?.moved) {
    const headers = new Headers({
      Location: `${answer.moved}${url.search}`,
      "Cache-Control": PAGE_CACHE,
    });
    if (gated) headers.set("X-Robots-Tag", "noindex");
    return new Response(null, { status: 301, headers });
  }
  // A page its lane does not carry is answered as any address with nothing
  // at it is: the 404 page, from an address that never had a file.
  const absent = Boolean(answer?.absent);
  if (absent) {
    url = new URL(NO_SUCH_PAGE, url);
    request = new Request(url, { method: request.method, headers: request.headers });
  }
  const path = url.pathname;
  // Conditional revalidation fast path for known HTML pages and their JSON
  // sidecars: when the client's validator already matches this lane's cached
  // `build.json` stamp, answer 304 directly without paying an
  // `env.ASSETS.fetch` round-trip.
  if (!absent && (request.method === "GET" || request.method === "HEAD") &&
      (request.headers.has("If-None-Match") || request.headers.has("If-Modified-Since"))) {
    const isViewer = VIEWER_ADDRESS.test(path);
    const pageMatch = !isViewer ? PAGE_ADDRESS.exec(path) : null;
    const sidecarMatch = !isViewer && !pageMatch ? PAGE_SIDECAR.exec(path) : null;
    const lane = path === "/test" || path.startsWith("/test/") ? "/test" : "";
    const build = (isViewer || pageMatch || sidecarMatch) ? await laneBuild(env, url, lane) : null;
    const knownPage = isViewer || Boolean(
      pageMatch && Array.isArray(build?.pages) && build.pages.includes(pageMatch[2]),
    );
    const sidecarPage = sidecarMatch ? sidecarMatch[2].replace(/\/$/, "") : null;
    const knownSidecar = Boolean(
      sidecarMatch && build?.page_copies === true &&
      Array.isArray(build?.pages) && build.pages.includes(sidecarPage),
    );
    if (knownPage || knownSidecar) {
      const stamp = await laneStamp(env, url);
      if (stamp && unchanged(request, stamp)) {
        const headers = new Headers({
          "Cache-Control": knownSidecar ? `${PAGE_CACHE}, no-transform` : PAGE_CACHE,
          ETag: stamp.etag,
          "X-Content-Type-Options": "nosniff",
          "Referrer-Policy": "strict-origin-when-cross-origin",
        });
        if (knownPage) headers.set("Link", PAGE_LINK);
        if (stamp.lastModified) headers.set("Last-Modified", stamp.lastModified);
        if (gated) headers.set("X-Robots-Tag", "noindex");
        return new Response(null, { status: 304, headers });
      }
    }
  }
  if (!absent && request.method === "GET" && VIEWER_ADDRESS.test(path) && readsBrotli(request)) {
    context?.waitUntil(readFirstVisit(env, url, VIEWER_ADDRESS.exec(path)[1] || "").catch(() => {}));
  }
  const buildFile = path.endsWith(".js") || path.endsWith(".wasm") || path.includes("/assets/");
  const versionedBuildFile = url.searchParams.has("v") && buildFile;
  // What the lane holds is asked for with the file and not after it: a copy of this
  // Worker that has just started has not read the list yet.
  const holding = versionedBuildFile ? versionHeld(env, url) : null;
  const encoded = await precompressedCopy(request, env, url) || await engineFromItsGzipCopy(request, env, url);
  const response = encoded ? encoded.copy : await env.ASSETS.fetch(request);
  const copy = Boolean(encoded);
  const headers = new Headers(response.headers);

  if (headers.has("Link") && /text\/html/.test(headers.get("Content-Type") || "")) headers.set("Link", PAGE_LINK);
  headers.set("X-Content-Type-Options", "nosniff");
  headers.set("Referrer-Policy", "strict-origin-when-cross-origin");
  if (gated) headers.set("X-Robots-Tag", "noindex");

  if (path.endsWith(".wasm")) {
    // `WebAssembly.instantiateStreaming` refuses anything else.
    headers.set("Content-Type", "application/wasm");
  }
  const held = response.ok || response.status === 304 ? await holding : null;
  if (held === "asked") {
    // publish.sh derives `v` from these exact bytes. They may therefore live
    // in a browser cache indefinitely: changed content always has a new URL.
    // Only the file itself, though, or word that the browser's copy of it is
    // still good (a 304, whose `Cache-Control` the browser puts on the copy
    // it holds). An answer that the file is not here is true of this
    // deployment and not of the address: a browser told to keep a 404 for a
    // year would not ask again when a later deployment has the file.
    //
    // And only when `v` is the version this deployment holds of the file
    // (the note at `VERSION`): an address that names another build's bytes
    // has been answered with this build's, which are not what it names.
    //
    // `private` for a file with a brotli copy that is sent without it. The
    // edge keeps one answer to an address and sends it to whoever asks next,
    // so the first request from something that reads no brotli (a crawler, a
    // script) had every browser after it sent the larger file, for as long
    // as the edge kept it: a first visit's world at 272 KB for 186, app.js
    // packed by the edge itself at 307 KB for 247 (2026-12-25). The other
    // way round costs nothing: from a brotli copy the edge makes what such a
    // request can read.
    const lesser = precompressedPath(path) && !readsBrotli(request);
    headers.set("Cache-Control", `${lesser ? "private" : "public"}, max-age=31536000, immutable`);
  } else if (held === "other") {
    // The file, at a version that is not the one the address names: for
    // this visit, and for no cache (the note at `VERSION`). A 304 too: it
    // says the copy the browser holds is this deployment's file, which is
    // not what the address names, and a `max-age=0` on it would leave that
    // copy in place, and four hours fresh once Cloudflare has rewritten it.
    headers.set("Cache-Control", "no-store");
  } else if (buildFile && (response.status === 404 || response.status === 410)) {
    // No such file: true of this deployment, and not of the address. For
    // some seconds after a deploy the deployment before answers some of a
    // new page's requests, and a file that is new with the build is not
    // there. Said with `max-age=0` that answer reached a browser as four
    // hours: Cloudflare lifts a lower `max-age` to the zone's own on a
    // script, a picture or a `.gz` (2026-12-15: `max-age=14400` on a 404 at
    // a `.js` address), and a browser that keeps "no such file" for four
    // hours goes that long without a script the site has. `no-store` is
    // passed on as it is (the same day, of the branch above), and keeps the
    // answer out of the edge's cache too.
    headers.set("Cache-Control", "no-store");
  } else {
    // HTML and legacy/unversioned URLs are moving pointers. Revalidate them on
    // every visit so an old page or hand-written URL cannot pin a past build.
    headers.set("Cache-Control", PAGE_CACHE);
  }
  if (copy) {
    headers.set("Content-Encoding", encoded.encoding);
    headers.set("Vary", "Accept-Encoding");
    const served = precompressedPath(path) || path;
    if (served.endsWith(".js")) headers.set("Content-Type", "text/javascript; charset=utf-8");
    if (served.endsWith(".json")) headers.set("Content-Type", "application/json");
    if (served.endsWith(".css")) headers.set("Content-Type", "text/css; charset=utf-8");
    if (served.endsWith(".bin")) headers.set("Content-Type", "application/octet-stream");
    if (encoded.sidecar) {
      headers.set("Content-Type", "application/json");
      headers.set("Cache-Control", `${PAGE_CACHE}, no-transform`);
      headers.delete("ETag");
      headers.delete("Last-Modified");
      const stamp = await laneStamp(env, url);
      if (stamp) headers.set("ETag", stamp.etag);
      if (stamp?.lastModified) headers.set("Last-Modified", stamp.lastModified);
    }
    if (encoded.page) {
      headers.set("Content-Type", "text/html; charset=utf-8");
      headers.set("Cache-Control", `${PAGE_CACHE}, no-transform`);
      headers.set("Link", PAGE_LINK);
      // The page's validator is its lane's build, whichever way it is sent. A
      // browser that asked with it has been answered already, above.
      headers.delete("ETag");
      headers.delete("Last-Modified");
      const stamp = await laneStamp(env, url);
      if (stamp) headers.set("ETag", stamp.etag);
      if (stamp?.lastModified) headers.set("Last-Modified", stamp.lastModified);
    }
    // `manual`: these bytes are already encoded, so the runtime must not encode
    // them again or decode them to re-encode at a weaker setting.
    const body = request.method === "HEAD" ? null : response.body;
    if (!body) await response.body?.cancel();
    return new Response(body, { status: response.status, headers, encodeBody: "manual" });
  }
  const page = /text\/html/.test(headers.get("Content-Type") || "");
  if (page && !absent && response.status === 200 && (request.method === "GET" || request.method === "HEAD")) {
    const stamp = await laneStamp(env, url);
    if (stamp) {
      headers.set("ETag", stamp.etag);
      if (stamp.lastModified) headers.set("Last-Modified", stamp.lastModified);
      if (unchanged(request, stamp)) {
        await response.body?.cancel();
        headers.delete("Content-Length");
        headers.delete("Content-Encoding");
        return new Response(null, { status: 304, headers });
      }
    }
  }
  return new Response(response.body, { status: absent ? 404 : response.status, headers });
}

export default {
  async fetch(request, env, context) {
    const url = new URL(request.url);

    // `/` is the stable simulator. `ROOT_REDIRECT` in the Pages environment
    // sends the root somewhere else without a deploy — a **302**, never a 301,
    // because browsers cache a permanent redirect effectively for ever and
    // this pointer exists to be movable. (It once defaulted to the YouTube
    // channel, before the root became the product; the landing page and the
    // viewer's own header still link the channel.)
    if (url.pathname === "/" || url.pathname === "/index.html") {
      const destination = env.ROOT_REDIRECT;
      if (destination && destination !== "off") {
        return new Response(null, {
          status: 302,
          headers: { Location: destination, "Cache-Control": "no-store" },
        });
      }
    }
    // The source, its issues, its releases: forwarded, never named in a page.
    const source = sourceAnswer(url);
    if (source) return source;

    // `/home`, `/download` and the whole `/test` lane need no cases here:
    // every page is a real file in the deployed tree, and Pages resolves the
    // directory indexes on its own. (`/rust` and `/wasm`, the old build
    // channels, were dropped in favour of those real addresses; they fall
    // through to the 404 like any other retired URL.)

    // The home page's report dialog files GitHub issues through here, each
    // lane's page through its own lane's address (`../report` from
    // <lane>/home/), which is how a report says which build it is about.
    const reportLane =
      url.pathname === "/report" ? "" : url.pathname === "/test/report" ? "/test" : null;
    if (reportLane !== null) {
      if (request.method !== "POST") {
        return new Response("POST only", {
          status: 405,
          headers: { Allow: "POST", "Cache-Control": "no-store" },
        });
      }
      return fileReport(request, env, url, reportLane);
    }

    // /beta — the lane's name for its first day — is scrapped. Answered with
    // an explicit 404 rather than left to fall through, because falling
    // through does not do what it looks like it does: for an unknown HTML
    // path Pages serves the root index.html (its single-page-app fallback),
    // which would quietly resurrect the old name as a second copy of the
    // front page. The CI routing gate caught exactly that.
    if (url.pathname === "/beta" || url.pathname.startsWith("/beta/")) {
      return new Response("Not found", {
        status: 404,
        headers: { "Cache-Control": "no-store", "X-Robots-Tag": "noindex" },
      });
    }

    if (!url.pathname.startsWith("/test")) return asset(request, env, false, context);

    // The test lane is open.
    //
    // It was behind a shared password while it was a thing not meant to be
    // found. It is now where anyone watches the next build being judged, so
    // the door is only there if somebody puts it there: set `TEST_PASSWORD`
    // in the Pages environment and it closes again, with no deploy.
    //
    // There is deliberately **no fallback password**. The old one was a
    // literal in this file, in a public repository, which is not a password —
    // it is a speed bump with a published height. Either the environment
    // names a secret or there is no gate, and both of those are honest.
    //
    // What stays either way is `X-Robots-Tag: noindex` on everything under
    // /test: open to anyone following a link is not the same as wanting an
    // unfinished build to be the first search result for the project's name.
    const password = env.TEST_PASSWORD;
    if (!password) return asset(request, env, true, context);

    const expected = await token(password);

    if (sameToken(cookieValue(request, COOKIE), expected)) {
      return asset(request, env, true, context);
    }

    if (request.method === "POST") {
      const form = await request.formData().catch(() => null);
      if (form && form.get("password") === password) {
        return new Response(null, {
          status: 303,
          headers: {
            Location: url.pathname,
            "Set-Cookie":
              `${COOKIE}=${expected}; Path=/test; Max-Age=${WEEK}; ` +
              "HttpOnly; Secure; SameSite=Lax",
            "Cache-Control": "no-store",
          },
        });
      }
      return askForIt(true);
    }

    return askForIt(false);
  },
};
