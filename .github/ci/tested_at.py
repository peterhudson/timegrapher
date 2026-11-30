"""Whether main's newest commit was already tested in full: the `mode` job of
ci.yml asks this on each push to main, and macOS's test jobs skip when the
answer is a commit.

A push to main from merging a pull request was tested in full when:
  - exactly one merged pull request names this commit as its merge commit;
  - main's commit before it is an ancestor of the pull request's head, so
    every base the pull request's runs merged the head with was already in
    the head, and what they tested is the head's own tree;
  - this commit's tree is the head's tree; and
  - every one of the eight required checks (release_ci_gate.REQUIRED_JOBS)
    has a completed run with conclusion success on the head, as its newest
    run of that name. "skipped" is not success.

Prints `macos_tested_at=<head sha>`, or `macos_tested_at=` when any of that
fails or the API can't be read: then everything runs, as before. Off a push
(a pull request, a run started by hand) it always prints an empty answer, so
a run by hand on main tests everything. Inputs: EVENT, SHA, REPO, GH_TOKEN.
Offline tests: test_tested_at.py.
"""

import json
import os
import pathlib
import sys
import urllib.request

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1] / "scripts"))
from release_ci_gate import REQUIRED_JOBS  # noqa: E402


class Api:
    def __init__(self, repo, token):
        self.base = f"https://api.github.com/repos/{repo}"
        self.token = token

    def get(self, path):
        request = urllib.request.Request(self.base + path, headers={
            "Accept": "application/vnd.github+json",
            "Authorization": f"Bearer {self.token}",
            "X-GitHub-Api-Version": "2022-11-28",
        })
        with urllib.request.urlopen(request, timeout=30) as response:
            return json.load(response)


def check_runs(api, sha):
    """Every check run on sha (at most 1,000)."""
    runs = []
    for page in range(1, 11):
        payload = api.get(f"/commits/{sha}/check-runs?per_page=100&page={page}")
        rows = payload["check_runs"]
        runs.extend(rows)
        if len(rows) < 100:
            return runs
    raise ValueError("more than 1,000 check runs")


def tested_at(api, sha, log=print):
    """The head of the merged pull request whose full run tested sha's tree,
    or None, with the reason logged."""
    pulls = [p for p in api.get(f"/commits/{sha}/pulls")
             if p.get("merged_at") and p.get("merge_commit_sha") == sha]
    if len(pulls) != 1:
        log(f"{len(pulls)} merged pull requests name {sha} as their merge commit")
        return None
    pull = pulls[0]
    head = pull["head"]["sha"]
    log(f"#{pull['number']}, head {head}")
    commit = api.get(f"/commits/{sha}")
    parents = [p["sha"] for p in commit["parents"]]
    if not parents:
        log("no parent commit")
        return None
    compare = api.get(f"/compare/{parents[0]}...{head}")
    if compare.get("status") not in ("ahead", "identical"):
        log(f"main before the merge ({parents[0]}) is not in the head: {compare.get('status')}")
        return None
    tree = commit["commit"]["tree"]["sha"]
    head_tree = api.get(f"/commits/{head}")["commit"]["tree"]["sha"]
    if tree != head_tree:
        log(f"tree {tree} is not the head's {head_tree}")
        return None
    newest = {}
    for run in check_runs(api, head):
        name = run.get("name")
        if name in REQUIRED_JOBS and (name not in newest or run["id"] > newest[name]["id"]):
            newest[name] = run
    for name in REQUIRED_JOBS:
        run = newest.get(name)
        if not run or run.get("status") != "completed" or run.get("conclusion") != "success":
            got = run and f"{run.get('status')}/{run.get('conclusion')}"
            log(f"{name} at the head: {got}")
            return None
    log(f"all {len(REQUIRED_JOBS)} required checks passed at the head, whose tree this is")
    return head


def main():
    answer = None
    if os.environ.get("EVENT") == "push":
        try:
            answer = tested_at(Api(os.environ["REPO"], os.environ["GH_TOKEN"]),
                               os.environ["SHA"])
        except Exception as error:  # a question about history never fails CI
            print(f"Could not tell ({error!r}); everything runs.")
            answer = None
    line = f"macos_tested_at={answer or ''}"
    print(line)
    out = os.environ.get("GITHUB_OUTPUT")
    if out:
        with open(out, "a", encoding="utf-8") as handle:
            handle.write(line + "\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
