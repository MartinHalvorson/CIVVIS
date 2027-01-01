#!/usr/bin/env python3
"""The simulator's page on a phone opens on the map, and a finger can work it.

    python3 beta/phone_page_test.py

Operator, 2026-12-22: "sometimes civvis.ai runs on a phone. rank your 10 best
ideas for helping optimize performance for a phone. with limited screen real
estate, maybe we want to sometimes hide some menus?" The page as it was, in
Chrome at a phone's sizes that day:

  * upright (390 by 844), the standings and the victory tracker covered the
    top 340 pixels, and the build tag half of the map's own buttons;
  * on its side (844 by 390) the deck opened beside them and the map had
    624 by 180 of the screen, a third of it;
  * of the hundred controls in sight, none was 44 pixels both ways;
  * the map was drawn at three pixels to a point.

Now `html.phone-stage` (web/index.html, "a phone opens on the map") puts the
panels away behind a bar of buttons, and `renderedDpr` draws at two. This
holds that, two ways: the rules that decide it are cut out of the page and run
in node on stand-ins, and the page is drawn in Chrome at three phones' sizes
from a world of the live site (`first_frame_test.py` stages it, with no
engine) and worked with touches.
"""

from __future__ import annotations

import json
import pathlib
import shutil
import subprocess
import sys
import time
import unittest

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import first_frame_test as first_frame  # noqa: E402

WEB = HERE.parent / "web"
NODE = shutil.which("node")

#: The least a finger hits reliably, in CSS pixels, less a rounding.
FINGER = 43.5


def text(path: str) -> str:
    return (WEB / path).read_text(encoding="utf-8").replace("\r\n", "\n")


def cut(source: str, begin: str, end: str) -> str:
    start = source.index(begin)
    return source[start:source.index(end, start) + len(end)]


def in_node(script: str):
    ran = subprocess.run([NODE, "-"], input=script, text=True, capture_output=True, check=False)
    if ran.returncode:
        raise AssertionError(ran.stderr[-2000:])
    return json.loads(ran.stdout)


@unittest.skipUnless(NODE, "needs node to run the page's own rules")
class WhatIsAPhone(unittest.TestCase):
    def head(self, short, long, coarse=True, framed=False, mode=None, query=""):
        rule = cut(text("index.html"), "      let phone = false;\n",
                   'classList.toggle("phone-stage", window.CIVVIS_PHONE_STAGE);\n')
        return in_node(
            f"const screen = {{width: {short}, height: {long}}}, classes = [];\n"
            f"const window = {{CIVVIS_PAGE_MODE: {json.dumps(mode)}}}; window.parent = {'{}' if framed else 'window'};\n"
            f"const query = new URLSearchParams({json.dumps(query)});\n"
            f"const matchMedia = asked => ({{matches: asked === '(pointer: coarse)' && {json.dumps(coarse)}}});\n"
            "const document = {documentElement: {classList: {toggle: (name, on) => on && classes.push(name)}}};\n"
            "{\n" + rule + "}\nconsole.log(JSON.stringify(classes));")

    def test_a_phone_is_one_either_way_up(self):
        for screen in ((390, 844), (844, 390), (320, 568), (440, 956)):
            self.assertEqual(self.head(*screen), ["phone", "phone-stage"], screen)

    def test_a_desk_and_a_tablet_are_not(self):
        self.assertEqual(self.head(1440, 900, coarse=False), [])
        self.assertEqual(self.head(390, 844, coarse=False), [], "a mouse is not a finger")
        self.assertEqual(self.head(820, 1180), [], "a tablet has the room")

    def test_pages_that_arrange_themselves_keep_their_arrangement(self):
        for other in ({"mode": "play"}, {"mode": "fronts"}, {"framed": True}, {"query": "display=dedicated"}):
            box = ["phone-box"] if other.get("mode") == "play" else []
            self.assertEqual(self.head(390, 844, **other), [*box, "phone"], other)
        self.assertEqual(self.head(390, 844, mode="watch"), ["phone", "phone-stage"])

    def test_the_debugger_s_box_is_one_only_on_a_phone_and_not_in_a_frame(self):
        for mode in ("play", "strange", "worldsend"):
            self.assertEqual(self.head(390, 844, mode=mode), ["phone-box", "phone"], mode)
            self.assertEqual(self.head(1440, 900, coarse=False, mode=mode), [], mode)
            self.assertEqual(self.head(390, 844, mode=mode, framed=True), ["phone"], mode)


@unittest.skipUnless(NODE, "needs node to run the page's own rules")
class HowSharplyItDraws(unittest.TestCase):
    def ratio(self, phone, display, stored=None, height=844):
        rules = cut(text("assets/app.js"), "const RENDER_RESOLUTION_KEY = ", "\nlet DPR = renderedDpr();")
        remember = cut(text("assets/app.js"), "function rememberRenderResolution(", "\n}\n") + \
            cut(text("assets/app.js"), "function restoreRenderResolution(", "\n}\n")
        return in_node(
            f"const window = {{CIVVIS_PHONE: {json.dumps(phone)}, devicePixelRatio: {display}}}, MAPH = {height};\n"
            f"const localStorage = {{getItem: () => {json.dumps(stored)}, setItem() {{}}}}, select = {{}};\n"
            "const document = {getElementById: () => select}, syncPerformancePresetSelect = () => {};\n"
            + rules + "\n" + remember +
            "restoreRenderResolution();\nconsole.log(JSON.stringify([renderedDpr(), select.value]));")

    def test_a_phone_draws_two_pixels_to_a_point(self):
        self.assertEqual(self.ratio(True, 3), [2, "2x"])
        self.assertEqual(self.ratio(True, 4), [2, "2x"])
        self.assertEqual(self.ratio(True, 1.5), [1.5, "2x"], "never more than the screen has")

    def test_a_resolution_picked_there_is_kept(self):
        self.assertEqual(self.ratio(True, 3, stored="native"), [3, "native"])
        self.assertEqual(self.ratio(True, 3, stored="480", height=480), [1, "480"])

    def test_a_desk_draws_as_it_did(self):
        self.assertEqual(self.ratio(False, 2)[0], 2)
        self.assertEqual(self.ratio(False, 3)[0], 3)


#: What a finger would find: every control on top where its middle is.
CONTROLS_JS = """[...document.querySelectorAll('button, a, select, input, summary')].flatMap(control => {
  const box = control.getBoundingClientRect(), style = getComputedStyle(control);
  if (!box.width || !box.height || style.visibility === 'hidden' || style.pointerEvents === 'none') return [];
  const top = document.elementFromPoint(box.x + box.width / 2, box.y + box.height / 2);
  if (!top || !(control.contains(top) || top.contains(control))) return [];
  return [[control.id || control.className || control.tagName, box.width, box.height]];
})"""

BOX_JS = """(() => {
  const box = selector => {
    const at = document.querySelector(selector).getBoundingClientRect();
    return at.width && at.height ? [at.left, at.top, at.right, at.bottom].map(Math.round) : null;
  };
  return {map: box('#map'), strip: box('#phonebar'), bar: box('#zoomctl-main'), tag: box('#buildmark'),
          players: box('#playerhud'), victory: box('#victoryhud'), minimap: box('.minimap-frame'),
          deck: document.body.classList.contains('sidebar-hidden') ? null : box('#side'),
          pressed: [...document.querySelectorAll('.phone-button[aria-expanded="true"]')].map(b => b.dataset.phoneSheet),
          drawn: document.getElementById('map').width, says: document.getElementById('phone-standing').innerText,
          wide: document.documentElement.scrollWidth, tall: document.documentElement.scrollHeight};
})()"""

#: Each row of the standings: its civ's name, the room it has, whether it is cut.
NAMES_JS = """[...document.querySelectorAll('#playerhud [data-hud-col=civ][data-hud-action=capital]')]
  .filter(cell => cell.offsetWidth).map(cell => {
    const name = cell.querySelector('.diplomacy-civ');
    const strategy = cell.querySelector('.civ-strategy-name');
    return {name: name.textContent.trim(), wide: cell.clientWidth, cut: name.scrollWidth > name.clientWidth + 1,
            strategy: strategy?.textContent || "", strategyCut: !!strategy && strategy.scrollWidth > strategy.clientWidth + 1};
  })"""

#: The same table with Byzantium in it, in type as wide as a phone may have:
#: the live game may hold no long name, and a desk's own type is narrower.
#: The page fits a name again when the name changes, not when the type does, so
#: it is asked to: a live game whose first civ was Byzantium already kept the
#: size fitted to the desk's type, and `main` was red on it (2026-12-24).
WIDE_JS = """(async () => {
  const before = state, wide = document.createElement('style');
  const settle = () => new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)));
  wide.textContent = '#playerhud :is(.diplomacy-civ, .civ-strategy-name) { font-family: Verdana, "DejaVu Sans", sans-serif !important; }';
  document.head.append(wide);
  render({...state, players: state.players.map((player, seat) => seat ? player : {
    ...player, civ: 'Byzantium', player_username: null, ai_agent: 'moonshot', ai_username: 'MoonshotFactory'
  })});
  scheduleResponsiveType(document.getElementById('playerhud'));
  await settle();
  const rows = %s;
  wide.remove();
  render(before);
  scheduleResponsiveType(document.getElementById('playerhud'));
  await settle();
  return rows;
})()""" % NAMES_JS

#: The world ends, won by the first of its civs, and what the result card shows of it.
END_JS = """(async () => {
  const before = state, majors = state.players.filter(player => !player.is_minor && !player.is_barbarian);
  render({...state, winner: majors[0].id, winners: [majors[0].id], victory_type: 'science', paused: true, supervised: false});
  await new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)));
  const box = part => { const at = part.getBoundingClientRect(); return [at.left, at.top, at.right, at.bottom].map(Math.round); };
  const card = document.getElementById('winner'), table = card.querySelector('.final-standings');
  const closest = shows(card.querySelector('thead .final-closest'), table);
  // The longest a road's name and its turns come to, beside a score of four
  // digits, a long civilization, and a typeface as wide as any phone's.
  const face = document.documentElement.style;
  face.setProperty('--font-ui', 'Verdana, "DejaVu Sans", sans-serif');
  table.querySelector('tbody .final-jersey').textContent = 'Gran Colombia';
  const written = [...table.querySelectorAll('tbody tr')].map((row, at) => {
    const words = row.querySelector('td.final-closest'), score = row.lastElementChild, range = document.createRange();
    words.textContent = ['Domination -113', 'Diplomatic -213'][at % 2];
    score.querySelector('b').textContent = '1096';
    range.selectNodeContents(words);
    return [range, score];
  });
  // The room between the two, on this phone and, upright, on each narrower: a card
  // leaves its table 274 pixels of 320, 312 of 360, 327 of 375 and 340 of 390.
  const whole = Object.fromEntries([...(innerWidth > 760 ? [] : [274, 312, 327, 340]), table.clientWidth].filter(room => room <= table.clientWidth).map(room => {
    table.style.width = `${room}px`;
    return [room, Math.min(...written.map(([range, score]) =>
      Math.round(score.getBoundingClientRect().left - range.getBoundingClientRect().right)))];
  }));
  table.style.removeProperty('width');
  face.removeProperty('--font-ui');
  // A long game's figures run to five digits, and scroll the table at every size.
  for (const figure of table.querySelectorAll('.final-stat b')) figure.textContent = '12345';
  const rows = [...table.querySelectorAll('tbody tr')], heads = [...table.querySelectorAll('thead th')];
  function shows(part, whole, past = 0) { const at = box(part), over = box(whole); return part.offsetWidth > 0 && at[0] >= over[0] && at[2] <= over[2] + past; }
  const out = {civs: majors.length, card: box(card), map: box(document.getElementById('maparea')), scrolls: card.scrollHeight > card.clientHeight,
    down: table.scrollHeight - table.clientHeight, across: table.scrollWidth - table.clientWidth, closest, whole};
  // The same at either end of the table's own scroll.
  // (The held score stands a pixel past the edge, so nothing shows beside it.)
  out.ends = [0, 9999].map(to => { table.scrollLeft = to;
    return {score: heads.at(-1).textContent === 'Score' && rows.every(row => shows(row.lastElementChild, table, 1)),
            civ: rows.every(row => shows(row.querySelector('.final-jersey'), table)),
            player: rows.every(row => [...row.querySelectorAll('.final-player, .final-name')].filter(name => name.offsetWidth).length === 1)}; });
  render(before);
  return {...out, gone: !card.offsetWidth};
})()"""

#: The turn box with the standings pulled down to 106 px, the Debugger's one row.
TURN_BOX_JS = """(() => {
  document.getElementById('maparea').style.setProperty('--player-hud-height', '106px');
  const plate = document.querySelector('#playerhud .victory-turn');
  const ends = selector => { const at = plate.querySelector(selector).getBoundingClientRect(); return [at.top, at.bottom]; };
  return {room: plate.clientHeight, lists: plate.scrollHeight, age: ends('.turn-era'), turn: ends('.turn-count')};
})()"""


class OnAPhone(first_frame.Drawn):
    """One phone: the page is opened on it once and worked by touch. No engine
    is behind it, so it stands still, and each test leaves it as it was."""

    phone: tuple[int, int] | None = None

    @classmethod
    def setUpClass(cls):
        if cls.phone is None:
            raise unittest.SkipTest("the tests are in the classes made from this one")
        super().setUpClass()
        cls.wide, cls.tall = cls.phone
        dev = cls.visits.dev
        dev.call("Emulation.setDeviceMetricsOverride", {
            "width": cls.wide, "height": cls.tall, "deviceScaleFactor": 3, "mobile": True,
            "screenWidth": cls.wide, "screenHeight": cls.tall})
        dev.call("Emulation.setTouchEmulationEnabled", {"enabled": True, "maxTouchPoints": 5})
        cls.addClassCleanup(dev.call, "Emulation.clearDeviceMetricsOverride")
        cls.addClassCleanup(dev.call, "Emulation.setTouchEmulationEnabled", {"enabled": False})
        seen = cls.visits.visit()
        if not (seen["handed"] and seen["drawn"]):
            raise unittest.SkipTest("the page drew nothing from the live lane's world")
        cls.before = dev.evaluate(BOX_JS)

    def tap(self, selector):
        dev = self.visits.dev
        x, y = dev.evaluate(f"(() => {{ const at = document.querySelector({json.dumps(selector)}).getBoundingClientRect();"
                            " return [at.x + at.width / 2, at.y + at.height / 2]; })()")
        dev.call("Input.dispatchTouchEvent", {"type": "touchStart", "touchPoints": [{"x": x, "y": y}]})
        dev.call("Input.dispatchTouchEvent", {"type": "touchEnd", "touchPoints": []})
        time.sleep(0.5)  # the panel's rise is .18 s
        return dev.evaluate(BOX_JS)

    def test_the_map_has_the_screen_and_a_finger_can_work_it(self):
        page = self.before
        self.assertEqual(page["map"], [0, 0, self.wide, self.tall])
        self.assertEqual(page["drawn"], self.wide * 2, "drawn at two pixels to a point")
        self.assertEqual([page[name] for name in ("players", "victory", "minimap", "deck", "tag")], [None] * 5)
        self.assertEqual((page["wide"], page["tall"]), (self.wide, self.tall), "nothing hangs off the screen")
        self.assertRegex(page["says"].replace("\n", " "), r"^Turn \d+ / \d+ \S.*(%|leads)")
        controls = self.visits.dev.evaluate(CONTROLS_JS)
        self.assertGreaterEqual(len(controls), 7, controls)
        small = [one for one in controls if min(one[1], one[2]) < FINGER]
        self.assertEqual(small, [], "controls a finger misses")

    def test_it_says_what_the_page_is_until_a_finger_moves_the_map(self):
        # The left panel says it, and a phone opens with that panel closed.
        # Until 2026-12-25 nothing on the screen named the site or the game.
        name = """(() => {
          const one = document.getElementById('phone-name'), style = getComputedStyle(one);
          if (!one.offsetWidth || style.visibility === 'hidden') return null;
          const lines = [...one.children].filter(line => line.offsetWidth), words = document.createRange();
          const at = lines.map(line => { words.selectNodeContents(line); return words.getBoundingClientRect(); });
          // The link's tap target extends below the last line of type.
          const bottom = lines.at(-1).getBoundingClientRect().bottom;
          return {box: [Math.min(...at.map(line => line.left)), at[0].top, Math.max(...at.map(line => line.right)), bottom].map(Math.round),
            says: lines.map(line => line.textContent)};
        })()"""
        dev = self.visits.dev
        said = dev.evaluate(name)
        panel = dev.evaluate("[document.querySelector('#side h1').textContent, ...[...document.querySelectorAll('#side .tagline > span')].map(line => line.textContent)]")
        self.assertEqual(said["says"], panel[:len(said["says"])], "the left panel's own words")
        self.assertEqual(len(said["says"]), 4 if self.tall > 700 else 3)
        left, top, right, bottom = said["box"]
        self.assertTrue(0 <= left < right <= self.wide, said)
        self.assertGreaterEqual(top, self.before["strip"][3], "under the strip")
        self.assertLess(bottom, 170, "on the sky, not down the map")
        if len(said["says"]) == 4:
            # The map takes taps through the title, except on the GitHub link.
            target = dev.evaluate("""(() => {
              const link = document.querySelector('#phone-name a'), words = document.createRange();
              words.selectNodeContents(link);
              const at = words.getBoundingClientRect(), box = link.getBoundingClientRect();
              const hit = document.elementFromPoint(at.x + at.width / 2, at.y + at.height / 2);
              return {href: hit.href, size: Math.min(box.width, box.height)};
            })()""")
            self.assertEqual(target["href"], "https://civvis.ai/github")
            self.assertGreaterEqual(target["size"], FINGER)
        # The menu says it in its own place, and the name is back behind it.
        self.tap("#paneltoggle")
        self.assertIsNone(dev.evaluate(name))
        self.tap("#paneltoggle")
        self.assertEqual(dev.evaluate(name), said)
        # A finger goes through it to the map, and it does not come back.
        self.assertEqual(dev.evaluate(f"document.elementFromPoint({(left + right) // 2}, {(top + bottom) // 2}).id"), "map")
        self.tap("#phone-name")
        self.assertIsNone(dev.evaluate(name))

    def test_the_menu_is_closed_before_the_page_s_scripts_arrive(self):
        # Closing it is app.js's work, and on a slow line the menu lay over the
        # whole screen until that had come. The page is read here without them.
        seen = self.visits.dev.evaluate("""(async () => {
          const page = await (await fetch('/')).text(), frame = document.createElement('iframe');
          frame.style.cssText = `position:fixed;inset:0;width:${innerWidth}px;height:${innerHeight}px;border:0`;
          frame.srcdoc = page.replace(/<script[^>]*(src|data-lazy-script)=[^]*?<[/]script>/g, '');
          await new Promise(done => { frame.onload = done; document.body.append(frame); });
          const inside = frame.contentDocument, deck = inside.getElementById('side'), style = frame.contentWindow.getComputedStyle(deck);
          const out = {phone: frame.contentWindow.CIVVIS_PHONE, program: typeof frame.contentWindow.togglePanel, open: style.opacity !== '0'};
          frame.remove();
          return out;
        })()""")
        self.assertEqual(seen, {"phone": True, "program": "undefined", "open": False})

    def test_under_the_debugger_s_box_the_map_ends_where_the_screen_does(self):
        # The page does not scroll. Until 2026-12-25 the map area was a whole
        # screen tall under the box, and the bar at its foot was off a phone.
        style = cut(text("assets/app_debugger.js"), "const DEBUG_BAR_STYLE = `", "\n  #debugbar {")
        rules = style.split("`", 1)[1].rsplit("\n", 1)[0]
        ends = self.visits.dev.evaluate("""(() => {
          const page = document.documentElement, box = document.createElement('style');
          box.textContent = %s;
          // A page of the debugger's is not the simulator's own on a phone.
          document.head.append(box); page.classList.replace('phone-stage', 'dbg-docked'); page.style.setProperty('--dbg-top', '180px');
          const at = document.getElementById('maparea').getBoundingClientRect();
          box.remove(); page.classList.replace('dbg-docked', 'phone-stage'); page.style.removeProperty('--dbg-top');
          return [at.top, at.bottom].map(Math.round);
        })()""" % json.dumps(rules))
        self.assertEqual(ends, [180, self.tall])

    def test_each_panel_rises_alone_and_is_put_away_by_its_own_button(self):
        for name in ("players", "victory", "minimap"):
            button = f'.phone-button[data-phone-sheet="{name}"]'
            up = self.tap(button)
            self.assertEqual(up["pressed"], [name])
            self.assertEqual([other for other in ("players", "victory", "minimap") if up[other]], [name])
            left, top, right, bottom = up[name]
            self.assertTrue(0 <= left < right <= self.wide, up)
            self.assertGreaterEqual(top, up["strip"][3], "under the strip")
            self.assertTrue(bottom <= up["bar"][1] or left >= up["bar"][2], f"clear of the bar: {up}")
            self.assertEqual((up["map"], up["bar"]), (self.before["map"], self.before["bar"]), "and moves nothing")
        # The last one goes by the button that brought it.
        self.assertEqual(self.tap(button), self.before)

    def test_a_civ_s_window_takes_the_standings_place_and_can_be_closed(self):
        # Until 2026-12-25 it opened behind the standings, and its own button
        # did not take it away.
        window = """(() => {
          const one = document.querySelector('.dossier-window');
          if (!one) return null;
          const at = one.getBoundingClientRect(), close = one.querySelector('.overlay-close').getBoundingClientRect();
          return {box: [at.left, at.top, at.right, at.bottom].map(Math.round), close: Math.min(close.width, close.height),
            seen: one.contains(document.elementFromPoint(at.x + at.width / 2, at.y + at.height / 2)),
            says: one.querySelector('.dossier-ability')?.innerText.length || 0};
        })()"""
        dev = self.visits.dev
        self.tap('.phone-button[data-phone-sheet="players"]')
        up = self.tap('#playerhud [data-hud-action="dossier"][data-hud-col="win"]')
        one = dev.evaluate(window)
        self.assertEqual((up["players"], up["map"]), (None, self.before["map"]))
        left, top, right, bottom = one["box"]
        self.assertTrue(0 <= left < right <= self.wide and up["strip"][3] <= top < bottom, one)
        self.assertTrue(bottom <= up["bar"][1] or left >= up["bar"][2], f"clear of the bar: {one} {up}")
        self.assertTrue(one["seen"], one)
        self.assertGreaterEqual(one["close"], FINGER)
        self.assertGreater(one["says"], 20, "what the civilization can do")
        # Its words are for a player; what the audit adds to them is left out.
        audit = dev.evaluate("Object.keys(RULES.civs).filter(civ => /\\bmodelled\\b|[; ]is$|_/.test(fdAbility(civ).text))")
        self.assertLessEqual(set(audit), {"Inca"}, "the Inca's whole line is the audit's, until it is written again")
        self.assertEqual(self.tap(".dossier-window .overlay-close"), self.before)
        self.assertIsNone(dev.evaluate(window), "its own button takes it away")
        # And the bar's buttons do too.
        self.tap('.phone-button[data-phone-sheet="players"]')
        self.tap('#playerhud [data-hud-action="dossier"][data-hud-col="win"]')
        self.assertEqual(self.tap('.phone-button[data-phone-sheet="minimap"]')["pressed"], ["minimap"])
        self.assertIsNone(dev.evaluate(window))
        self.assertEqual(self.tap('.phone-button[data-phone-sheet="minimap"]'), self.before)

    def test_the_standings_name_their_civs(self):
        button = '.phone-button[data-phone-sheet="players"]'
        self.assertEqual(self.tap(button)["pressed"], ["players"])
        rows = self.visits.dev.evaluate(NAMES_JS)
        self.assertGreaterEqual(len(rows), 2, rows)
        # Nine letters is Byzantium; a longer one may end in an ellipsis.
        self.assertEqual([row for row in rows if row["cut"] and len(row["name"]) <= 9], [], "names cut short")
        self.assertEqual([row for row in rows if row["wide"] < 60], [], "no room for a name")
        self.assertEqual(self.tap(button), self.before)

    def test_byzantium_is_named_in_full_whatever_game_is_live(self):
        button = '.phone-button[data-phone-sheet="players"]'
        self.assertEqual(self.tap(button)["pressed"], ["players"])
        rows = [row for row in self.visits.dev.evaluate(WIDE_JS) if row["name"] == "Byzantium"]
        self.assertEqual(self.tap(button), self.before)
        self.assertGreaterEqual(len(rows), 1)
        self.assertEqual([row for row in rows if row["cut"]], [], "names cut short")
        if self.wide < self.tall:
            self.assertIn("MoonshotFactory", [row["strategy"] for row in rows])
            self.assertFalse(any(row["strategyCut"] for row in rows), rows)

    def test_the_result_names_every_player_beside_their_score(self):
        # The score, which the rows are ordered by, was the last of fifteen
        # columns and off the screen; on its side the card's top was too.
        end = self.visits.dev.evaluate(END_JS)
        self.assertGreaterEqual(end["civs"], 2)
        self.assertGreater(end["across"], 0, f"wide enough to scroll: {end}")
        self.assertEqual(end["ends"], [{"score": True, "civ": True, "player": True}] * 2, end)
        if self.wide >= 390:
            self.assertTrue(end["closest"], f"the closest victory's heading is cut: {end}")
        # Until 2026-12-25 the held score covered the end of "Diplomatic -13",
        # which read "Diplomatic -1".
        self.assertGreaterEqual(min(end["whole"].values()), 0, f"a closest victory is cut by the score: {end}")
        self.assertGreaterEqual(end["card"][1], end["map"][1], "the card starts on the screen")
        self.assertLessEqual(end["card"][3], end["map"][3], "and ends on it")
        self.assertLessEqual(end["down"], 1, "one thing to scroll down, not two")
        self.assertTrue(end["gone"], "and goes with the result")

    def test_the_deck_lies_between_the_bars_and_shares_the_ground(self):
        self.tap('.phone-button[data-phone-sheet="players"]')
        up = self.tap("#paneltoggle")
        self.assertIsNone(up["players"], "the standings make way for the deck")
        self.assertGreaterEqual(up["deck"][1], up["strip"][3])
        self.assertLessEqual(up["deck"][3], up["bar"][1])
        self.assertEqual((up["map"], up["bar"]), (self.before["map"], self.before["bar"]))
        self.assertIsNone(self.tap("#paneltoggle")["deck"])


class Upright(OnAPhone):
    phone = (390, 844)


class OnItsSide(OnAPhone):
    phone = (844, 390)


class TheSmallest(OnAPhone):
    phone = (320, 568)


class AShortTurnBox(first_frame.Drawn):
    """The standings can be shorter than what the turn box beside them lists:
    the AI Debugger's one row, or a panel pulled short. The turn's numeral
    stood on top of the age there, at every width."""

    def test_the_age_stands_clear_of_the_turn(self):
        dev = self.visits.dev
        dev.call("Emulation.setDeviceMetricsOverride",
                 {"width": 1280, "height": 800, "deviceScaleFactor": 1, "mobile": False})
        self.addCleanup(dev.call, "Emulation.clearDeviceMetricsOverride")
        seen = self.visits.visit()
        if not (seen["handed"] and seen["drawn"]):
            raise unittest.SkipTest("the page drew nothing from the live lane's world")
        box = dev.evaluate(TURN_BOX_JS)
        self.assertLess(box["room"], box["lists"], f"the box is shorter than its list: {box}")
        self.assertGreaterEqual(box["age"][1] - box["age"][0], 14, f"the age keeps its line: {box}")
        self.assertLessEqual(box["age"][1], box["turn"][0] + 1, f"and the turn starts under it: {box}")


def tearDownModule():
    first_frame.tearDownModule()


if __name__ == "__main__":
    unittest.main()
