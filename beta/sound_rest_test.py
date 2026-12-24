"""The sound device is open while something sounds and closed a little after, and no sound is lost to it opening."""
import json
import shutil
import subprocess
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MOMENTS = (ROOT / "web/assets/app_moments.js").read_text(encoding="utf-8")
DEBUGGER = (ROOT / "web/assets/app_debugger.js").read_text(encoding="utf-8")
# A browser with a clock that is told the time, and a device that takes
# `opens` ms to open (or waits for `allow`, as before a visitor's first press).
STAGE = """
let clock = 0, due = [], opens = 20, blocked = null;
const performance = {now: () => clock};
const setTimeout = (work, ms) => { due.push({at: clock + ms, work}); return due.length; };
const settle = () => new Promise(done => setImmediate(done));
async function until(time) {
  for (await settle(); ; await settle()) {
    due.sort((a, b) => a.at - b.at);
    if (!due.length || due[0].at > time) break;
    const next = due.shift(); clock = Math.max(clock, next.at); next.work();
  }
  clock = time;
}
const heard = [], said = [], listeners = {};
const param = () => ({value: 0, setValueAtTime() {}, exponentialRampToValueAtTime() {}});
class AudioContext {
  constructor() { this.state = "suspended"; this.destination = {}; said.push([clock, "made"]); this.resume(); }
  get currentTime() { return clock / 1000; }
  createGain() { return {gain: param(), connect: to => to}; }
  createOscillator() { return {frequency: param(), connect: to => to, start: () => { if (this.state === "running") heard.push(clock); }, stop() {}}; }
  resume() {
    if (this.state === "running") return Promise.resolve();
    return this.opening ??= new Promise(done => {
      const open = () => { this.opening = null; if (this.state !== "running") said.push([clock, "open"]); this.state = "running"; done(); };
      if (blocked) blocked.push(open); else setTimeout(open, opens);
    });
  }
  suspend() { this.state = "suspended"; said.push([clock, "closed"]); return Promise.resolve(); }
}
const window = {AudioContext}, localStorage = {getItem: () => null, setItem() {}};
const document = {addEventListener: (kind, work) => { (listeners[kind] ??= []).push(work); }, getElementById: () => null};
let state = {turn: 1}, SPEC = false;
const press = {target: {closest: () => ({})}};
"""


@unittest.skipUnless(shutil.which("node"), "needs node")
class SoundRest(unittest.TestCase):
    def played(self, steps, before=""):
        script = STAGE + MOMENTS.replace('"use strict";', "", 1) + before + \
            "\n(async () => {" + steps + "\nconsole.log(JSON.stringify({heard: [...new Set(heard)], said}));})();"
        done = subprocess.run([shutil.which("node"), "-e", script], capture_output=True, text=True, timeout=60)
        self.assertEqual(done.returncode, 0, done.stderr[-2000:])
        return json.loads(done.stdout)

    def test_the_first_sound_of_a_visit_is_heard(self):
        told = self.played("playSound('click'); await until(100);")
        self.assertEqual(told, {"heard": [20], "said": [[0, "made"], [20, "open"]]})

    def test_a_silent_device_is_closed_and_opens_again_for_the_next_sound(self):
        told = self.played("playSound('click'); await until(5000); playSound('click'); await until(12990);"
                           "playSound('click'); await until(60000); playSound('click'); await until(60100);")
        self.assertEqual(told["heard"], [20, 5000, 12990, 60020])
        self.assertEqual(told["said"], [[0, "made"], [20, "open"], [20990, "closed"], [60020, "open"]])

    def test_a_press_opens_the_device_before_the_click_sounds(self):
        told = self.played("playSound('click'); await until(60000); listeners.pointerdown[0](press); await until(60080);"
                           "listeners.click[0](press); await until(60100);")
        self.assertEqual(told["heard"], [20, 60080])

    def test_a_sound_held_back_by_the_browser_is_not_played_late(self):
        told = self.played("blocked = []; playSound('newTurn'); await until(9000); const held = blocked; blocked = null;"
                           "for (const open of held) open(); await until(9010); playSound('click'); await until(9100);")
        self.assertEqual(told["heard"], [9010])

    def test_sound_turned_off_opens_nothing(self):
        told = self.played("soundEnabled = false; playSound('click'); listeners.click[0](press); listeners.pointerdown[0](press); await until(9000);")
        self.assertEqual(told, {"heard": [], "said": []})

    def test_the_worlds_of_doctor_strange_ring_no_turn(self):
        at = DEBUGGER.index("    const sound = playSound;\n")
        wrapped = DEBUGGER[at:DEBUGGER.index("\n  }\n", at)]
        told = self.played("playSound('newTurn'); await until(500);", "\n{" + wrapped + "}")
        self.assertEqual(told, {"heard": [], "said": []})
        told = self.played("playSound('click'); await until(500);", "\n{" + wrapped + "}")
        self.assertEqual(told["heard"], [20])


if __name__ == "__main__":
    unittest.main()
