"""Pause, then restart the spectator while an older frame is on its way."""

from pathlib import Path
import shutil
import subprocess
import unittest


ASSETS = Path(__file__).resolve().parents[1] / "web" / "assets"


@unittest.skipUnless(shutil.which("node"), "needs Node to exercise the page")
class SpectatorPause(unittest.TestCase):
    def test_an_old_frame_cannot_undo_the_viewers_pause(self):
        app = (ASSETS / "app.js").read_text(encoding="utf-8")
        setup = (ASSETS / "app_setup.js").read_text(encoding="utf-8")

        def between(text, first, last):
            start = text.index(first)
            return text[start:text.index(last, start)]

        # Run the page's requests and the pause part of render. Control the
        # order of replies and draws, without a server, timer races or a DOM.
        code = "\n".join([
            between(app, "// ---------------------------------------------------------------- net", "// Viewer-side performance"),
            between(app, "function toggleSpecPause()", "setInterval(reportSpecStatus"),
            between(app, "async function setPace(opts)", "function scheduleSpec"),
            "function render(st) {",
            between(app, "  const newWorld = !state || st.seed", "  const viewChanged"),
            between(app, "  const sameWorld = state && state.seed", "\n"),
            "state = st;",
            between(app, "  if (SPEC && st.paused !== undefined", "  syncLiveClock(st, newWorld)"),
            "}",
            between(setup, "async function startNewSimulation(", "  const supervised = !!(state"),
            "return payload.paused; }",
            r"""
const assert = require('node:assert/strict');
const SPEC = true, newSimulationBusy = false;
const noop = () => {}, syncLiveClockRun = noop, paintLiveClock = noop;
const updateSpecPauseButtons = noop, reportSpecStatus = noop, cancelFinaleCountdown = noop;
const TURN_SEEK = {step: null}, stopTurnSeek = () => false, rewound = false;
const readSetting = () => 'ai_sim', gameFinished = s => s.finished, newSimulationPayload = () => ({});
let specPaused = false, state = {seed: 1, turn: 6, paused: false};
const requests = [];
function fetch(url, opts) {
    return new Promise((resolve, reject) => requests.push({url, opts, reject,
        answer: st => resolve({ok: true, json: async () => st})}));
}
function request(path) {
    const req = requests.shift();
    assert.equal(req.url, path);
    return req;
}
const drawn = () => new Promise(resolve => setImmediate(resolve));
(async () => {
    const ready = fetchJSON('/state');
    request('/state').answer({...state});
    const queued = await ready;
    const inFlight = fetchJSON('/state'), old = request('/state');
    toggleSpecPause();
    const pause = request('/pace');
    assert.deepEqual(JSON.parse(pause.opts.body), {paused:true});
    render(queued);
    assert.equal(specPaused, true, 'a queued frame undid Pause');
    const during = fetchJSON('/state'), beforeAck = request('/state');
    pause.answer({...state, paused:true});
    await drawn();
    for (const [poll, reply] of [[inFlight, old], [during, beforeAck]]) {
        reply.answer({seed:1, turn:7, paused:false});
        render(await poll);
        assert.equal(state.turn, 7, 'the map must still advance');
        assert.equal(await startNewSimulation(), true, 'restart lost the pause');
    }
    // Resume must also survive a late answer about the old speed.
    const speed = setPace({ms:1000}), slow = request('/pace');
    toggleSpecPause();
    request('/pace').answer({...state, paused:false});
    await drawn();
    slow.answer({...state, paused:true});
    await speed;
    assert.equal(await startNewSimulation(), false, 'old speed reply undid Resume');
    // Two presses can have their replies drawn in the opposite order.
    toggleSpecPause();
    const first = request('/pace');
    toggleSpecPause();
    request('/pace').answer({...state, paused:false});
    await drawn();
    first.answer({...state, turn:6, paused:true});
    await drawn();
    assert.equal(specPaused, false, 'an earlier pause beat a later resume');
    // A failed press must not lock the viewer out of later server changes.
    toggleSpecPause();
    request('/pace').reject(new Error('offline'));
    await drawn();
    const recovery = fetchJSON('/state');
    request('/state').answer({...state, paused:false});
    render(await recovery);
    assert.equal(specPaused, false);
    // A fresh read can still report a change from another window.
    const fresh = fetchJSON('/state');
    request('/state').answer({...state, paused:true});
    render(await fresh);
    assert.equal(specPaused, true);
    state.finished = true;
    assert.equal(await startNewSimulation(), false, 'a held result starts a running game');
    assert.equal(requests.length, 0);
    console.log("all replies checked");
})().catch(err => { console.error(err); process.exit(1); });
""",
        ])
        run = subprocess.run(["node", "-"], input=code, capture_output=True, text=True, timeout=15)
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertEqual(run.stdout.strip(), "all replies checked")


if __name__ == "__main__":
    unittest.main()
