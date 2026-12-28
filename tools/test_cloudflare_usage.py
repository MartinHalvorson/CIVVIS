#!/usr/bin/env python3
"""The usage meter adds up what Cloudflare counted, says when a day runs short, and never calls an unread count a quiet day."""

import io
import re
import sys
import unittest
from contextlib import redirect_stdout
from datetime import date, datetime, timezone
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import cloudflare_usage as usage  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
ACCOUNT = "0123456789abcdef0123456789abcdef"
NOON = datetime(2026, 12, 26, 12, 0, 0, tzinfo=timezone.utc)
TODAY, YESTERDAY = date(2026, 12, 26), date(2026, 12, 25)


def rows(**scripts):
    return [{"sum": {"requests": count}, "dimensions": {"scriptName": name}} for name, count in scripts.items()]


class Cloudflare:
    """Stands in for the API: counts for Pages by day, and whatever else a test sets."""

    def __init__(self, pages=None, workers=None, refused=()):
        self.pages, self.workers, self.refused = pages or {}, workers or {}, set(refused)
        self.asked, self.who, self.fail_open, self.queries = [], [], True, []

    def __call__(self, method, path, body=None):
        if path == "/graphql":
            return 200, self.graphql(body["query"])
        return 200, {"result": {"deployment_configs": {"production": {"fail_open": self.fail_open}}}}

    def graphql(self, query):
        self.queries.append(query)
        for name, dataset in usage.DATASETS:
            if dataset in query:
                if name in self.refused:
                    return {"data": None, "errors": [{"message": "not authorized for that account"}]}
                counts = self.pages if name == "Pages Functions" else self.workers
                days = re.findall(r'd(\d+): \w+\(limit: 1000, filter: \{datetime_geq: "([\d-]+)T', query)
                return {"data": {"viewer": {"accounts": [{
                    f"d{index}": rows(**counts.get(day, {})) for index, day in days}]}}, "errors": None}
        if "Traffic" in self.refused:
            return {"data": None, "errors": [{"message": "authorization denied"}]}
        return {"data": {"viewer": {"accounts": [{"asked": self.asked, "who": self.who}]}}, "errors": None}


def group(count, path, answer, host="civvis.ai"):
    return {"count": count, "dimensions": {"clientRequestHTTPHost": host, "clientRequestPath": path,
                                           "cacheStatus": answer}}


class TheCount(unittest.TestCase):
    def test_the_days_end_today_in_utc(self):
        late = datetime(2026, 12, 26, 23, 30, tzinfo=timezone.utc)
        self.assertEqual(usage.days(late, 3), [date(2026, 12, 24), YESTERDAY, TODAY])

    def test_each_day_is_asked_for_by_itself_and_a_day_is_a_utc_day(self):
        query = usage.counts_query(ACCOUNT, "workersInvocationsAdaptive", [YESTERDAY, TODAY])
        self.assertIn('d0: workersInvocationsAdaptive(limit: 1000, filter: {datetime_geq: "2026-12-25T00:00:00Z", '
                      'datetime_leq: "2026-12-25T23:59:59Z"})', query)
        self.assertIn('d1: workersInvocationsAdaptive(limit: 1000, filter: {datetime_geq: "2026-12-26T00:00:00Z"', query)
        self.assertIn(f'accountTag: "{ACCOUNT}"', query)

    def test_both_kinds_of_run_count_against_the_one_allowance(self):
        site = Cloudflare(pages={"2026-12-26": {"civvis": 40_000}}, workers={"2026-12-26": {"other": 2_500}})
        counts, unread = usage.read(site, ACCOUNT, [YESTERDAY, TODAY])
        self.assertEqual(unread, {})
        self.assertEqual(usage.totals(counts, [YESTERDAY, TODAY]), {YESTERDAY: 0, TODAY: 42_500})

    def test_what_cloudflare_refuses_is_said_and_not_counted_as_nothing(self):
        counts, unread = usage.read(Cloudflare(refused={"Pages Functions"}), ACCOUNT, [TODAY])
        self.assertEqual(list(counts), ["Workers"])
        self.assertEqual(unread, {"Pages Functions": "not authorized for that account"})

    def test_an_answer_that_is_no_answer_is_unread(self):
        for reply in ((403, {}), (200, {"data": None}), (0, {"errors": [{"message": "timed out"}]})):
            with self.subTest(reply=reply):
                data, said = usage.asked(lambda *_: reply, "{}")
                self.assertIsNone(data)
                self.assertTrue(said)


class TheWarning(unittest.TestCase):
    def test_a_day_under_half_says_nothing(self):
        self.assertEqual(usage.too_many({YESTERDAY: 49_999, TODAY: 20_000}, NOON, 50), [])

    def test_half_of_the_day_gone_is_said(self):
        self.assertEqual(len(usage.too_many({YESTERDAY: 0, TODAY: 50_000}, NOON, 50)), 1)

    def test_yesterday_over_the_line_is_said_today(self):
        (why,) = usage.too_many({YESTERDAY: 61_000, TODAY: 10}, NOON, 50)
        self.assertIn("2026-12-25 used 61,000", why)

    def test_a_morning_on_its_way_past_the_whole_allowance_is_said_before_half_is_gone(self):
        six = datetime(2026, 12, 26, 6, 0, tzinfo=timezone.utc)
        (why,) = usage.too_many({YESTERDAY: 0, TODAY: 30_000}, six, 50)
        self.assertIn("120,000", why)

    def test_the_first_hours_of_a_day_have_no_pace(self):
        one = datetime(2026, 12, 26, 1, 0, tzinfo=timezone.utc)
        self.assertIsNone(usage.pace(20_000, one))
        self.assertEqual(usage.too_many({YESTERDAY: 0, TODAY: 20_000}, one, 50), [])


class WhatIsAskedFor(unittest.TestCase):
    def test_a_rule_keeps_what_pages_would_keep(self):
        rules = ["/build.json", "/github/*", "/*.php", "/wp-*", "/.*"]
        for path in ("/build.json", "/github/issues/7", "/a/b/x.php", "/wp-login", "/.env", "/.git/config"):
            self.assertTrue(usage.kept_from_the_worker(path, rules), path)
        for path in ("/", "/assets/app.js", "/test/build.json", "/home/", "/githubx"):
            self.assertFalse(usage.kept_from_the_worker(path, rules), path)

    def test_the_routes_file_is_read_where_the_site_keeps_it(self):
        self.assertIn("/build.json", usage.excluded())

    def test_only_what_the_edge_did_not_answer_is_listed_and_the_worker_is_named(self):
        site = Cloudflare()
        site.asked = [group(900, "/assets/app.js", "hit"), group(300, "/", "dynamic"),
                      group(200, "/build.json", "dynamic"), group(50, "/assets/app.js", "miss"),
                      group(40, "/", "dynamic", host="www.civvis.ai")]
        site.who = [{"count": 1200, "dimensions": {"userAgentBrowser": "Chrome"}},
                    {"count": 330, "dimensions": {"userAgentBrowser": "Googlebot"}}]
        lines = usage.traffic(site, ACCOUNT, NOON, ["/build.json"])
        self.assertIn("hit 900, dynamic 540, miss 50", lines[0])
        self.assertIn("Chrome 1,200, Googlebot 330", lines[1])
        self.assertEqual(lines[5:], ["| `/` | 340 | yes |", "| `/build.json` | 200 | no (`_routes.json`) |",
                                     "| `/assets/app.js` | 50 | yes |"])

    def test_another_site_of_the_account_is_not_this_one(self):
        site = Cloudflare()
        site.asked = [group(5_000, "/", "dynamic", host="elsewhere.example")]
        lines = usage.traffic(site, ACCOUNT, NOON, [])
        self.assertIn("nothing was asked", lines[0])
        self.assertEqual(len(lines), 5)

    def test_the_one_question_reads_addresses_and_askers_of_the_account(self):
        query = usage.traffic_query(ACCOUNT, "2026-12-25T12:00:00Z", "2026-12-26T12:00:00Z")
        self.assertIn(f'accounts(filter: {{accountTag: "{ACCOUNT}"}})', query)
        self.assertEqual(query.count('datetime_geq: "2026-12-25T12:00:00Z", datetime_leq: "2026-12-26T12:00:00Z"'), 2)
        self.assertNotIn("zones(", query)

    def test_a_list_that_cannot_be_read_says_so(self):
        (line,) = usage.traffic(Cloudflare(refused={"Traffic"}), ACCOUNT, NOON, [])
        self.assertIn("could not be read: authorization denied", line)


class TheIssue(unittest.TestCase):
    WHY = ["today has used 50,000 of 100,000"]

    def setUp(self):
        self.calls, self.issues = [], []
        patch = mock.patch.object(usage, "api", self.api)
        patch.start()
        self.addCleanup(patch.stop)

    def api(self, path, *, method="GET", data=None):
        if method == "GET":
            return self.issues
        self.calls.append((method, path.rsplit("issues", 1)[1], data))
        return {"number": 7}

    def issue(self, state, body=None):
        return {"number": 7, "title": usage.TITLE, "state": state,
                "body": body if body is not None else usage.compose(self.WHY, {}, ["the table"])}

    def test_a_quiet_day_opens_nothing(self):
        usage.update("owner/repo", [], {}, ["the table"])
        self.assertEqual(self.calls, [])

    def test_a_loud_day_opens_one_issue_and_names_the_owner(self):
        usage.update("owner/repo", self.WHY, {}, ["the table"])
        (_, where, opened), (_, said_where, said) = self.calls
        self.assertEqual((where, said_where), ("", "/7/comments"))
        self.assertIn(usage.MARKER, opened["body"])
        self.assertIn("the table", opened["body"])
        self.assertTrue(said["body"].startswith("@owner: today has used 50,000"))

    def test_the_same_word_is_not_said_twice(self):
        self.issues = [self.issue("open")]
        usage.update("owner/repo", self.WHY, {}, ["the table"])
        self.assertEqual(self.calls, [])

    def test_an_open_issue_follows_the_count(self):
        self.issues = [self.issue("open")]
        usage.update("owner/repo", self.WHY, {}, ["a later table"])
        self.assertEqual([(method, where) for method, where, _ in self.calls], [("PATCH", "/7")])

    def test_it_closes_when_a_day_stays_under(self):
        self.issues = [self.issue("open")]
        usage.update("owner/repo", [], {}, ["the table"])
        self.assertEqual(self.calls[-1], ("PATCH", "/7", {"state": "closed"}))

    def test_a_count_that_cannot_be_read_opens_the_issue_and_names_the_permission(self):
        usage.update("owner/repo", [], {"Pages Functions": "not authorized"}, [])
        body = self.calls[0][2]["body"]
        self.assertIn("Account Analytics", body)
        self.assertIn("not authorized", body)
        self.assertIn("cannot read", self.calls[1][2]["body"])

    def test_a_question_cloudflare_did_not_understand_is_not_laid_on_the_token(self):
        usage.update("owner/repo", [], {"Pages Functions": "unknown field requests"}, [])
        body = self.calls[0][2]["body"]
        self.assertNotIn("Account Analytics", body)
        self.assertIn("ask it another way", body)

    def test_an_issue_somebody_else_wrote_is_not_ours(self):
        self.issues = [dict(self.issue("open"), body="no marker")]
        usage.update("owner/repo", [], {}, [])
        self.assertEqual(self.calls, [])


class TheRun(unittest.TestCase):
    def run_it(self, site, *argv, env=None):
        said = io.StringIO()
        env = {"CLOUDFLARE_API_TOKEN": "t", "CLOUDFLARE_ACCOUNT_ID": ACCOUNT} if env is None else env
        with mock.patch.dict(usage.os.environ, env, clear=True), redirect_stdout(said), \
                mock.patch.object(usage, "update") as update:
            code = usage.main(["--repo", "owner/repo", *argv], now=NOON, call=site)
        return code, said.getvalue(), update

    def test_without_the_secrets_nothing_is_read(self):
        site = Cloudflare()
        code, said, update = self.run_it(site, env={})
        self.assertEqual((code, site.queries), (0, []))
        self.assertIn("nothing is read", said)
        update.assert_not_called()

    def test_a_quiet_week_is_printed_and_the_issue_is_told_so(self):
        site = Cloudflare(pages={"2026-12-26": {"civvis": 4_200}, "2026-12-24": {"civvis": 100_000}})
        code, said, update = self.run_it(site)
        self.assertEqual(code, 0)
        self.assertIn("| 2026-12-26 | 4,200 | 4.2% | civvis 4,200 |", said)
        self.assertIn("| 2026-12-24 | 100,000 | 100.0% | civvis 100,000 |", said)
        self.assertIn("fail open", said)
        update.assert_called_once()
        self.assertEqual(update.call_args.args[1:3], ([], {}))

    def test_a_dry_run_touches_no_issue(self):
        _, _, update = self.run_it(Cloudflare(pages={"2026-12-26": {"civvis": 90_000}}), "--dry-run")
        update.assert_not_called()

    def test_a_loud_day_is_handed_to_the_issue_with_its_reason(self):
        _, said, update = self.run_it(Cloudflare(pages={"2026-12-26": {"civvis": 90_000}}))
        self.assertIn("::warning title=The day's free Worker requests::today has used 90,000", said)
        self.assertEqual(len(update.call_args.args[1]), 1)

    def test_an_unread_count_is_handed_to_the_issue_as_unread(self):
        _, said, update = self.run_it(Cloudflare(refused={"Pages Functions", "Workers"}))
        self.assertIn("could not be read", said)
        self.assertEqual(set(update.call_args.args[2]), {"Pages Functions", "Workers"})


class TheWorkflow(unittest.TestCase):
    WORKFLOW = ROOT / ".github/workflows/cloudflare-usage-auto-3h.yml"

    def test_it_checks_out_what_the_tool_reads(self):
        workflow = self.WORKFLOW.read_text(encoding="utf-8")
        source = (ROOT / "tools/cloudflare_usage.py").read_text(encoding="utf-8")
        ours = {name for name in re.findall(r"^(?:import|from) (\w+)", source, re.M)
                if (ROOT / f"tools/{name}.py").is_file()}
        self.assertEqual(ours, {"_common", "site_watch"})
        for name in {"cloudflare_usage", *ours}:
            self.assertIn(f"/tools/{name}.py\n", workflow)
        self.assertIn("/beta/_routes.json\n", workflow)

    def test_it_is_given_both_secrets_and_a_pull_request_touches_no_issue(self):
        workflow = self.WORKFLOW.read_text(encoding="utf-8")
        for name in ("CLOUDFLARE_API_TOKEN", "CLOUDFLARE_ACCOUNT_ID"):
            self.assertIn(f"{name}: ${{{{ secrets.{name} }}}}", workflow)
        self.assertIn("github.event_name == 'pull_request' && '--dry-run'", workflow)


if __name__ == "__main__":
    unittest.main()
