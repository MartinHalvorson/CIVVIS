#!/usr/bin/env python3
"""A city shows what it sells that the player cannot pay for yet.

    python3 beta/out_of_reach_test.py

The legal orders hold only what the purse covers. The page warned of a rival's
religion and named the Missionary as the answer; in nine of twelve games no
city would sell one at that moment, and nothing said what one costs.
"""

import json
import pathlib
import shutil
import subprocess
import unittest

APP = (pathlib.Path(__file__).resolve().parents[1] / "web" / "assets" / "app.js").read_text(encoding="utf-8")
PAGE = """
const out = [], asked = [], waiting = [];
let state = null, cityScreenId = 40, open = true, drawn = 0, done = false;
const titleCase = text => text[0].toUpperCase() + text.slice(1), turnsWord = n => n === 1 ? "1 turn" : `${n} turns`;
const gameFinished = () => done, cityScreenOpen = () => open, drawCityScreen = () => { drawn += 1; goodsOutOfReach(cityScreenId); };
const fetchJSON = (path, request) => { asked.push([path, JSON.parse(request.body)]); return new Promise((yes, no) => waiting.push({yes, no})); };
const settle = () => new Promise(resolve => setTimeout(resolve, 0));
""" + APP[APP.index("let dearGoods"):APP.index("// A Missionary spreads the religion")]


@unittest.skipUnless(shutil.which("node"), "needs node to run the page's code")
class OutOfReach(unittest.TestCase):
    def play(self, script: str):
        ran = subprocess.run(["node", "-"], input=f"{PAGE}\n(async () => {{ {script}\nconsole.log(JSON.stringify(out)); }})();",
                             capture_output=True, text=True, check=False)
        self.assertEqual(ran.returncode, 0, ran.stderr)
        return json.loads(ran.stdout)

    def test_the_engine_is_asked_once_for_each_new_list_of_orders(self):
        self.assertEqual(self.play("""
            const offers = [{type: "buy", unit: "missionary", currency: "faith", cost: 90}];
            state = {legal_actions: []}; out.push(goodsOutOfReach(40).length); goodsOutOfReach(40);
            out.push(asked.slice()); waiting[0].yes({offers}); await settle();
            out.push(drawn, goodsOutOfReach(40).length, asked.length);
            state = {legal_actions: []}; out.push(goodsOutOfReach(40).length, asked.length);   // the last answer stands meanwhile
            waiting[1].yes({offers}); await settle(); out.push(drawn);                          // and the same one draws nothing
            """), [0, [["/shop", {"city": 40}]], 1, 1, 1, 1, 2, 1])

    def test_an_answer_that_comes_late_is_not_shown(self):
        self.assertEqual(self.play("""
            const offers = [{type: "buy", unit: "scout", currency: "gold", cost: 120}];
            state = {legal_actions: []}; goodsOutOfReach(40); cityScreenId = 41; goodsOutOfReach(41);
            waiting[0].yes({offers}); await settle(); out.push(drawn, goodsOutOfReach(41).length);   // of the city before
            state = {legal_actions: []}; goodsOutOfReach(41); waiting[1].yes({offers}); await settle(); out.push(drawn);   // of the orders before
            open = false; waiting[2].yes({offers}); await settle(); out.push(drawn);                 // the city was closed
            open = true; state = {legal_actions: []}; goodsOutOfReach(41); waiting[3].no(new Error("no such address")); await settle();
            goodsOutOfReach(41); out.push(asked.length);                                             // a server without the answer is not asked again
            done = true; state = {legal_actions: []}; out.push(goodsOutOfReach(41).length, asked.length);
            """), [0, 0, 0, 0, 4, 0, 4])

    def test_what_is_wanting_and_when_it_will_be_there(self):
        self.assertEqual(self.play("""
            state = {me: {faith: 65.4, yields: {faith: 5.3, gold: 80}, gold: 10, gold_per_turn: -3}};
            out.push(wantingWords(90, "faith"), wantingWords(66, "faith"), wantingWords(200, "gold"));
            state.me.gold_per_turn = 1; out.push(wantingWords(500, "gold"));"""),
                         ["25 more Faith, in about 5 turns", "1 more Faith, in about 1 turn", "190 more Gold", "490 more Gold"])


if __name__ == "__main__":
    unittest.main()
