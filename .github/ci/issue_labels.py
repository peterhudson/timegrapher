"""Check an issue's labels against the label schema (docs/developer/labels.md).

  issue_labels.py          Reads ISSUE (number), ACTION (the issues event's
                           action), REPOSITORY and GITHUB_TOKEN.

Run by .github/workflows/issue-labels.yml on every issue opened, reopened,
closed, labelled or unlabelled. It reads the issue's labels live from the API,
so runs that queue behind each other judge the labels as they are now.

- An issue opened by a person (any account but the maintainer's, which the
  agents use, or a bot) gets `needs-triage`, and nothing is asked of them.
  While `needs-triage` is on, nothing else is checked. Once someone removes
  it (the issue's timeline shows that), the issue is checked like any other.
- Any other issue must carry a complete set. If a group is missing or wrong
  it gets `needs-labels`, and the run's summary lists what is wrong. Once the
  set is complete, `needs-labels` comes off.
- A bug closed as completed gets `origin:regression` when a pull request that
  closes it says "Introduced by #N".

It never comments, so the maintainer is not notified.
"""

import json
import os
import re
import sys
import urllib.parse
import urllib.request

AGENT_ACCOUNTS = {"peterhudson"}
NEEDS_LABELS = "needs-labels"
NEEDS_TRIAGE = "needs-triage"
REGRESSION = "origin:regression"
CLOSES = re.compile(r"\b(?:close[sd]?|fix(?:e[sd])?|resolve[sd]?):? #(\d+)", re.I)
# A line of its own, in a list or in bold too: "Introduced by #12 (#34)". Only
# with its capital, so a sentence wrapped at "introduced by" isn't one.
INTRODUCED = re.compile(r"^[ \t>*_-]*Introduced by #\d+(.*)$", re.M)
NAMED = re.compile(r"\(#\d+(?:, #\d+)*\)")
TIMELINE_PAGES = 5


def group(labels, prefix):
    return sorted(name for name in labels if name.startswith(prefix + ":"))


def problems(labels):
    """What is wrong with this set of label names, in words; empty when complete."""
    out = []
    types = group(labels, "type")
    if len(types) != 1:
        out.append(f"needs exactly one type: label (has {len(types)})")
    if not group(labels, "area"):
        out.append("needs at least one area: label")
    bug = types == ["type:bug"]
    founds = group(labels, "found")
    if bug and len(founds) != 1:
        out.append(f"a bug needs exactly one found: label (has {len(founds)})")
    if founds and not bug:
        out.append("found: goes only on a type:bug issue")
    return out


def is_agent(user):
    return user.get("login") in AGENT_ACCOUNTS or user.get("type") == "Bot"


def plan(user, labels, triaged, regression=False):
    """(labels to add, labels to remove, problems found).

    `regression`: a pull request that fixed it says "Introduced by #N".
    Decided from the author and the issue's state, never from which event
    started the run: a form issue fires `opened` and one `labeled` per label,
    and the per-issue concurrency group can drop any of those runs."""
    if not is_agent(user) and not triaged:
        return ([] if NEEDS_TRIAGE in labels else [NEEDS_TRIAGE]), [], []
    if NEEDS_TRIAGE in labels:
        return [], [], []
    found = problems(labels)
    add = [REGRESSION] if regression and REGRESSION not in labels else []
    if found and NEEDS_LABELS not in labels:
        add.append(NEEDS_LABELS)
    remove = [NEEDS_LABELS] if not found and NEEDS_LABELS in labels else []
    return add, remove, found


def was_triaged(events):
    """True once someone has taken `needs-triage` off the issue."""
    return any(event.get("event") == "unlabeled"
               and (event.get("label") or {}).get("name") == NEEDS_TRIAGE
               for event in events)


def says_introduced(body, number):
    """True when this pull request closes the issue and says which one broke it.

    The line can name the issues it means, as in "Introduced by #12 (#34)".
    With none named it means the one issue closed; of several, it can't be
    told which."""
    closes = set(CLOSES.findall(body))
    if str(number) not in closes:
        return False
    for rest in INTRODUCED.findall(body):
        named = re.findall(r"\d+", " ".join(NAMED.findall(rest)))
        if str(number) in named or not named and len(closes) == 1:
            return True
    return False


def is_regression(events, number):
    """True when a pull request that fixed the issue says "Introduced by #N".

    One that never merged counts only from the agents: its commits can reach
    main in another's landing."""
    for event in events:
        pr = (event.get("source") or {}).get("issue") or {}
        if event.get("event") != "cross-referenced" or "pull_request" not in pr:
            continue
        if not is_agent(pr.get("user") or {}) and not pr["pull_request"].get("merged_at"):
            continue
        if says_introduced(pr.get("body") or "", number):
            return True
    return False


class Api:
    def __init__(self, repository, token):
        self.base = f"https://api.github.com/repos/{repository}"
        self.token = token

    def request(self, method, path, body=None):
        data = None if body is None else json.dumps(body).encode()
        request = urllib.request.Request(self.base + path, data=data, method=method, headers={
            "Accept": "application/vnd.github+json",
            "Authorization": f"Bearer {self.token}",
            "X-GitHub-Api-Version": "2022-11-28",
        })
        with urllib.request.urlopen(request, timeout=30) as response:
            raw = response.read()
            return json.loads(raw) if raw else None


def main():
    number = int(os.environ["ISSUE"])
    action = os.environ["ACTION"]
    api = Api(os.environ["REPOSITORY"], os.environ["GITHUB_TOKEN"])
    issue = api.request("GET", f"/issues/{number}")
    labels = {label["name"] for label in issue.get("labels", [])}
    user = issue.get("user") or {}
    events = []
    # Issues closed before 2022 have no reason.
    fixed = ("type:bug" in labels and issue.get("state") == "closed"
             and issue.get("state_reason") in (None, "completed"))
    if fixed or not is_agent(user):
        for page in range(1, TIMELINE_PAGES + 1):
            batch = api.request("GET", f"/issues/{number}/timeline?per_page=100&page={page}") or []
            events += batch
            if len(batch) < 100:
                break
    add, remove, found = plan(user, labels, was_triaged(events),
                              fixed and is_regression(events, number))
    if add:
        api.request("POST", f"/issues/{number}/labels", {"labels": add})
    for name in remove:
        api.request("DELETE", f"/issues/{number}/labels/{urllib.parse.quote(name, safe='')}")
    lines = [f"#{number} ({action}): " + ("labels complete" if not found else "; ".join(found))]
    if add or remove:
        lines.append(f"added {add or 'nothing'}, removed {remove or 'nothing'}")
    print("\n".join(lines))
    summary = os.environ.get("GITHUB_STEP_SUMMARY")
    if summary:
        with open(summary, "a", encoding="utf-8") as out:
            out.write("\n\n".join(lines) + "\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
