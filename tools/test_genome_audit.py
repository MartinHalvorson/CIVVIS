#!/usr/bin/env python3
"""Tests for ``tools/genome_audit.py`` on synthetic fixtures and the live tree."""

from __future__ import annotations

import contextlib
import io
import json
from pathlib import Path
import sys
import tempfile
import unittest

HERE = Path(__file__).resolve().parent
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))

import genome_audit  # noqa: E402

REPO = HERE.parent


SYNTHETIC_GENES_RS = """\
pub const GENES: &[Gene] = &[
    Gene { tag: "alpha", field: "alpha", kind: Kind::OptIn, enable: AdvancedAi::enable_alpha, disable: AdvancedAi::disable_alpha },
    Gene { tag: "alpha-2", field: "alpha_2", kind: Kind::OptIn, enable: AdvancedAi::enable_alpha_2, disable: AdvancedAi::disable_alpha_2 },
    Gene { tag: "beta", field: "beta", kind: Kind::OptIn, enable: AdvancedAi::enable_beta, disable: AdvancedAi::disable_beta },
    Gene { tag: "beta-2", field: "beta_2", kind: Kind::OptIn, enable: AdvancedAi::enable_beta_2, disable: AdvancedAi::disable_beta_2 },
    Gene { tag: "gamma", field: "gamma", kind: Kind::OptIn, enable: AdvancedAi::enable_gamma, disable: AdvancedAi::disable_gamma },
    Gene { tag: "gamma-2", field: "gamma_2", kind: Kind::OptIn, enable: AdvancedAi::enable_gamma_2, disable: AdvancedAi::disable_gamma_2 },
    Gene { tag: "deadweight", field: "deadweight", kind: Kind::OptIn, enable: AdvancedAi::enable_deadweight, disable: AdvancedAi::disable_deadweight },
    Gene { tag: "gem", field: "gem", kind: Kind::OptIn, enable: AdvancedAi::enable_gem, disable: AdvancedAi::disable_gem },
    Gene { tag: "host-flag", field: "host_flag", kind: Kind::HostOnly, enable: AdvancedAi::enable_host_flag, disable: AdvancedAi::disable_host_flag },
    Gene { tag: "prod-flag", field: "prod_flag", kind: Kind::Production, enable: AdvancedAi::enable_prod_flag, disable: AdvancedAi::disable_prod_flag },
    Gene { tag: "embassy-finds-the-capital", field: "embassy_finds_the_capital", kind: Kind::OptIn, enable: AdvancedAi::enable_embassy_finds_the_capital, disable: AdvancedAi::disable_embassy_finds_the_capital },
    Gene { tag: "embassy-finds-the-capital-2", field: "embassy_finds_the_capital_2", kind: Kind::OptIn, enable: AdvancedAi::enable_embassy_finds_the_capital_2, disable: AdvancedAi::disable_embassy_finds_the_capital_2 },
];

pub const DEPLOYMENT_GENOME: &[&str] = &[
    "alpha",
    "beta-2",
    "gamma",
    "embassy-finds-the-capital",
];
"""

SYNTHETIC_GENE_LEDGER_RS = """\
const MUTUALLY_EXCLUSIVE_TREATMENT_FAMILY_BASES: &[&str] = &[
    "alpha",
];

pub(crate) fn cleared_treatments(tag: &str) -> &'static [&'static str] {
    match tag {
        "beta-2" => &["beta"],
        "gamma-2" => &["gamma"],
        _ => &[],
    }
}
"""

SYNTHETIC_RANKING_MD = """\
| Rank | Gene | Description | Best version \\| Total versions | Default | P(>0) | Last | Prior | Third | On | Off | Diff | cost (compute) | cost (time) |
|---:|---|---|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 | `alpha` | Alpha v1 | 1 \\| 2 | **on** | 99.9% | +18 | +14 | +12 | 17.0% | 16.4% | 0.60% | +0.01% | +0.01% |
| 2 | `gem` | High-value gem | 1 \\| 1 | off | 99.5% | +12 | +10 | +9 | 17.1% | 16.5% | 0.55% | +0.02% | +0.01% |
| 3 | `beta-2` | Beta v2 | 2 \\| 2 | **on** | 85.0% | +5 | +4 | +3 | 16.8% | 16.6% | 0.20% | +0.00% | +0.00% |
| 4 | `gamma` | Gamma v1 | 1 \\| 2 | **on** | 96.0% | +9 | +8 | +7 | 16.9% | 16.5% | 0.40% | +0.00% | +0.00% |
| 5 | `gamma-2` | Gamma v2 | 1 \\| 2 | off | 25.0% | -2 | -4 | +1 | 16.5% | 16.7% | -0.20% | +0.00% | +0.00% |
| 6 | `beta` | Beta v1 | 2 \\| 2 | off | 40.0% | -1 | +1 | -2 | 16.6% | 16.7% | -0.10% | +0.00% | +0.00% |
| 7 | `alpha-2` | Alpha v2 | 1 \\| 2 | off | 1.2% | -11 | -12 | -8 | 16.2% | 16.7% | -0.45% | +0.00% | +0.00% |
| 8 | `deadweight` | Bad forced gene | 1 \\| 1 | off | 0.4% | -15 | -14 | -10 | 16.1% | 16.7% | -0.60% | +0.00% | +0.00% |
| 9 | `embassy-finds-the-capital` | Embassy v1 | 1 \\| 2 | **on** | 80.0% | +4 | +3 | +2 | 16.7% | 16.6% | 0.10% | +0.00% | +0.00% |
| 10 | `embassy-finds-the-capital-2` | Embassy v2 | 1 \\| 2 | off | 60.0% | +2 | +1 | +0 | 16.7% | 16.6% | 0.05% | +0.00% | +0.00% |
"""


def write_fixture(
    root: Path,
    *,
    live: str,
    hotseat: str = "",
    lanes: dict[str, str] | None = None,
) -> Path:
    (root / "src" / "ai" / "advanced").mkdir(parents=True, exist_ok=True)
    (root / "deploy" / "lane-force-on").mkdir(parents=True, exist_ok=True)
    (root / "src" / "ai" / "advanced" / "genes.rs").write_text(SYNTHETIC_GENES_RS, encoding="utf-8")
    (root / "src" / "ai" / "advanced" / "gene_ledger.rs").write_text(
        SYNTHETIC_GENE_LEDGER_RS, encoding="utf-8"
    )
    (root / "GENE_HEURISTIC_RANKING.md").write_text(SYNTHETIC_RANKING_MD, encoding="utf-8")
    (root / "deploy" / "live-force-on.txt").write_text(live, encoding="utf-8")
    (root / "deploy" / "hotseat-force-on.txt").write_text(hotseat, encoding="utf-8")
    for lane, text in (lanes or {}).items():
        (root / "deploy" / "lane-force-on" / f"{lane}.txt").write_text(text, encoding="utf-8")
    return root


class SyntheticAuditTests(unittest.TestCase):
    def test_ranking_parser_handles_escaped_pipes(self) -> None:
        rows = genome_audit.parse_ranking(SYNTHETIC_RANKING_MD)
        self.assertEqual(len(rows), 10)
        self.assertEqual(rows["alpha"].best_version, 1)
        self.assertEqual(rows["alpha"].total_versions, 2)
        self.assertTrue(rows["alpha"].default_on)
        self.assertAlmostEqual(rows["alpha"].diff_pp or 0.0, 0.60)
        self.assertAlmostEqual(rows["alpha"].p_gt_0 or 0.0, 99.9)
        self.assertFalse(rows["deadweight"].default_on)
        self.assertAlmostEqual(rows["deadweight"].diff_pp or 0.0, -0.60)
        self.assertAlmostEqual(rows["deadweight"].p_gt_0 or 0.0, 0.4)

    def test_family_base_preserves_numbered_mutually_exclusive_base(self) -> None:
        me = {"treasury-at-work-2", "alpha"}
        self.assertEqual(genome_audit.family_base("treasury-at-work-2", me), "treasury-at-work-2")
        self.assertEqual(genome_audit.family_base("alpha-2", me), "alpha")
        self.assertEqual(genome_audit.family_base("alpha-3", me), "alpha")
        self.assertEqual(genome_audit.family_base("debug-timescale-1", me), "debug-timescale-1")

    def test_detects_all_collision_mechanisms_negative_deadweight_and_opportunities(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = write_fixture(
                Path(tmp),
                live="alpha-2,beta,deadweight,embassy-finds-the-capital,gamma-2\n",
                hotseat="# hotseat comment\nalpha\n",
                lanes={"science": "embassy-finds-the-capital-2\ndeadweight\n"},
            )
            report = genome_audit.audit_repo(root)

            # Intra-file clean, live+hotseat collides on alpha vs alpha-2,
            # additive embassy pair is allowed in live+lane.
            self.assertEqual(report["collisions"]["intra_file"], [])
            self.assertEqual(len(report["collisions"]["live_plus_hotseat"]), 1)
            self.assertEqual(report["collisions"]["live_plus_hotseat"][0]["family"], "alpha")
            self.assertEqual(report["collisions"]["live_plus_lane"], [])

            # Three deployment cross-collisions with three distinct mechanisms!
            dep_cross = {
                (item["forced_tag"], item["default_on_tag"]): item["mechanism"]
                for item in report["collisions"]["deployment_cross"]
            }
            self.assertEqual(dep_cross[("alpha-2", "alpha")], "mutually-exclusive-clobber")
            self.assertEqual(dep_cross[("beta", "beta-2")], "dual-active-after-clear")
            self.assertEqual(dep_cross[("gamma-2", "gamma")], "clears-default")
            self.assertNotIn(("embassy-finds-the-capital-2", "embassy-finds-the-capital"), dep_cross)

            # Strongly negative default-OFF genes in live-force-on.txt.
            neg_tags = [item["tag"] for item in report["negative_forced_off"]]
            self.assertEqual(neg_tags, ["deadweight", "alpha-2"])
            self.assertEqual(report["negative_forced_off"][0]["in_lanes"], ["science"])
            self.assertEqual(report["negative_forced_off"][1]["collides_with_default_on"], "alpha")

            # Format report tags hotseat negative genes distinctly when present.
            root_hs = write_fixture(
                Path(tmp) / "hs",
                live="alpha-2\n",
                hotseat="deadweight\n",
            )
            hs_report = genome_audit.audit_repo(root_hs)
            self.assertEqual(
                [item["tag"] for item in hs_report["negative_forced_off"]],
                ["deadweight", "alpha-2"],
            )
            rendered = genome_audit.format_report(hs_report)
            self.assertIn("source:hotseat-force-on.txt", rendered)
            self.assertIn("live=1, hotseat=1", rendered)

            # parse_deployment_genome falls back to gene_ledger.json when absent in genes.rs.
            fallback = genome_audit.parse_deployment_genome(
                "pub const GENES: &[Gene] = &[];",
                json.dumps({"rules": {"deployment_genome": ["alpha", "gem"]}}),
            )
            self.assertEqual(fallback, {"alpha", "gem"})

            # High-confidence unarmed opportunity.
            opp_tags = [item["tag"] for item in report["unarmed_opportunities"]]
            self.assertEqual(opp_tags, ["gem"])

            # Drift inventory.
            self.assertEqual(
                report["drift"]["live_already_default_on"], ["embassy-finds-the-capital"]
            )
            self.assertEqual(report["drift"]["missing_default_on"], ["alpha", "beta-2", "gamma"])
            self.assertEqual(
                [item["tag"] for item in report["drift"]["lane_leaks_in_live"]], ["deadweight"]
            )

            # --check-collisions fails because of live+hotseat collision.
            self.assertTrue(genome_audit.collision_failures(report))

    def test_intra_file_unknown_and_unforceable_detection_and_cli_exit_codes(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = write_fixture(
                Path(tmp),
                live="alpha,alpha-2,host-flag,prod-flag,retired-ghost\n",
                hotseat="",
                lanes={"science": "beta-2\n"},
            )
            report = genome_audit.audit_repo(root)
            self.assertEqual(len(report["collisions"]["intra_file"]), 1)
            self.assertEqual(report["collisions"]["intra_file"][0]["tags"], ["alpha", "alpha-2"])
            self.assertEqual(
                report["unknown_tags"], {"deploy/live-force-on.txt": ["retired-ghost"]}
            )
            self.assertEqual(
                [x["tag"] for x in report["unforceable_tags"]["deploy/live-force-on.txt"]],
                ["host-flag", "prod-flag"],
            )

            stdout = io.StringIO()
            stderr = io.StringIO()
            with contextlib.redirect_stdout(stdout), contextlib.redirect_stderr(stderr):
                rc = genome_audit.main(["--repo", str(root), "--check-collisions", "--json"])
            self.assertEqual(rc, 1)
            parsed = json.loads(stdout.getvalue())
            self.assertEqual(parsed["summary"]["live_force_on"]["unknown"], 1)
            self.assertIn("retired-ghost", stderr.getvalue())
            self.assertIn("intra-file family collision", stderr.getvalue())

    def test_clean_fixture_passes_both_collision_checks(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = write_fixture(
                Path(tmp),
                live="alpha,beta-2,embassy-finds-the-capital,gamma\n",
                hotseat="gem\n",
                lanes={"science": "embassy-finds-the-capital-2\n"},
            )
            stdout = io.StringIO()
            with contextlib.redirect_stdout(stdout):
                rc = genome_audit.main(
                    [
                        "--repo",
                        str(root),
                        "--check-collisions",
                        "--check-deployment-collisions",
                    ]
                )
            self.assertEqual(rc, 0)
            self.assertIn("CIVVIS Genome & Force-List Audit", stdout.getvalue())

    def test_orthogonal_prune_plan_isolates_clobbers_protects_operator_requests_and_filters_siblings(
        self,
    ) -> None:
        extra_genes = SYNTHETIC_GENES_RS.replace(
            'pub const GENES: &[Gene] = &[',
            'pub const GENES: &[Gene] = &[\n'
            '    Gene { tag: "alpha-3", field: "alpha_3", kind: Kind::OptIn, enable: AdvancedAi::enable_alpha_3, disable: AdvancedAi::disable_alpha_3 },\n'
            '    Gene { tag: "quest-production", field: "quest_production", kind: Kind::OptIn, enable: AdvancedAi::enable_quest_production, disable: AdvancedAi::disable_quest_production },',
        )
        extra_ranking = (
            SYNTHETIC_RANKING_MD
            + "| 11 | `quest-production` | Operator quest rule | 1 \\| 1 | off | 1.0% | -5 | -6 | -4 | 16.2% | 16.7% | -0.50% | +0.00% | +0.00% |\n"
            + "| 12 | `alpha-3` | Armed sibling gem | 1 \\| 3 | off | 99.0% | +10 | +9 | +8 | 17.0% | 16.5% | 0.50% | +0.00% | +0.00% |\n"
        )
        with tempfile.TemporaryDirectory() as tmp:
            root = write_fixture(
                Path(tmp),
                live="alpha-2,deadweight,gamma-2,quest-production\n",
                hotseat="",
                lanes={"science": "deadweight\n"},
            )
            (root / "src" / "ai" / "advanced" / "genes.rs").write_text(extra_genes, encoding="utf-8")
            (root / "GENE_HEURISTIC_RANKING.md").write_text(extra_ranking, encoding="utf-8")

            report = genome_audit.audit_repo(root)
            plan = genome_audit.build_orthogonal_prune_plan(report)

            # alpha-2 and gamma-2 are [FORCED WORSE] clobbers of default-ON alpha and gamma.
            self.assertEqual(
                [item["forced_tag"] for item in plan["forced_worse_clobbers"]],
                ["alpha-2", "gamma-2"],
            )
            # deadweight is in negative_forced_candidates (not duplicated from alpha-2),
            # while quest-production is protected as an OPERATOR_REQUESTS rule!
            self.assertEqual(
                [item["tag"] for item in plan["negative_forced_candidates"]],
                ["deadweight"],
            )
            self.assertEqual(
                [item["tag"] for item in plan["protected_operator_requests"]],
                ["quest-production"],
            )
            self.assertEqual(
                [item["tag"] for item in plan["lane_leak_duplicates"]],
                ["deadweight"],
            )
            # alpha-3 has default-ON/armed family siblings so only truly orthogonal `gem` is included!
            self.assertEqual(
                [item["tag"] for item in plan["orthogonal_unarmed_winners"]],
                ["gem"],
            )
            self.assertIn(
                "--without alpha-2,gamma-2",
                plan["verification_commands"]["screen_drop_forced_worse_clobbers"],
            )
            self.assertIn(
                "--without deadweight",
                plan["verification_commands"]["screen_drop_negative_forced"],
            )
            self.assertIn(
                "--genes gem",
                plan["verification_commands"]["screen_add_orthogonal_winners"],
            )

            buf_txt = io.StringIO()
            with contextlib.redirect_stdout(buf_txt):
                rc_txt = genome_audit.main(["--repo", str(root), "--prune-plan"])
            self.assertEqual(rc_txt, 0)
            self.assertIn("Orthogonal Prune & Deity Screening Plan", buf_txt.getvalue())
            self.assertIn("Protected operator requests", buf_txt.getvalue())

            buf_json = io.StringIO()
            with contextlib.redirect_stdout(buf_json):
                rc_json = genome_audit.main(["--repo", str(root), "--prune-plan", "--json"])
            self.assertEqual(rc_json, 0)
            payload = json.loads(buf_json.getvalue())
            self.assertIn("prune_plan", payload)


class LiveRepositoryAuditTests(unittest.TestCase):
    """Hold the shipped repository force lists to zero collisions and zero unknown tags."""

    @classmethod
    def setUpClass(cls) -> None:
        cls.report = genome_audit.audit_repo(REPO)

    def test_repository_has_no_unknown_or_unforceable_tags(self) -> None:
        self.assertEqual(self.report["unknown_tags"], {})
        self.assertEqual(self.report["unforceable_tags"], {})

    def test_repository_passes_check_collisions(self) -> None:
        self.assertEqual(genome_audit.collision_failures(self.report), [])

    def test_repository_passes_check_deployment_collisions(self) -> None:
        """Prevent deploy/live-force-on.txt or deploy/hotseat-force-on.txt from
        silently clobbering a promoted DEPLOYMENT_GENOME sibling."""
        self.assertEqual(
            genome_audit.collision_failures(self.report, check_deployment_collisions=True),
            [],
        )

    def test_what_the_operator_asked_for_is_armed(self) -> None:
        """2026-12-24: a prune by ranking took `no-city-limit` and, for the
        second time, `monument-first` off the live list without asking."""
        known = {row.tag for row in genome_audit.genes.genes_from_text((REPO / genome_audit.GENES_RS).read_text(encoding="utf-8"))}
        self.assertEqual(sorted(set(genome_audit.OPERATOR_REQUESTS) - known), [], "a request names a rule that is gone: take its row out")
        self.assertEqual(
            self.report["operator_requests_unarmed"],
            sorted(genome_audit.OPERATOR_REQUESTS_OFF),
            "the operator asked for these: ask before taking one off, then write the answer in OPERATOR_REQUESTS_OFF",
        )

    def test_the_report_says_which_costly_rules_were_asked_for(self) -> None:
        text = genome_audit.format_report(self.report, top=1000)
        for item in self.report["negative_forced_off"]:
            row = next(line for line in text.splitlines() if line.startswith(f"  {item['tag']} "))
            self.assertEqual("ask before removing it" in row, item["tag"] in genome_audit.OPERATOR_REQUESTS, row)
        for tag, why in genome_audit.OPERATOR_REQUESTS_OFF.items():
            self.assertTrue(any(f"NOT ARMED: {tag}," in line and why in line for line in text.splitlines()), tag)

    def test_repository_counts_are_populated(self) -> None:
        reg = self.report["summary"]["registry"]
        self.assertGreater(reg["screenable"], 500)
        self.assertGreater(reg["deployment_genome"], 100)
        self.assertGreater(self.report["summary"]["ranking"]["total_rows"], 500)
        self.assertGreater(self.report["summary"]["live_force_on"]["total"], 100)


if __name__ == "__main__":
    unittest.main()
