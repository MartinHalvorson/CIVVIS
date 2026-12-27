#!/usr/bin/env python3
"""The lane gene lists (`deploy/lane-force-on/<lane>.txt`, `tools/lane_force.py`).

Two halves. The reader: what a lane adds on top of a run's own list, what it
leaves out and why, and what the decider is asked. The shipped files: every
tag a registered gene the live bridge can force, one tag a line, one version
of a gene family, so an unknown or retired tag fails here and never a launch.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import stat
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import genes  # noqa: E402
import lane_force  # noqa: E402

REPO = HERE.parent

#: A `civvis_orders` that refuses one gene by name, as the real one does, and
#: takes every other; it writes the words it was given beside itself.
REFUSING_DECIDER = """#!/usr/bin/env python3
import json, sys
from pathlib import Path
Path(sys.argv[0]).with_suffix(".asked").open("a").write(json.dumps(sys.argv[1:]) + "\\n")
if "not-in-this-build" in sys.argv:
    sys.stderr.write('civvis-orders: unknown --with treatment "not-in-this-build"; this binary can '
                     'force: recon-replacement\\n')
    sys.exit(2)
"""


def done(returncode: int = 0, stderr: str = "") -> argparse.Namespace:
    return argparse.Namespace(returncode=returncode, stderr=stderr, stdout="")


class ReaderTest(unittest.TestCase):
    def test_one_tag_a_line_with_notes(self):
        text = ("# a header\n\ncampus-through-expansion  # why\n  research-tier-premium\n"
                "campus-through-expansion\nfirst-pad-in-the-forge,launch-pad-holds-its-queue\n")
        self.assertEqual(lane_force.parse(text),
                         ["campus-through-expansion", "research-tier-premium",
                          "first-pad-in-the-forge", "launch-pad-holds-its-queue"])

    def test_a_lane_without_a_file_adds_nothing(self):
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            self.assertEqual(lane_force.read("science", directory), [])
            self.assertEqual(lane_force.lane_files(directory), {})
            self.assertEqual(lane_force.lane_files(directory / "absent"), {})
            (directory / "science.txt").write_text("research-tier-premium\n")
            (directory / "culture.txt").write_text("# nothing yet\n")
            self.assertEqual(list(lane_force.lane_files(directory)), ["culture", "science"])
            self.assertEqual(lane_force.read("science", directory), ["research-tier-premium"])
            self.assertEqual(lane_force.read("culture", directory), [])
            self.assertEqual(lane_force.lane_file("religious", directory),
                             directory / "religious.txt")

    def test_the_host_switch(self):
        self.assertIsNone(lane_force.switched_off({}))
        self.assertIsNone(lane_force.switched_off({}, ""))
        self.assertIsNone(lane_force.switched_off({"CIVVIS_LANE_FORCE": "1"}))
        for value in ("0", "off", "OFF", "false", "no"):
            self.assertEqual(lane_force.switched_off({"CIVVIS_LANE_FORCE": value}),
                             f"CIVVIS_LANE_FORCE={value} in the environment")
        # The policy file, re-read every game, needs no restart of the host...
        self.assertEqual(lane_force.switched_off({}, "0"),
                         "CIVVIS_LANE_FORCE=0 in the host policy file")
        # ...and the environment, when it says anything, wins over it.
        self.assertIsNone(lane_force.switched_off({"CIVVIS_LANE_FORCE": "1"}, "0"))
        self.assertIsNotNone(lane_force.switched_off({"CIVVIS_LANE_FORCE": "0"}, "1"))

    def test_a_version_tag_names_its_family(self):
        self.assertEqual(lane_force.family("campus-before-the-army-2"), "campus-before-the-army")
        self.assertEqual(lane_force.family("research-building-catchup-3"), "research-building-catchup")
        self.assertEqual(lane_force.family("campus-before-the-army"), "campus-before-the-army")
        self.assertEqual(lane_force.family("debug-timescale-1"), "debug-timescale-1")


class AdditionsTest(unittest.TestCase):
    def test_added_after_the_runs_own_never_instead(self):
        added, notes = lane_force.additions(["b", "a", "c"], ["a", "x"])
        self.assertEqual(added, ["b", "c"], "a tag the run forces already is not added again")
        self.assertEqual(notes, [], "and needs no note: it plays either way")

    def test_a_without_and_the_screen_gene_win(self):
        added, notes = lane_force.additions(["a", "b", "c"], [], ["b"], screen_gene="c")
        self.assertEqual(added, ["a"])
        self.assertEqual(notes, ["b: the run's --without names it", "c: it is this run's screen gene"])
        self.assertEqual(lane_force.additions(["a", "b", "c"], [], [], screen_gene="c,a")[0], ["b"])

    def test_science_embassy_extends_the_legacy_host_arm(self):
        base = "embassy-finds-the-capital"
        extension = "embassy-finds-the-capital-2"
        science = lane_force.read("science")
        self.assertIn(extension, science)
        for lane in ("culture", "domination", "religious", "diplomatic", "score"):
            self.assertNotIn(extension, lane_force.read(lane))
        self.assertEqual(lane_force.additions([extension], [base]), ([extension], []))
        self.assertEqual(lane_force.additions([extension], [extension]), ([], []))
        self.assertEqual(lane_force.additions([extension], [base, extension]), ([], []))
        self.assertEqual(lane_force.additions([extension], [base, base + "-3"])[0], [])
        self.assertEqual(lane_force.additions([extension], [base + "-3", base])[0], [])
        self.assertEqual(lane_force.additions([extension], [], [extension])[0], [])
        self.assertEqual(lane_force.additions([extension], [], [base])[0], [])
        self.assertEqual(lane_force.additions([extension], [base], screen_gene=base)[0], [])
        self.assertEqual(lane_force.additions([extension], [base], screen_gene=extension)[0], [])

    def test_nearby_concerts_reach_only_the_culture_seat(self):
        tag = "band-plays-the-stage-at-hand"
        deploy = REPO / "deploy"
        host = lane_force.parse((deploy / "live-force-on.txt").read_text(encoding="utf-8"))
        hotseat = lane_force.parse((deploy / "hotseat-force-on.txt").read_text(encoding="utf-8"))
        for base in (host, host + hotseat):
            self.assertNotIn(tag, base)
            lanes = {lane for lane in lane_force.lane_files()
                     if tag in lane_force.additions(lane_force.read(lane), base)[0]}
            self.assertEqual(lanes, {"culture"})
            culture = lane_force.read("culture")
            for skip in ({"without": [tag]}, {"screen_gene": tag}):
                self.assertNotIn(tag, lane_force.additions(culture, base, **skip)[0])

    def test_one_version_of_a_family(self):
        # The run's own version wins; so does the first version the file lists.
        added, notes = lane_force.additions(
            ["campus-before-the-army-2", "research-building-catchup-3", "research-building-catchup"],
            ["campus-before-the-army-3"])
        self.assertEqual(added, ["research-building-catchup-3"])
        self.assertEqual(notes, ["campus-before-the-army-2: the run already plays campus-before-the-army-3",
                                 "research-building-catchup: the run already plays "
                                 "research-building-catchup-3"])


class ArmedTest(unittest.TestCase):
    def test_the_decider_is_asked_with_the_whole_list(self):
        asked = []

        def run(command, **kwargs):
            asked.append(command)
            self.assertEqual(kwargs.get("stdin"), subprocess.DEVNULL)
            return done()
        kept, notes = lane_force.armed(Path("/bin/civvis_orders"), ["a"], ["w"], ["b", "c"], run)
        self.assertEqual((kept, notes), (["b", "c"], []))
        self.assertEqual(len(asked), 1)
        self.assertEqual(asked[0][0], "/bin/civvis_orders")
        self.assertEqual(asked[0][1], "--mirror")
        self.assertEqual(asked[0][3:], ["--with", "a", "--with", "b", "--with", "c", "--without", "w"])
        self.assertFalse(Path(asked[0][2]).exists(), "the empty board is gone afterwards")

    def test_a_lane_tag_it_refuses_is_dropped_and_it_is_asked_again(self):
        answers = [done(2, 'civvis-orders: unknown --with treatment "c"; this binary can force: a, b'),
                   done(2, 'civvis-orders: --with treatment "b" is not a ledger-held live treatment '
                           'or held-off opt-in (tag "b"); this binary can force: a'),
                   done()]
        kept, notes = lane_force.armed(Path("/bin/x"), ["a"], [], ["b", "c", "d"],
                                       lambda *_, **__: answers.pop(0))
        self.assertEqual(kept, ["d"])
        self.assertEqual(notes, ["c: this decider does not know it or cannot force it",
                                 "b: this decider does not know it or cannot force it"])

    def test_a_refusal_of_the_runs_own_list_adds_nothing(self):
        kept, notes = lane_force.armed(
            Path("/bin/x"), ["typo"], [], ["b"],
            lambda *_, **__: done(2, 'civvis-orders: unknown --with treatment "typo"; ...'))
        self.assertEqual(kept, [])
        self.assertIn("refused the run's own list", notes[0])
        kept, notes = lane_force.armed(
            Path("/bin/x"), [], ["typo"], ["b"],
            lambda *_, **__: done(2, 'civvis-orders: unknown --without treatment "typo"; ...'))
        self.assertEqual(kept, [])
        self.assertIn("refused the run's own list (civvis-orders: unknown --without", notes[0])

    def test_nothing_distinct_and_nothing_to_ask(self):
        kept, notes = lane_force.armed(
            Path("/bin/x"), [], [], ["b"],
            lambda *_, **__: done(2, 'civvis-orders: --with treatment(s) "b" already ship in the '
                                     'deployment genome; name at least one ...'))
        self.assertEqual(kept, [])
        self.assertIn("already ships", notes[0])

        def gone(*_, **__):
            raise FileNotFoundError("no such file")
        kept, notes = lane_force.armed(Path("/bin/x"), [], [], ["b"], gone)
        self.assertEqual(kept, [])
        self.assertIn("could not be asked", notes[0])
        self.assertEqual(lane_force.armed(Path("/bin/x"), [], [], [], gone), ([], []))

    def test_a_shipped_gene_is_named_by_the_deployment_refusal(self):
        asked = []

        def run(command, **kwargs):
            asked.append(command[3:])
            self.assertEqual(kwargs.get("stdin"), subprocess.DEVNULL)
            tag = command[-1]
            if tag == "shipped":
                return done(2, 'civvis-orders: --with treatment(s) "shipped" already ship in the '
                               'deployment genome; name at least one ...')
            if tag == "unknown":
                return done(2, 'civvis-orders: unknown --with treatment "unknown"; ...')
            return done()
        found, notes = lane_force.shipped(Path("/bin/x"), ["held", "shipped", "unknown"], run)
        self.assertEqual((found, notes), (["shipped"], []))
        self.assertEqual(asked, [["--with", "held"], ["--with", "shipped"], ["--with", "unknown"]],
                         "each tag is asked alone")

        def gone(*_, **__):
            raise FileNotFoundError("no such file")
        found, notes = lane_force.shipped(Path("/bin/x"), ["shipped"], gone)
        self.assertEqual(found, [])
        self.assertIn("could not be asked", notes[0])
        self.assertEqual(lane_force.shipped(Path("/bin/x"), [], gone), ([], []))

    @unittest.skipIf(os.name == "nt", "the fake decider is a POSIX script")
    def test_a_real_process_is_asked(self):
        with tempfile.TemporaryDirectory() as temporary:
            decider = Path(temporary) / "civvis_orders"
            decider.write_text(REFUSING_DECIDER)
            decider.chmod(decider.stat().st_mode | stat.S_IXUSR)
            kept, notes = lane_force.armed(decider, ["recon-replacement"], [],
                                           ["not-in-this-build", "research-tier-premium"])
            self.assertEqual(kept, ["research-tier-premium"])
            self.assertEqual(notes, ["not-in-this-build: this decider does not know it or cannot force it"])
            asked = [json.loads(line) for line in decider.with_suffix(".asked").read_text().splitlines()]
            self.assertEqual([words[2:] for words in asked],
                             [["--with", "recon-replacement", "--with", "not-in-this-build",
                               "--with", "research-tier-premium"],
                              ["--with", "recon-replacement", "--with", "research-tier-premium"]])

    def test_the_launch_lines(self):
        lines = lane_force.describe("science", Path("deploy/lane-force-on/science.txt"), 3, ["a", "b"],
                                    ["c: the run's --without names it"])
        self.assertEqual(lines, [
            "[lane-force] science lane: 2 of 3 genes from deploy/lane-force-on/science.txt armed on "
            "top of the run's list: a, b",
            "[lane-force] ⚠ c: the run's --without names it"])
        self.assertEqual(lane_force.describe("science", Path("s.txt"), 3, [], [], 3),
                         ["[lane-force] science lane: 0 of 3 genes from s.txt armed on top of the run's "
                          "list (3 already in it)"])


class ShippedListsTest(unittest.TestCase):
    """Every shipped lane file against the registry on this revision: the
    same predicates `civvis_orders/agent.rs::forced_live_treatments` applies
    to a `--with`, as `tools/genes.py` mirrors them."""

    @classmethod
    def setUpClass(cls):
        cls.files = lane_force.lane_files()
        cls.rows = genes.genes_from_text((REPO / "src" / "ai" / "advanced" / "genes.rs")
                                         .read_text(encoding="utf-8"))
        cls.ledger = json.loads((REPO / "docs" / "gene_ledger.json").read_text(encoding="utf-8"))

    def test_the_lane_files_are_found(self):
        # Discover, never list: a moved directory must not empty this check.
        self.assertIn("science", self.files, lane_force.LANE_FORCE_DIR)

    def test_each_file_is_a_victory_lane(self):
        brain = (HERE / "civ6_play.py").read_text(encoding="utf-8")
        lanes = re.search(r"^VICTORY_LANES = \[([^\]]*)\]", brain, re.M)
        self.assertIsNotNone(lanes)
        known = set(re.findall(r'"([a-z]+)"', lanes[1]))
        self.assertEqual([lane for lane in self.files if lane not in known], [],
                         f"a lane file is named for a `--civvis-victory` lane: {sorted(known)}")

    def test_one_tag_a_line(self):
        for lane, path in self.files.items():
            seen = []
            for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
                words = line.split("#", 1)[0].split()
                if not words:
                    continue
                self.assertEqual(len(words), 1, f"{path.name}:{number}: one tag a line")
                self.assertRegex(words[0], r"^[a-z0-9]+(-[a-z0-9]+)*$", f"{path.name}:{number}")
                self.assertNotIn(words[0], seen, f"{path.name}:{number}: {words[0]} listed twice")
                seen.append(words[0])
            self.assertTrue(seen, f"{path.name} lists no gene; delete it instead")

    def test_every_tag_is_a_gene_the_live_bridge_can_force(self):
        known = {row.tag for row in self.rows}
        deployed = set(genes.deployment_treatments(self.ledger, self.rows))
        for lane, path in self.files.items():
            tags = lane_force.read(lane, path.parent)
            self.assertEqual([tag for tag in tags if tag not in known], [],
                             f"{path.name}: not in src/ai/advanced/genes.rs (retired, renamed or a typo)")
            refused = [tag for tag in tags
                       if not (genes.ledger_held_live_treatment(tag, self.ledger, self.rows)
                               or genes.ledger_held_opt_in(tag, self.ledger, self.rows)
                               or tag in deployed)]
            self.assertEqual(refused, [], f"{path.name}: `civvis_orders --with` refuses these "
                                          "(a production gene has no live arm)")

    #: Rules that act in a live game only, with the lists that must arm each:
    #: "live" is `deploy/live-force-on.txt`, a lane's name its lane file, and
    #: an empty tuple means it is off on purpose.
    #: - The Congress race of a Science seat was off until 2026-12-26: 25 of 48
    #:   Deity games won racing against 8 of 18 not racing (12-04 to 12-23, alive
    #:   at T112), which chance explains.
    #: - Nobody has measured the Food focus and the wonder's Production focus.
    #:   They were on by chance in the games of 2026-12-24 (seven of ten won)
    #:   and stay as they were; the Settler pump was off and stays off.
    #: - The theological rule changes nothing since 2026-12-24, when the game's
    #:   own reading of those fights took in all it added. It can be retired.
    LIVE_ONLY = {"builders-route-around-mountains": ("live",),
                 "culture-and-religion-race-the-congress": ("culture", "religious"),
                 "diplo-wonder-leans-on-production": ("live",),
                 "domination-and-adaptive-race-the-congress": ("live",),
                 "food-focus-grows-the-small-city": ("live",),
                 "racer-names-the-likely-winner": ("live",),
                 "racer-spends-its-idle-favor": ("live",),
                 "racer-wastes-no-late-ballot": ("live",),
                 "science-seat-races-the-congress": ("science",),
                 "settler-pump-leans-on-production": (),
                 "space-city-leans-on-production": ("science",),
                 "theology-fights-count-the-host-edge": ("live",)}

    @staticmethod
    def rules_the_simulator_never_reads() -> set[str]:
        """The tags whose flag no code outside `civvis_orders` reads, and those
        marked `dead_code`. A flag is the one its `enable_` method sets, since
        some tags do not carry their flag's name; a rule with a hand-written
        method is taken as read."""
        source = REPO / "src"
        flags = {enable: flag for flag, enable in re.findall(
            r"(\w+) => (enable_\w+)", (source / "ai" / "advanced" / "treatment_flags.rs").read_text(encoding="utf-8"))}
        tags = {flags[enable]: tag for tag, enable in re.findall(
            r'tag: "([^"]+)", field: "[^"]+", kind: [^,]+, enable: \w+::(\w+)',
            (source / "ai" / "advanced" / "genes.rs").read_text(encoding="utf-8")) if enable in flags}
        read = set()
        for path in source.rglob("*.rs"):
            name = path.relative_to(source).as_posix()
            if ("test" in name or name.startswith("bin/civvis_orders")
                    or name in ("ai/advanced/genes.rs", "ai/advanced/treatment_flags.rs")):
                continue
            text = re.sub(r"//[^\n]*", "", path.read_text(encoding="utf-8"))
            # A getter that only hands the flag out is not a reader.
            text = re.sub(r"fn (\w+)\(&self\) -> bool \{\s*self\.\1\s*\}", "", text)
            read.update(re.findall(r"\.\s*(\w+)\b", text))
        unread = {tag for flag, tag in tags.items() if flag not in read}
        dead = re.findall(r"#\[allow\(dead_code\)\]\s+(\w+): bool",
                          (source / "ai" / "advanced.rs").read_text(encoding="utf-8"))
        return unread | {tags[flag] for flag in dead if flag in tags}

    def test_a_rule_the_simulator_never_reads_is_not_left_to_its_batches(self):
        """A batch of simulated games ranks every gene, also one that acts in a
        live game only. `culture-and-religion-race-the-congress` left the
        deployment genome that way on 2026-12-22, on chance alone."""
        self.assertEqual(self.rules_the_simulator_never_reads(), set(self.LIVE_ONLY),
                         "say in LIVE_ONLY which lists arm a rule the simulator cannot judge")
        live = lane_force.parse((REPO / "deploy" / "live-force-on.txt").read_text(encoding="utf-8"))
        for tag, lists in self.LIVE_ONLY.items():
            for name in lists:
                self.assertIn(tag, live if name == "live" else lane_force.read(name),
                              f"the {name} list must arm {tag}")

    def test_one_version_per_lane_and_only_explicit_pairs_against_the_live_list(self):
        tags = [row.tag for row in self.rows]
        live = lane_force.parse((REPO / "deploy" / "live-force-on.txt").read_text(encoding="utf-8"))
        for lane, path in self.files.items():
            listed = lane_force.read(lane, path.parent)
            for tag in listed:
                others = [other for other in genes.family_of(tag, tags) if other != tag]
                self.assertEqual([other for other in others if other in listed], [],
                                 f"{path.name}: {tag} and another version of its gene")
                conflicts = [other for other in others if other in live and
                             lane_force.ADDITIVE_LANE_PAIRS.get(tag) != other]
                self.assertEqual(conflicts, [],
                                 f"{path.name}: {tag}, while deploy/live-force-on.txt arms another "
                                 "version of it for every lane")


if __name__ == "__main__":
    unittest.main()
