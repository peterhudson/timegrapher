"""Whether a run can skip macOS's test jobs: the `mode` job of ci.yml asks
this on each push to main and each full run of a pull request, and they skip
when the answer is a commit.

On a push to main the answer is the merged pull request's head when it was
tested in full (below), or else main's commit where macOS's three test
jobs last ran, when they started under MACOS_HOURS ago and passed. GitHub gives this account
five Macs at once, and every pull request runs its own macOS tests before it
merges. A job that failed or was cancelled on main is run again at the next
push.

A push to main from merging a pull request was tested in full when:
  - exactly one merged pull request names this commit as its merge commit;
  - main's commit before it is an ancestor of the pull request's head, so
    every base the pull request's runs merged the head with was already in
    the head, and what they tested is the head's own tree;
  - this commit's tree is the head's tree; and
  - the head passed in full: every one of the eight required checks
    (release_ci_gate.REQUIRED_JOBS) and both of macOS's test jobs has a
    completed run with conclusion success on it, as its newest run of that
    name. "skipped" is not success.

On a pull request the answer is the head before, when the head is a merge of
main that Gates made (gates.py) and the head before passed in full. Git merged
the two without a conflict, and every other job runs again on the result.
From 1 to 23 Dec, 199 full runs followed such merges made by hand: four
failed on macOS alone, and none of those was fixed by fitting the pull
request to what main had brought.
A second merge on top runs macOS's tests again, as their jobs skipped at
the head before.

Prints `macos_tested_at=<sha>`, or `macos_tested_at=` when neither pass
stands or the API can't be read: then everything runs. A draft's run and a
run started by hand always get an empty answer, so a run by hand on main
tests everything. Inputs: EVENT, SHA, HEAD and FULL (a pull request's), REPO,
GH_TOKEN.
Offline tests: test_tested_at.py.
"""

import datetime
import json
import os
import pathlib
import sys
import urllib.request

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1] / "scripts"))
from gates import GATES_ACCOUNT  # noqa: E402
from release_ci_gate import MACOS_JOBS, REQUIRED_JOBS  # noqa: E402

# macOS's test jobs on a pull request; main has three (MACOS_JOBS).
PULL_REQUEST_MACOS_JOBS = ("test (macos-latest 1/2)", "test (macos-latest 2/2)")

# How long a pass of macOS's test jobs on main stands for later pushes.
MACOS_HOURS = 4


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


def passed_in_full(api, head, log=print):
    """Whether every required check, and both macOS jobs, passed at head."""
    names = REQUIRED_JOBS + PULL_REQUEST_MACOS_JOBS
    newest = {}
    for run in check_runs(api, head):
        name = run.get("name")
        if name in names and (name not in newest or run["id"] > newest[name]["id"]):
            newest[name] = run
    for name in names:
        run = newest.get(name)
        if not run or run.get("status") != "completed" or run.get("conclusion") != "success":
            got = run and f"{run.get('status')}/{run.get('conclusion')}"
            log(f"{name} at {head}: {got}")
            return False
    log(f"all {len(REQUIRED_JOBS)} required checks passed at {head}, macOS's tests among them")
    return True


def tested_before_main(api, head, log=print):
    """The head before, when `head` is Gates's merge of main into it and it
    passed in full; else None, with the reason logged. GitHub signs a commit
    it makes for an app and names the app as its author, so no push can pass
    for one."""
    commit = api.get(f"/commits/{head}")
    if not (len(commit["parents"]) == 2
            and (commit.get("author") or {}).get("login") == GATES_ACCOUNT
            and (commit.get("committer") or {}).get("login") == "web-flow"
            and commit["commit"]["verification"]["verified"]):
        log(f"{head} is not a merge of main that Gates made")
        return None
    before = commit["parents"][0]["sha"]
    return before if passed_in_full(api, before, log) else None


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
    return head if passed_in_full(api, head, log) else None


def macos_passed_at(api, now, log=print):
    """The main commit where macOS's test jobs last ran, when all three started
    under MACOS_HOURS before `now` and passed; else None, with the reason
    logged."""
    since = now - datetime.timedelta(hours=MACOS_HOURS)
    # A run can wait behind main's one before, so look back further than its
    # tests may have started. Newest first.
    created = (since - datetime.timedelta(hours=MACOS_HOURS)).strftime("%Y-%m-%dT%H:%M:%SZ")
    runs = api.get("/actions/workflows/ci.yml/runs?branch=main&per_page=100"
                   f"&created=%3E%3D{created}")["workflow_runs"]
    for run in sorted(runs, key=lambda r: r["id"], reverse=True):
        if run["event"] not in ("push", "workflow_dispatch"):
            continue
        jobs = api.get(f"/actions/runs/{run['id']}/jobs?per_page=100")["jobs"]
        macos = [j for j in jobs if j["name"] in MACOS_JOBS and j["conclusion"] != "skipped"]
        if not macos:
            continue
        passed = sorted(j["name"] for j in macos if j["conclusion"] == "success")
        if passed != sorted(MACOS_JOBS):
            log(f"macOS's jobs did not all pass in main's run {run['id']}")
            return None
        started = min(datetime.datetime.fromisoformat(j["started_at"].replace("Z", "+00:00"))
                      for j in macos)
        if started <= since:
            break
        log(f"macOS's jobs passed on main at {run['head_sha']}, started {started}")
        return run["head_sha"]
    log(f"macOS's jobs have not run on main in the last {MACOS_HOURS} hours")
    return None


def main():
    answer = None
    event = os.environ.get("EVENT")
    try:
        if event == "push":
            api = Api(os.environ["REPO"], os.environ["GH_TOKEN"])
            answer = (tested_at(api, os.environ["SHA"])
                      or macos_passed_at(api, datetime.datetime.now(datetime.timezone.utc)))
        elif event == "pull_request" and os.environ.get("FULL") == "true":
            api = Api(os.environ["REPO"], os.environ["GH_TOKEN"])
            answer = tested_before_main(api, os.environ["HEAD"])
    except Exception as error:  # a question about history never fails CI
        print(f"Could not tell ({error!r}); everything runs.")
    line = f"macos_tested_at={answer or ''}"
    print(line)
    out = os.environ.get("GITHUB_OUTPUT")
    if out:
        with open(out, "a", encoding="utf-8") as handle:
            handle.write(line + "\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
