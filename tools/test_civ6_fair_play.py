"""A CIVVIS seat in Civilization VI plays by the rules.

Operator 2026-12-13, of the ELO Leaderboard's rows that say "(none)" on the
Scale of Cheating: "very our strategies don't cheat and play by the rules".
What that rests on, held here so a later change cannot quietly undo it:

* A CIVVIS seat is a Human slot that the control mod plays from the game's
  user interface, which can read what the seat's player may see and ask the
  game for a move (`UI.Request...`, `...Manager.Request...`); the game's own
  rules accept or refuse each one. Only a gameplay script can change the
  game, and the mod as written runs none.
* The installer can add three, and no fourth. The observer says whose fog the
  screen draws while a person waits (a picture, no game state). The handicap
  gives a seat the AI bonuses Civilization VI gives its own AI, only in a
  game that asked for them by name (`--agent-cheat-level`,
  `--firaxis-cheat-level`), and such a seat is a starred row of its own on
  the scoreboard (`beta/elo_page.py`, `side`). The turn script opens and ends
  the turns of the computer rivals the engine plays in a Single Player game
  (`tools/civ6_solo.py`), and declares a war its agent asked for once the game
  has said that war may be declared. Those rivals keep the bonuses the chosen
  difficulty gives every computer player and get nothing else; their games are
  never filed as results of ours.
* Nothing else the mod ships gives a seat anything: no gold, unit, boost,
  sight, movement or healing. One exception, for saves of version 18 and older
  (#13132): a Spy that Civ VI's own AI still holds there, which would stop the
  game, is replaced by a new one, one for one, with no more than it had learned.
* The live seat's AI plans on what its civilization can see, not on the
  whole board (`AdvancedAi::enable_live_bridge_universe`).

The simulator's own self-play keeps the same rule about sight. Every roster
agent is built to plan on what its civilization can see (`through_fog` and
`ScriptedSeat` in `src/strategies.rs`), so an Elo table (`strategy_elo`)
seats nothing that reads the whole board; the Rust tests hold the behaviour
(`every_seat_at_a_table_plans_through_fog`), and the last test here holds the
one place a row is built.
"""
import re
import sys
import tempfile
import unittest
from pathlib import Path
from xml.etree import ElementTree

ROOT = Path(__file__).resolve().parent.parent
if str(ROOT / "tools") not in sys.path:
    sys.path.insert(0, str(ROOT / "tools"))

import civ6_hotseat as hotseat
from civ6_control import install
from test_civ6_hotseat import game_args

MOD = ROOT / "tools" / "civ6_control" / "mod"

#: Calls that change the game outright rather than ask it for a move: what a
#: scenario or a cheat script uses to hand a player something.
GIVES = re.compile(
    r"\b(?:AttachModifier\w*|InitUnit\w*|ChangeGoldBalance|ChangeFaithBalance|GrantYield\w*"
    r"|SetResearchProgress|ChangeCurrentResearchProgress|SetCulturalProgress|ChangeCurrentCulturalProgress"
    r"|TriggerBoost|SetTech|SetCivic|SetResearchingTech|FinishProgress|ChangePopulation|ChangeLoyalty"
    r"|SetDamage|ChangeDamage|ChangeExperience|RestoreMovement|ChangeMovesRemaining"
    r"|SetRevealed|RevealAllPlots|ChangeVisibilityCount|SetOwner|ChangeDiplomaticFavor"
    r"|ChangeResourceAmount|ChangeEnvoy\w*|GrantGreatPerson\w*)\s*\(")
#: Any call that sets, changes or makes something, for the two gameplay scripts.
CHANGES = re.compile(r"[\w.]+[.:](?:Set|Change|Init|Create|Kill|Attach|Grant|Reveal|Restore|Finish|Trigger)\w*(?=\()")


def code(path: Path) -> str:
    """A Lua file without its comments."""
    return "\n".join(re.sub(r"--.*", "", line) for line in path.read_text(encoding="utf-8").splitlines())


def shipped() -> list[Path]:
    return sorted(path for path in MOD.glob("*.lua") if not path.name.endswith("_test.lua"))


class FairPlay(unittest.TestCase):
    def test_only_the_handicap_script_gives_a_seat_anything(self):
        scripts = shipped()
        self.assertIn(MOD / "CivvisControlAgent.lua", scripts, "the mod's scripts moved")
        giving = {path.name: sorted(set(match.rstrip("( ") for match in GIVES.findall(code(path))))
                  for path in scripts}
        giving = {name: calls for name, calls in giving.items() if calls}
        # One for one, and only in an old save: see the next-to-last rule above and
        # test_the_gameplay_scripts_change_only_what_they_say.
        self.assertEqual(giving.pop("CivvisSolo.lua"), ["ChangeExperience", "InitUnit"])
        self.assertEqual(list(giving), ["CivvisHotseatHandicap.lua"],
                         "a script of the control mod changes the game outright: a CIVVIS seat may only "
                         "ask the game for a move, as a person's clicks do")
        self.assertEqual(giving["CivvisHotseatHandicap.lua"], ["AttachModifierByID", "InitUnitValidAdjacentHex"])

    def test_the_agent_asks_the_game_for_its_moves(self):
        agent = code(MOD / "CivvisControlAgent.lua")
        self.assertGreater(len(re.findall(r"\bRequest\w*\(", agent)), 50)
        self.assertIn("PlayersVisibility[pid]", agent)

    def test_the_agent_exports_no_private_rival_state(self):
        # Civ VI's UI shows foreign tech/civic totals and age icons, never
        # individual foreign tech/civic names, numeric foreign Era Score,
        # foreign-to-foreign trade routes, or fogged rival food/production/unit
        # counts (WorldRankings.lua:55,1104; ActionPanel_Expansion1.lua:45;
        # TradeOverview.lua:70,157-160; DiplomacyRibbon.lua:519-540;
        # ReportScreen.lua:206-241).
        agent = code(MOD / "CivvisControlAgent.lua")
        record = re.search(r"rivals\[#rivals \+ 1\] = \{(.*?)\n\t\t\t\};", agent, re.S)
        self.assertIsNotNone(record, "rival export record moved")
        body = record.group(1)
        for hidden in ("tech_names", "civic_names", "era_score", "trade_routes"):
            self.assertNotRegex(body, rf"\b{hidden}\s*=",
                                f"rivals[] exports private rival field {hidden}")
        self.assertNotIn("GetPlayerCurrentScore(otherId)", agent)
        pub = re.search(
            r"local function publicEmpireStats\(subject, suzerainCounts\)(.*?)\n\tend\n",
            agent,
            re.S,
        )
        self.assertIsNotNone(pub, "publicEmpireStats moved")
        pub_body = pub.group(1)
        self.assertIn("local isOwn = (pid ~= nil and subjectId >= 0 and subjectId == pid);", pub_body)
        self.assertIn("food = isOwn and -1 or nil, production = isOwn and -1 or nil,", pub_body)
        self.assertIn("unit_count = isOwn and -1 or nil, military_unit_count = isOwn and -1 or nil,", pub_body)
        self.assertIn("local roster = isOwn and try(function()", pub_body)
        # The Gathering Storm TopPanel.lua:405-422 and CityBannerManager.lua:509-524
        # restrict the inventory to its owner. The Lua test also counts API calls.
        for field in ("nuclear_devices", "thermonuclear_devices"):
            self.assertIn(f"{field} = isOwn and -1 or nil,", pub_body)
            self.assertNotRegex(body, rf"\b{field}\s*=")
        self.assertRegex(pub_body, r"if isOwn then\s+local weapons = try\(function\(\) return subject:GetWMDs\(\)")

    def test_the_mod_as_written_runs_no_gameplay_script(self):
        tree = ElementTree.parse(MOD / "CivvisControl.modinfo")
        self.assertEqual(tree.findall(".//AddGameplayScripts"), [])
        source = Path(install.__file__).read_text(encoding="utf-8")
        self.assertEqual(re.findall(r'<AddGameplayScripts id="(\w+)"', source),
                         ["CivvisHotseatObserverScript", "CivvisHotseatHandicapScript", "CivvisSoloTurns"],
                         "the installer adds a gameplay script this test has not read")

    def test_the_gameplay_scripts_change_only_what_they_say(self):
        self.assertEqual(sorted(set(CHANGES.findall(code(MOD / "CivvisHotseatObserver.lua")))),
                         ["PlayerManager.SetLocalObserverTo"])
        self.assertEqual(sorted(set(CHANGES.findall(code(MOD / "CivvisHotseatHandicap.lua")))),
                         ["UnitManager.InitUnitValidAdjacentHex", "player:AttachModifierByID", "player:SetProperty"])
        turns = code(MOD / "CivvisSolo.lua")
        # Moves are only ever taken away, at the end of the seat's turn. For friends and
        # allies see test_rivals_become_friends_only_as_a_person_could.
        self.assertEqual(sorted(set(CHANGES.findall(turns))),
                         ["PlayerManager.SetLocalObserverTo", "PlayerManager.SetLocalPlayerAndObserver", "UnitManager.FinishMoves",
                          "UnitManager.InitUnit", "UnitManager.Kill", "diplomacy:SetHasAllied", "diplomacy:SetHasDeclaredFriendship", "own:ChangeExperience", "own:SetPromotion",
                          "player:SetProperty", "unit:SetProperty"])
        # A rival's Spy that Civ VI's own AI still holds in an old save is replaced by a new
        # one on its tile, one for one, with no more than it had learned.
        self.assertEqual(re.findall(r"UnitManager\.(?:Kill|InitUnit)\([^\n]*\);", turns),
                         ["UnitManager.Kill(unit, false);", 'UnitManager.InitUnit(player:GetID(), "UNIT_SPY", x, y);'])
        self.assertEqual(re.findall(r"own:(?:Set|Change)\w*\([^\n]*?\);", turns),
                         ["own:SetPromotion(index);", "own:ChangeExperience(points - own:GetExperiencePoints());"])
        # Save only the rival's plan, the Dedications it wants for an era, which of its Spies
        # are free of Civ VI's own AI, and the named Merchant's assignment. No bonuses,
        # resources, visibility or game rules belong in the handoff. Civ VI itself takes the
        # Dedications, as many as it allows any player. The record of the Spies is wiped when
        # Civ VI gets them after the engine has stopped.
        self.assertIn('local WISH, names = "CivvisSoloWish1", nil;', turns)
        self.assertIn('local SPIES_FREE = "CivvisSoloSpies1";', turns)
        self.assertEqual(re.findall(r"player:SetProperty\(([^)]*)\)", turns),
                         ['WISH, new', 'SPIES_FREE, (fresh and turn - JOURNEYS - 1 or first or turn', 'SPIES_FREE, ""', '"CivvisRivalsMemory1", plan .. "|" .. plan .. "|0|0"'])
        self.assertEqual(re.findall(r"unit:SetProperty\(([^)]*)\)", turns),
                         ['"CivvisCorporation1", job'])
        self.assertIn('if not info or info.UnitType ~= "UNIT_GREAT_MERCHANT" then return; end '
                      'local gp = unit:GetGreatPerson(); local job = gp and open.corporations[gp:GetIndividual()]; '
                      'if job then unit:SetProperty("CivvisCorporation1", job); end', " ".join(turns.split()))
        self.assertEqual(re.findall(r"PlayerManager\.SetLocalObserverTo\(([^)]*)\)", turns), ["open.person"])

    def test_a_rival_declares_only_a_war_the_game_allows(self):
        turns = code(MOD / "CivvisSolo.lua")
        self.assertEqual(turns.count("DeclareWarOn("), 2, "the question and the declaration")
        # Check the same target and cause the game will receive. The bare
        # target check can reject a legal Formal War after denouncement.
        self.assertIn("local target = order.Target;", turns)
        self.assertIn("if war ~= nil and diplomacy:CanDeclareWarOn(target, war, true) == true then "
                      "diplomacy:DeclareWarOn(target, war, true); end", " ".join(turns.split()))

    def test_a_rival_makes_a_deal_alone_only_with_a_rival_whose_engine_agreed(self):
        # ACCEPTED settles a deal whatever the other side says, so it answers the mailbox
        # alone; what a rival wants from the person is PROPOSED, for them to answer.
        mark = code(MOD / "CivvisSoloMark.lua")
        self.assertEqual(re.findall(r"DealProposalAction\.(\w+), ([\w.]+)", mark),
                         [("REJECTED", "seat"), ("ACCEPTED", "deal.seat"), ("PROPOSED", "seat"),
                          # Asks what a rival thinks of the person's own waiting offer; it settles nothing.
                          ("INSPECT", "me")])
        # Never one meant for the person: `trade` alone settles, and only what `nextAsk` hands it.
        self.assertEqual(mark.count("nextAsk("), 2, "its definition and `trade`")
        self.assertIn("local ask = nextAsk(open);", mark)
        self.assertIn('if ask.kind == "ACCEPTED" and ask.to ~= person() and (X.CivvisSoloSeats or listed)[ask.to] then', mark)
        self.assertIn("deal:IsValid() == true and X.CivvisSoloTerms(from, to, items) ~= nil", mark)
        seat = code(MOD / "CivvisSoloSeat.lua")
        self.assertIn('if offer and offer.items then CivvisSolo.say(to, "ACCEPTED", offer.items); end', seat)
        self.assertEqual(seat.count('CivvisSolo.say(to, "ACCEPTED"'), 1)
        self.assertIn('return type(open) == "table" and open.person or Game.GetLocalPlayer();', mark)

    def test_a_rival_does_to_another_only_what_the_game_allows(self):
        # `SendAction` carries out what it is given, so the shipped screen's own question
        # comes first.
        seat = code(MOD / "CivvisSoloSeat.lua")
        self.assertEqual(seat.count("SendAction("), 1)
        asked = seat.index("local valid, why = Players[CivvisSolo.seat]:GetDiplomacy():IsDiplomaticActionValid(choice, to, true)")
        refused = seat.index("if valid ~= true then", asked)
        self.assertRegex(seat[refused:seat.index("SendAction(")],
                         r"return false;\s+end\s+local function send\(\)\s+CivvisSolo\.shipped\.DiplomacyManager\.$")
        self.assertEqual(re.findall(r'CivvisSolo\.act\((?:to|\w+), (?:kind|"\w+"), "(\w+)"\)', seat),
                         ["DIPLOACTION_DENOUNCE", "DIPLOACTION_DIPLOMATIC_DELEGATION",
                          "DIPLOACTION_RESIDENT_EMBASSY"])
        # Delegations and embassies sent via SendAction go only to another CIVVIS
        # rival, never bypassing the human player's accept/refuse screen.
        self.assertIn('if kind == "DIPLOMATIC_DELEGATION" and to ~= CivvisSolo.person() and CivvisSolo.fellow(to) then', seat)
        self.assertIn('if kind == "RESIDENT_EMBASSY" and to ~= CivvisSolo.person() and CivvisSolo.fellow(to) then', seat)

    def test_rivals_become_friends_only_as_a_person_could(self):
        # The other engine has said yes, and the game offers it (an alliance takes a
        # friendship and Civil Service on both sides); nobody asks the person this way.
        seat = code(MOD / "CivvisSoloSeat.lua")
        pact = seat[seat.index("function CivvisSolo.pact("):seat.index("function CivvisSolo.court(")]
        order = [pact.index(step) for step in (
            "or not word.from[CivvisSolo.seat] then", 'return false, "pact_not_welcome";',
            'IsDiplomaticActionValid("DIPLOACTION_" .. action, to, true) ~= true then', "return false;",
            'OnStart = "CivvisSoloPact"')]
        self.assertEqual(order, sorted(order))
        self.assertEqual(seat.count('"CivvisSoloPact"'), 1)
        turns = code(MOD / "CivvisSolo.lua")
        made = turns[turns.index("GameEvents.CivvisSoloPact.Add("):]
        self.assertLess(made.index("diplomacy:IsAtWarWith(order.Target) then return; end"), made.index("SetHas"))
        agent = code(MOD / "CivvisControlAgent.lua")
        asked = seat[seat.index("function CivvisSolo.befriend("):seat.index("DiplomacyManager = CivvisSolo.over(")]
        self.assertLess(asked.index('IsDiplomaticActionValid("DIPLOACTION_DECLARE_FRIENDSHIP", to, true) ~= true'),
                        asked.index('CivvisSolo.say(to, "DECLARE_FRIEND");'), "the person answers it themselves")
        self.assertNotIn("CivvisSoloPact", asked)
        self.assertIn('(kind == "friendship" or kind == "alliance") and cfg.SoloSeat == true '
                      "and CivvisSolo ~= nil and CivvisSolo.fellow(subject) then", agent)

    def test_a_game_that_asks_for_no_bonus_installs_nothing_that_gives_one(self):
        tables = {
            "a single player's game": lambda path: {},
            "a hot seat table": lambda path: hotseat.hotseat_config(game_args(players=2), path, path / "orders.sqlite"),
            "a table against Deity": lambda path: hotseat.hotseat_config(
                game_args(players=4, civvis_seats=2, difficulty="DIFFICULTY_DEITY"), path, path / "orders.sqlite"),
            "a level of none": lambda path: hotseat.hotseat_config(
                game_args(players=2, agent_cheat_level=[0]), path, path / "orders.sqlite"),
            "a quick playtest game at Deity": lambda path: hotseat.manual_lobby_config(
                game_args(front_lobby=True, quick_game=True, quick_difficulty="DIFFICULTY_DEITY",
                          manual_lobby=True),
                path, path / "orders.sqlite"),
        }
        for name, config in tables.items():
            with self.subTest(name), tempfile.TemporaryDirectory() as temp:
                path = Path(temp)
                install._write_mod(path, config(path))
                self.assertFalse((path / "CivvisHotseatHandicap.lua").exists())
                self.assertFalse((path / "CivvisHotseatHandicap.sql").exists())
                modinfo = (path / "CivvisControl.modinfo").read_text(encoding="utf-8")
                self.assertNotIn("CivvisHotseatHandicap", modinfo)
                scripts = [entry.text for entry in
                           ElementTree.fromstring(modinfo).findall("./InGameActions/AddGameplayScripts/File")]
                self.assertIn(scripts, ([], ["CivvisHotseatObserver.lua"]))

    def test_a_seat_given_bonuses_is_recorded_as_one(self):
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp)
            config = hotseat.hotseat_config(game_args(players=2, agent_cheat_level=[4]), path, path / "orders.sqlite")
            self.assertEqual(config["HotseatAgentCheatLevels"], {"1": 4})
            install._write_mod(path, config)
            self.assertTrue((path / "CivvisHotseatHandicap.lua").is_file())

    def test_the_live_seat_plans_on_what_it_can_see(self):
        flags = (ROOT / "src" / "ai" / "advanced" / "treatment_flags.rs").read_text(encoding="utf-8")
        body = re.search(r"pub fn enable_live_bridge_universe\(&mut self\) \{\n(.*?)\n    \}\n", flags, re.S)
        self.assertIsNotNone(body, "enable_live_bridge_universe moved")
        self.assertIn("self.observed_player = true;", body.group(1),
                      "the live Civilization VI seat no longer plans on a fog-redacted board")
        self.assertIn("self.enable_live_bridge_universe();",
                      re.search(r"pub fn enable_live_bridge\(&mut self\) \{\n(.*?)\n    \}\n", flags, re.S).group(1))

    def test_every_roster_agent_is_built_to_plan_on_what_it_can_see(self):
        roster = (ROOT / "src" / "strategies.rs").read_text(encoding="utf-8")
        helper = re.search(r"fn through_fog\(mut ai: AdvancedAi\) -> AdvancedAi \{\n(.*?)\n\}\n", roster, re.S)
        self.assertIsNotNone(helper, "through_fog moved")
        self.assertIn("Ai::set_fog_honest(&mut ai, true);", helper.group(1))
        seated = re.search(r"fn seated\(mut ai: AdvancedAi\) -> AdvancedAi \{\n(.*?)\n\}\n", roster, re.S)
        self.assertIsNotNone(seated, "seated moved")
        self.assertEqual([line.strip() for line in seated.group(1).splitlines()], ["ai.enable_tournament_ballots();", "through_fog(ai)"],
                         "a planner is seated some other way; say how it reads the board")
        build = re.search(r"    pub fn build\(&self\) -> Box<dyn Ai \+ Send> \{\n(.*?)\n    \}\n", roster, re.S)
        self.assertIsNotNone(build, "PlayerStrategy::build moved")
        made = re.findall(r"Box::new\((.*?)\)\s*[,\n]", build.group(1))
        self.assertEqual(made, ["ScriptedSeat::new(BasicAi::new())", "through_fog(AdvancedAi::legacy())", "ai"],
                         "check how this roster row reads the board")
        # The table and the Workshop both call Named::planner, which seats
        # the agent through fog. Neither route should change it afterwards.
        self.assertRegex(build.group(1), r"let ai = named\s*\.planner\(\)\s*\.unwrap_or_else\([^;]+\);\s*Box::new\(ai\)")
        workshop = re.search(r"pub fn planner_named\([^\n]+\{\n(.*?)\n\}\n", roster, re.S)
        self.assertIsNotNone(workshop, "planner_named moved")
        self.assertIn("Ok((named.planner()?, named.written()))", workshop.group(1))
        planner = re.search(r"    fn planner\(&self\) -> Result<AdvancedAi, String> \{\n(.*?)\n    \}\n", roster, re.S)
        self.assertIsNotNone(planner, "Named::planner moved")
        self.assertIn("Ok(seated(ai))", planner.group(1))
        seat = (ROOT / "src" / "ai" / "player" / "scripted.rs").read_text(encoding="utf-8")
        self.assertIn("fog_honest: true,", seat, "the scripted player is no longer seated through fog")
        elo = (ROOT / "src" / "bin" / "strategy_elo.rs").read_text(encoding="utf-8")
        self.assertIn('"fog_honest": fog_honest,', elo, "an Elo table no longer says how its seats read the board")
        self.assertIn("game.set_fog_memory(fog_honest);", elo)

    def test_congress_ballot_never_peeks_uncast_reviews_or_rival_session_favor(self):
        agent = code(MOD / "CivvisControlAgent.lua")
        vote = re.search(
            r"local function voteWorldCongress\(pid, ballotTurn\)(.*?)\n\t\tend\n",
            agent,
            re.S,
        )
        self.assertIsNotNone(vote, "voteWorldCongress moved")
        vote_body = vote.group(1)
        self.assertNotIn("GetReview", vote_body,
                         "World Congress ballot reads GetReview before resolution")
        self.assertNotIn("Players[otherID]:GetFavor()", vote_body,
                         "World Congress ballot reads rival post-vote Favor during voting")
        for removed in ("CivvisWcJoinCast", "CivvisDvCastSoFar", "CivvisDvPredict",
                        "CivvisDvJoinWinner", "CivvisWcJoinPlurality"):
            self.assertNotIn(removed, agent)
        policy = (ROOT / "deploy" / "live-policy.txt").read_text(encoding="utf-8")
        for removed in ("CIVVIS_DV_JOIN_WINNER", "CIVVIS_DV_JOIN_CAST", "CIVVIS_DV_CLAIM_CAST",
                        "CIVVIS_WC_JOIN_CAST", "CIVVIS_WC_CARRY_TIE", "CIVVIS_WC_CARRY_OFFERED",
                        "CIVVIS_WC_MILITARY_EDGE"):
            self.assertNotIn(removed, policy)

    def test_congress_helpers_and_exports_read_no_hidden_rival_slots_civics_or_fog_cities(self):
        agent = code(MOD / "CivvisControlAgent.lua")
        heritage = re.search(
            r"CivvisHeritageTourismByType = function\(player, viewer\)(.*?)\nend\n",
            agent,
            re.S,
        )
        self.assertIsNotNone(heritage, "CivvisHeritageTourismByType moved")
        h_body = heritage.group(1)
        self.assertIn("diplo:HasMet(target)", h_body)
        self.assertIn("diplo:IsAtWarWith(target)", h_body)
        self.assertIn("DealManager.GetPossibleDealItems(target, viewer, kind)", h_body)

        religion = re.search(
            r"CivvisReligionMajorityCounts = function\(viewer\)(.*?)\nend\n",
            agent,
            re.S,
        )
        self.assertIsNotNone(religion, "CivvisReligionMajorityCounts moved")
        r_body = religion.group(1)
        self.assertIn("sight:IsVisible(x, y) == true", r_body)
        self.assertIn("CivvisK.rememberedCities(viewer)", r_body)

        self.assertNotIn("other:GetCulture():HasCivic(", agent)
        self.assertNotIn("minor:GetCulture():HasCivic(", agent)

        # Last-seen fog memory runs on every seat by default, not only SoloSeat.
        self.assertIn(
            'if (kind == "tiles" or kind == "state") and CivvisK.lastSighting ~= nil then\n'
            '\t\tpayload, remember = CivvisK.lastSighting(kind, payload);',
            agent,
        )
        self.assertNotIn('if cfg.SoloSeat == true and (kind == "tiles" or kind == "state")', agent)

        # Hotseat seats play independently by default unless team protections are explicitly enabled.
        cfg = hotseat.hotseat_config(game_args(players=4, civvis_seats=2), Path("/tmp/run"), Path("/tmp/run/o.sqlite"))
        for key in ("HotseatSeatsNeverWar", "HotseatFellowSeats", "HotseatSpiesSpareSeats",
                    "HotseatSparesSeatFaith", "HotseatBuysSeatFaith"):
            self.assertIs(cfg[key], False)


if __name__ == "__main__":
    unittest.main()
