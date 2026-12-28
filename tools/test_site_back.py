#!/usr/bin/env python3
"""Going back picks the build before this one, holds the promotions first, and ends on that build."""

from pathlib import Path
import re
import sys
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import site_back as back  # noqa: E402

WORKFLOWS = Path(__file__).resolve().parent.parent / ".github" / "workflows"
#: Commits in the order they were made, one letter each.
A, B, C = ("a" * 40, "b" * 40, "c" * 40)


class Site(unittest.TestCase):
    """A site whose deployments, newest first, have these front pages."""

    def site(self, *fronts, serves=0, refuses=False, stuck=False):
        self.did, self.tags, self.serves, self.refuses, self.stuck = [], {}, serves, refuses, stuck
        self.deployments = [
            {"id": f"d{at}", "url": f"https://d{at}", "environment": "production", "latest_stage": {"status": "success"},
             "created_on": f"2026-12-26T{20 - at:02d}:00:00Z", "front": front} for at, front in enumerate(fronts)]
        self.tags[back.STABLE] = fronts[serves]
        for name, stand_in in (("commit_at", self.commit_at), ("api", self.api)):
            patch = mock.patch.object(back, name, stand_in)
            patch.start()
            self.addCleanup(patch.stop)

    def commit_at(self, address):
        if address == back.FRONT:
            return self.deployments[self.serves]["front"]
        return next(row["front"] for row in self.deployments if row["url"] == address)

    def api(self, path, *, method="GET", data=None):
        if "/compare/" in path:
            old, new = path.split("/compare/")[1].split("?")[0].split("...")
            return {"status": "ahead" if old < new else "behind"}
        if method == "GET":
            return [{"ref": f"refs/tags/{tag}", "object": {"sha": sha}} for tag, sha in self.tags.items()
                    if tag.startswith(path.rsplit("/", 1)[1])]
        tag = path.rsplit("/", 1)[1] if method == "PATCH" else data["ref"].removeprefix("refs/tags/")
        self.assertEqual(method == "PATCH", tag in self.tags)
        self.tags[tag] = data["sha"]
        self.did.append((tag, data["sha"]))
        return {}

    def call(self, method, path):
        if method == "POST":
            self.did.append(path.split("/deployments/")[1])
            if self.refuses:
                return 403, {}
            if not self.stuck:
                self.serves = int(re.search(r"/d(\d+)/rollback$", path).group(1))
            return 200, {"success": True}
        rows = {} if path.endswith("/civvis") else self.deployments
        return 200, {"success": True, "result": rows, "result_info": {"total_count": len(self.deployments)}}

    def go(self, to="", **how):
        said = []
        with mock.patch.object(back, "say", said.append):
            code = back.go_back("o/r", self.call, "account", to, sleep=lambda _: None, **how)
        return code, " ".join(said)


class GoingBack(Site):
    def test_the_promotions_are_held_before_anything_moves(self):
        self.site(C, C, B, B, A)
        code, said = self.go()
        self.assertEqual(code, 0, said)
        self.assertEqual(self.did, [(back.HELD, C), (back.STABLE, B), "d2/rollback"])

    def test_a_second_time_goes_further_back_and_not_to_the_build_that_was_left(self):
        self.site(B, C, B, A)
        self.assertEqual(self.go()[0], 0)
        self.assertEqual(self.did, [(back.HELD, B), (back.STABLE, A), "d3/rollback"])

    def test_a_commit_that_is_named(self):
        self.site(C, B, A)
        self.assertEqual(self.go(A[:7])[0], 0)
        self.assertEqual(self.did[-1], "d2/rollback")

    def test_only_a_whole_deployment_of_the_site_itself(self):
        self.site(C, B, B, A)
        self.deployments[1]["environment"] = "preview"
        self.deployments[2]["latest_stage"] = {"status": "failure"}
        self.assertEqual(self.go()[0], 0)
        self.assertEqual(self.did[-1], "d3/rollback")

    def test_asking_only_changes_nothing(self):
        self.site(C, B)
        code, said = self.go(dry_run=True)
        self.assertEqual((code, self.did), (0, []))
        self.assertIn(B[:9], said)

    def test_no_older_build_changes_nothing(self):
        self.site(B, C, B)
        code, said = self.go()
        self.assertEqual((code, self.did), (1, []))
        self.assertIn("to-prod-manual-only", said)

    def test_a_front_page_that_does_not_say_what_it_is_has_the_tag(self):
        self.site("", B, A)
        self.tags[back.STABLE] = B
        self.assertEqual(self.go()[0], 0)
        self.assertEqual(self.did[-1], "d2/rollback")

    def test_when_cloudflare_refuses_the_next_deployment_does_it(self):
        self.site(C, B, refuses=True)
        code, said = self.go()
        self.assertEqual((code, self.tags), (1, {back.STABLE: B, back.HELD: C}))
        self.assertIn("next half-hourly", said)

    def test_it_does_not_say_done_before_the_older_build_is_served(self):
        self.site(C, B, stuck=True)
        code, said = self.go()
        self.assertEqual(code, 1)
        self.assertIn("still does not serve", said)

    def test_a_promotion_that_moved_the_tag_in_between_is_undone(self):
        self.site(C, B)
        call = self.call

        def and_a_promotion(method, path):
            answer = call(method, path)
            if method == "POST":
                self.tags[back.STABLE] = C
            return answer

        self.call = and_a_promotion
        self.assertEqual(self.go()[0], 0)
        self.assertEqual(self.tags[back.STABLE], B)


class TheWorkflow(unittest.TestCase):
    def test_it_cancels_a_deployment_on_its_way_unless_it_only_asks(self):
        text = (WORKFLOWS / "site-back-manual-only.yml").read_text(encoding="utf-8")
        self.assertIn("group: ${{ inputs.dry_run && 'site-back-look' || 'to-test-auto-30' }}\n      cancel-in-progress: true", text)
        self.assertIn("|| 'to-test-auto-30' }}\n", (WORKFLOWS / "to-test-auto-30.yml").read_text(encoding="utf-8"))

    def test_only_a_person_starts_it(self):
        text = (WORKFLOWS / "site-back-manual-only.yml").read_text(encoding="utf-8")
        starts = re.search(r"^on:\n(.*?)^permissions:", text, re.M | re.S).group(1)
        self.assertEqual(re.findall(r"^  (\w+):", starts, re.M), ["workflow_dispatch"])


if __name__ == "__main__":
    unittest.main()
