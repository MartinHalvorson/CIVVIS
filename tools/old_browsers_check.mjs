// Opens the site in one old or strict browser and says what does not work.
//
//     node tools/old_browsers_check.mjs webkit https://civvis.ai/test/
//
// On 2026-12-26 civvis.ai was a black page in every Safari before 16.4 (one
// expression those cannot read) and in any browser that keeps nothing for a
// site. Every check of the pages ran in this year's browsers with their usual
// settings, so none saw it. Playwright's older container images hold the
// browsers of their day; `.github/workflows/old-browsers-auto-6h.yml` runs this
// in them. It needs the `playwright` package of the image it runs in.
//
// A page fails when one of its scripts fails, when what it is for is not there,
// and, on the front page, when the game does not play on.

import { createRequire } from "node:module";
import { pathToFileURL } from "node:url";

const DESKTOP = { viewport: { width: 1280, height: 800 } };
const PHONE = { viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true };
export const BROWSERS = {
  webkit: { engine: "webkit", as: DESKTOP },
  "webkit-phone": { engine: "webkit", as: PHONE },
  chromium: { engine: "chromium", as: DESKTOP },
  firefox: { engine: "firefox", as: DESKTOP },
  "firefox-keeps-nothing": { engine: "firefox", as: DESKTOP,
    launch: { firefoxUserPrefs: { "network.cookie.cookieBehavior": 2 } } },
};
// What each page must show. `wait` is how long it may take, in seconds.
export const PAGES = [
  { path: "", what: "a game that plays on", wait: 100, ready: (seen) => seen.turn >= 2 },
  { path: "debugger", what: "the debugger's first turn", wait: 60, ready: (seen) => seen.turn >= 1, desktop: true },
  { path: "home/", what: "the rankings", wait: 30, ready: (seen) => seen.ranked > 0 },
];
// The page goes on without it and says so itself.
const EXPECTED = /OffscreenCanvas/;
// How long a page may still take once a script of it has failed.
const AFTER_AN_ERROR = 15;

const unexpected = (error) => !EXPECTED.test(error);

export function faults(page, seen, errors) {
  const said = [...new Set(errors)].filter(unexpected).map((error) => `script error: ${error}`);
  if (seen.status !== 200) said.unshift(`answers ${seen.status}`);
  else if (!page.ready(seen)) said.unshift(`never showed ${page.what}`);
  return said;
}

function look() {
  const turn = (document.body.innerText.match(/Turn\s+(\d+)/i) || [])[1];
  return { turn: Number(turn || 0), ranked: document.querySelectorAll(".fair-elo-name").length };
}

async function open(browser, how, site, page) {
  const context = await browser.newContext(how.as);
  const tab = await context.newPage();
  const errors = [];
  tab.on("pageerror", (error) => errors.push(String(error.message || error).split("\n")[0].slice(0, 200)));
  let seen = { status: 0 };
  try {
    const answer = await tab.goto(site + page.path, { waitUntil: "commit", timeout: 60000 });
    const status = answer.status();
    seen = { status };
    const start = Date.now();
    const patience = () => (errors.some(unexpected) ? Math.min(AFTER_AN_ERROR, page.wait) : page.wait) * 1000;
    while (status === 200 && Date.now() - start < patience() && !page.ready(seen)) {
      await tab.waitForTimeout(1000);
      seen = { status, ...(await tab.evaluate(look)) };
    }
  } catch (error) {
    errors.push(String(error.message || error).split("\n")[0].slice(0, 200));
  }
  await context.close();
  return faults(page, seen, errors);
}

async function main([name, site = "https://civvis.ai/test/"]) {
  const how = BROWSERS[name];
  if (!how) throw new Error(`name one of ${Object.keys(BROWSERS).join(", ")}`);
  const playwright = createRequire(process.cwd() + "/")("playwright");
  const browser = await playwright[how.engine].launch(how.launch);
  let wrong = 0;
  console.log(`**${name} ${browser.version()}** on ${site}\n`);
  for (const page of PAGES) {
    if (page.desktop && how.as === PHONE) continue;
    let said = await open(browser, how, site, page);
    // The site may have been changing under it: what fails is opened once more.
    if (said.length) said = await open(browser, how, site, page);
    wrong += said.length;
    console.log(`- \`/${page.path}\`: ${said.length ? said.join("; ") : "in order"}`);
  }
  await browser.close();
  process.exitCode = wrong ? 1 : 0;
}

if (import.meta.url === pathToFileURL(process.argv[1] || "").href) await main(process.argv.slice(2));
