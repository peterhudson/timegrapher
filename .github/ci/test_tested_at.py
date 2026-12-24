"""Offline tests of tested_at.py, the rule that skips macOS's test jobs on a
push to main whose tree a pull request's full run already tested; and of
ci.yml's wiring of it. No network or git."""

import datetime
import pathlib
import sys
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import tested_at  # noqa: E402
from tested_at import MACOS_HALVES, REQUIRED_JOBS  # noqa: E402

ROOT = pathlib.Path(__file__).resolve().parents[2]
WORKFLOW = (ROOT / ".github/workflows/ci.yml").read_text(encoding="utf-8")
MAIN, BEFORE, HEAD, TREE = "m" * 40, "b" * 40, "h" * 40, "t" * 40


class FakeApi:
    def __init__(self, **over):
        self.pulls = over.get("pulls", [{"number": 7, "merged_at": "x",
                                         "merge_commit_sha": MAIN,
                                         "head": {"sha": HEAD}}])
        self.compare = over.get("compare", "ahead")
        self.head_tree = over.get("head_tree", TREE)
        self.runs = over.get("runs", [
            {"id": i, "name": n, "status": "completed", "conclusion": "success"}
            for i, n in enumerate(REQUIRED_JOBS + MACOS_HALVES)])

    def get(self, path):
        if path == f"/commits/{MAIN}/pulls":
            return self.pulls
        if path == f"/commits/{MAIN}":
            return {"parents": [{"sha": BEFORE}], "commit": {"tree": {"sha": TREE}}}
        if path == f"/compare/{BEFORE}...{HEAD}":
            return {"status": self.compare}
        if path == f"/commits/{HEAD}":
            return {"commit": {"tree": {"sha": self.head_tree}}}
        if path.startswith(f"/commits/{HEAD}/check-runs"):
            return {"check_runs": self.runs if "page=1" in path else []}
        raise AssertionError(path)


def ask(api):
    return tested_at.tested_at(api, MAIN, log=lambda _: None)


class Rule(unittest.TestCase):
    def test_a_merge_whose_head_passed_in_full_at_this_tree_was_tested(self):
        self.assertEqual(ask(FakeApi()), HEAD)
        self.assertEqual(ask(FakeApi(compare="identical")), HEAD)

    def test_a_push_no_pull_request_made_runs_everything(self):
        self.assertIsNone(ask(FakeApi(pulls=[])))
        other = [{"number": 7, "merged_at": "x", "merge_commit_sha": "c" * 40,
                  "head": {"sha": HEAD}}]
        self.assertIsNone(ask(FakeApi(pulls=other)))
        open_pull = [{"number": 7, "merged_at": None, "merge_commit_sha": MAIN,
                      "head": {"sha": HEAD}}]
        self.assertIsNone(ask(FakeApi(pulls=open_pull)))

    def test_a_head_behind_main_or_with_another_tree_runs_everything(self):
        self.assertIsNone(ask(FakeApi(compare="diverged")))
        self.assertIsNone(ask(FakeApi(compare="behind")))
        self.assertIsNone(ask(FakeApi(head_tree="u" * 40)))

    def test_every_required_check_must_have_passed_at_the_head(self):
        # macOS's halves too: test (macos-latest) also passes without them.
        for missing in REQUIRED_JOBS + MACOS_HALVES:
            runs = [r for r in FakeApi().runs if r["name"] != missing]
            self.assertIsNone(ask(FakeApi(runs=runs)), missing)
        for conclusion in ("skipped", "failure", "cancelled", None):
            runs = FakeApi().runs
            runs[3] = dict(runs[3], conclusion=conclusion)
            self.assertIsNone(ask(FakeApi(runs=runs)), conclusion)

    def test_the_newest_run_of_a_check_decides(self):
        runs = FakeApi().runs
        failed_later = dict(runs[0], id=100, conclusion="failure")
        self.assertIsNone(ask(FakeApi(runs=runs + [failed_later])))
        passed_later = dict(runs[0], id=100)
        runs[0] = dict(runs[0], conclusion="failure")
        self.assertEqual(ask(FakeApi(runs=runs + [passed_later])), HEAD)

    def test_off_a_push_or_without_the_api_everything_runs(self):
        def unreachable(self, path):
            raise OSError("no")
        for env in ({"EVENT": "pull_request"}, {"EVENT": "workflow_dispatch"},
                    {"EVENT": "push", "REPO": "x/y", "GH_TOKEN": "", "SHA": "bad"}):
            self.assertEqual(run_main(env, unreachable), "macos_tested_at=\n", env)


NOW = datetime.datetime(2026, 12, 22, 12, tzinfo=datetime.timezone.utc)


def halves(hours_ago, *conclusions):
    """Main's two macOS halves, started hours_ago before NOW, and beside
    them, as in a real run, jobs that say nothing about macOS's tests."""
    at = (NOW - datetime.timedelta(hours=hours_ago)).strftime("%Y-%m-%dT%H:%M:%SZ")
    return [{"name": n, "conclusion": c, "started_at": at}
            for n, c in [("test (windows-latest 1/2)", "failure"),
                         *zip(MACOS_HALVES, conclusions or ("success", "success")),
                         ("test (macos-latest)", "success")]]


class MainRuns:
    """Main's CI runs, oldest first: (event, jobs); run N is at sha `N`."""

    def __init__(self, *runs):
        self.runs = runs

    def get(self, path):
        if path.startswith("/actions/workflows/ci.yml/runs?branch=main&"):
            return {"workflow_runs": [{"id": i, "event": event, "head_sha": str(i)}
                                      for i, (event, _) in enumerate(self.runs)]}
        return {"jobs": self.runs[int(path.split("/")[3])][1]}


class RecentPass(unittest.TestCase):
    def ask(self, *runs):
        return tested_at.macos_passed_at(MainRuns(*runs), NOW, log=lambda _: None)

    def test_a_pass_stands_for_four_hours(self):
        self.assertEqual(tested_at.MACOS_HOURS, 4)
        self.assertEqual(self.ask(("push", halves(3.9))), "0")
        self.assertEqual(self.ask(("workflow_dispatch", halves(1))), "0")
        self.assertIsNone(self.ask(("push", halves(4))))
        # The half that started first decides.
        self.assertIsNone(self.ask(("push", halves(4.1)[:2] + halves(3.5)[2:])))
        self.assertIsNone(self.ask())

    def test_skipped_halves_do_not_extend_it(self):
        skipped = halves(1, "skipped", "skipped")
        self.assertEqual(self.ask(("push", halves(3)), ("push", skipped), ("push", [])), "0")
        self.assertIsNone(self.ask(("push", halves(5)), ("push", skipped)))

    def test_a_half_that_did_not_pass_last_runs_them_again(self):
        for last in ("failure", "cancelled", "timed_out", "skipped", None):
            self.assertIsNone(self.ask(("push", halves(2)), ("push", halves(1, "success", last))), last)
        self.assertEqual(self.ask(("push", halves(2, "failure", "success")), ("push", halves(1))), "1")

    def test_a_pull_request_from_a_branch_named_main_does_not_count(self):
        self.assertIsNone(self.ask(("pull_request", halves(1))))
        self.assertEqual(self.ask(("push", halves(2)), ("pull_request", halves(1, "failure", "failure"))), "0")

    def test_a_push_uses_it_only_when_the_pull_request_was_not_enough(self):
        now = datetime.datetime.now(datetime.timezone.utc)
        jobs = [dict(j, started_at=now.strftime("%Y-%m-%dT%H:%M:%SZ")) for j in halves(0)]

        def get(self, path):
            api = MainRuns(("push", jobs)) if path.startswith("/actions/") else FakeApi(compare="diverged")
            return api.get(path)
        env = {"REPO": "x/y", "GH_TOKEN": "", "SHA": MAIN}
        self.assertEqual(run_main(dict(env, EVENT="push"), get), "macos_tested_at=0\n")
        for event in ("pull_request", "workflow_dispatch"):
            self.assertEqual(run_main(dict(env, EVENT=event), get), "macos_tested_at=\n", event)


def run_main(env, get):
    """tested_at.main() under env, with Api.get replaced by get; what it
    wrote to GITHUB_OUTPUT. The file is closed while main() writes it, as
    Windows lets no second open() touch a file still held open."""
    import contextlib, io, os, tempfile
    from unittest import mock
    with tempfile.TemporaryDirectory() as folder:
        out = os.path.join(folder, "output")
        with mock.patch.dict(os.environ, dict(env, GITHUB_OUTPUT=out), clear=True), \
                mock.patch.object(tested_at.Api, "get", get), \
                contextlib.redirect_stdout(io.StringIO()):
            tested_at.main()
        with open(out, encoding="utf-8") as handle:
            return handle.read()


class PullRequest(unittest.TestCase):
    """Gates merged main into a head that had passed in full."""

    NEW = "n" * 40

    def ask(self, runs=None, env=None, **over):
        commit = {"parents": [{"sha": HEAD}, {"sha": MAIN}],
                  "author": {"login": tested_at.GATES_ACCOUNT}, "committer": {"login": "web-flow"},
                  "commit": {"verification": {"verified": True}}, **over}
        base = {"EVENT": "pull_request", "FULL": "true", "HEAD": self.NEW, "SHA": "s" * 40, "REPO": "x/y", "GH_TOKEN": ""}

        def get(api, path):
            return commit if path == f"/commits/{self.NEW}" else FakeApi(**({"runs": runs} if runs else {})).get(path)
        return run_main({**base, **(env or {})}, get)

    def test_the_head_befores_macos_tests_stand(self):
        self.assertEqual(self.ask(), f"macos_tested_at={HEAD}\n")

    def test_anything_else_runs_them(self):
        none = "macos_tested_at=\n"
        self.assertEqual(self.ask(env={"FULL": "false"}), none)  # a draft
        self.assertEqual(self.ask(parents=[{"sha": HEAD}]), none)
        self.assertEqual(self.ask(author={"login": "peterhudson"}), none)
        self.assertEqual(self.ask(author=None), none)
        self.assertEqual(self.ask(committer={"login": tested_at.GATES_ACCOUNT}), none)
        self.assertEqual(self.ask(commit={"verification": {"verified": False}}), none)
        # After a second merge, the halves skipped at the head before.
        for run in range(len(REQUIRED_JOBS + MACOS_HALVES)):
            runs = FakeApi().runs
            runs[run] = dict(runs[run], conclusion="skipped")
            self.assertEqual(self.ask(runs), none, runs[run]["name"])


class OnlyOnAPush(unittest.TestCase):
    def run_main(self, env):
        # An API that would name the head: only the event can say no.
        return run_main(env, lambda self, path: FakeApi().get(path))

    def test_the_event_decides_even_when_the_head_passed(self):
        base = {"REPO": "x/y", "GH_TOKEN": "", "SHA": MAIN}
        self.assertEqual(self.run_main(dict(base, EVENT="push")), f"macos_tested_at={HEAD}\n")
        for event in ("pull_request", "workflow_dispatch", ""):
            self.assertEqual(self.run_main(dict(base, EVENT=event)), "macos_tested_at=\n", event)


class Wiring(unittest.TestCase):
    def jobs(self):
        import re
        body = WORKFLOW.split("\njobs:\n", 1)[1]
        parts = re.split(r"(?m)^  ([\w-]+):\n", body)
        return dict(zip(parts[1::2], parts[2::2]))

    def test_only_macos_test_jobs_follow_the_answer(self):
        jobs = self.jobs()
        key = "needs.mode.outputs.macos_tested_at"
        self.assertIn(f"{key} == ''", jobs["test-macos"])
        self.assertIn(f"{key} != ''", jobs["test-macos-result"])
        for name in ("test-windows-build", "test-windows", "test-windows-result", "test-linux-build",
                     "test-linux", "test-linux-result", "mcp-renderer",
                     "quick", "regress"):
            self.assertNotIn(key, jobs[name], name)

    def test_the_mode_job_gives_the_script_its_inputs_and_files(self):
        mode = self.jobs()["mode"]
        for line in ("            .github/ci/tested_at.py\n",
                     "            .github/ci/gates.py\n",
                     "            .github/scripts/release_ci_gate.py\n",
                     "          HEAD: ${{ github.event.pull_request.head.sha }}\n",
                     "          FULL: ${{ steps.mode.outputs.full }}\n",
                     "        run: python3 .github/ci/tested_at.py\n",
                     "          EVENT: ${{ github.event_name }}\n",
                     "          SHA: ${{ github.sha }}\n",
                     "          REPO: ${{ github.repository }}\n",
                     "          GH_TOKEN: ${{ github.token }}\n",
                     "      macos_tested_at: ${{ steps.tested.outputs.macos_tested_at }}\n"):
            self.assertIn(line, mode)
        self.assertIn("        id: tested\n", mode)

    def test_the_skip_says_where_it_was_tested(self):
        self.assertIn('echo "skipped: tested at $TESTED_AT"', self.jobs()["test-macos-result"])


if __name__ == "__main__":
    unittest.main()
