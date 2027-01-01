// THE ENGINE'S THREAD, STARTED BY THE PAGE'S FIRST LINES
//
// beta/cache_bust.py writes this into the head of a published viewer, ahead of
// every other script but the one that minds the browser's store. It starts the thread
// the engine runs in, and on a first visit has it ask for the first part of
// the engine there and then.
//
// Until 2027-01-01 the shim started it. So the engine was asked for when the
// page was in, and then the shim, and then a thread was up: 0.14 s after the page on a fast
// computer and line, 0.19 s on the site, and the line was idle for most of it.
// A thread's start is work for the computer and not for the page, which goes on meanwhile.
// Measured on civvis.ai that day, first visits in pairs, turn 2: 608 ms -> 500, and with the
// whole browser four times slower 1,694 -> 1,486.
//
// (The page asking for the file itself, for the thread to find in the browser's cache,
// was sooner still on a fast computer, and no sooner at all on a slow one: the
// file is 9 MB once unpacked, and was unpacked twice.)
//
// The thread then waits for its text, `worker.js`, which the shim has and sends it
// (`THREAD_FIRST` in beta/shim.js). What was asked for is the shim's to use or not: it
// decides what this visit's engine is made of, and worker.js gives up what it
// does not want (`ahead`).
{
  // The address of the first part (beta/engine_halves.mjs), which cache_bust.py
  // writes over the `null` where the build has one.
  const FIRST_PART = null;
  const begin = (first) => {
    const ahead = self.civvisAhead = {};
    if (first) {
      const stop = new AbortController();
      Object.assign(ahead, { url: first, at: performance.now(), stop, response: fetch(first, { signal: stop.signal, priority: "low" }) });
      ahead.response.catch(() => {}); // worker.js hears of it when it comes to it
    }
    self.onmessage = ({ data }) => {
      ahead.script = data.script;
      (0, eval)(data.text); // and that sets the `onmessage` the next ones are for
    };
  };
  // As `ENGINE_PARTS` in beta/shim.js has it of the front page: a browser that holds no engine of
  // this site's, and a world of the build's to open on.
  const firstVisit = () => {
    const held = (key) => localStorage.getItem(key);
    return FIRST_PART && /^(?:\/test)?\/(?:index\.html)?$/.test(location.pathname) && !/[?&](?:game|mode)\b/.test(location.search) &&
      typeof DecompressionStream === "function" && !held("civvis-engine-seen") && !held("civvis-engine-parts");
  };
  // A page in a page may be half of a split, which has no engine (`PANE`).
  if (window.parent === window) {
    try {
      const first = firstVisit() ? new URL(FIRST_PART, location.href).href : null;
      window.civvisThread = new Worker(URL.createObjectURL(new Blob([`(${begin})(${JSON.stringify(first)})`], { type: "text/javascript" })));
    } catch (_) {} // the shim starts one
  }
}
