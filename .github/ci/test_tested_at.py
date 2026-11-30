"""Offline tests of tested_at.py, the rule that skips macOS's test jobs on a
push to main whose tree a pull request's full run already tested; and of
ci.yml's wiring of it. No network or git."""

import pathlib
import sys
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import tested_at  # noqa: E402
from tested_at import REQUIRED_JOBS  # noqa: E402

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
            for i, n in enumerate(REQUIRED_JOBS)])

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
        for missing in REQUIRED_JOBS:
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
        # macOS's build job too (#2691): a skipped run builds nothing.
        self.assertIn(f"{key} == ''", jobs["build-macos"])
        self.assertIn(f"{key} != ''", jobs["test-macos-result"])
        for name in ("test", "test-linux", "test-linux-result", "mcp-renderer",
                     "quick", "regress"):
            self.assertNotIn(key, jobs[name], name)

    def test_the_mode_job_gives_the_script_its_inputs_and_files(self):
        mode = self.jobs()["mode"]
        for line in ("            .github/ci/tested_at.py\n",
                     "            .github/scripts/release_ci_gate.py\n",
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
