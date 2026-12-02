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

It never comments, so the maintainer is not notified.
"""

import json
import os
import sys
import urllib.parse
import urllib.request

AGENT_ACCOUNTS = {"peterhudson"}
NEEDS_LABELS = "needs-labels"
NEEDS_TRIAGE = "needs-triage"
TIMELINE_PAGES = 5


def group(labels, prefix):
    return sorted(name for name in labels if name.startswith(prefix + ":"))


def problems(labels, state, state_reason, has_fix_pr):
    """What is wrong with this set of label names, in words; empty when complete."""
    out = []
    types = group(labels, "type")
    if len(types) != 1:
        out.append(f"needs exactly one type: label (has {len(types)})")
    if not group(labels, "area"):
        out.append("needs at least one area: label")
    bug = types == ["type:bug"]
    founds = group(labels, "found")
    origins = group(labels, "origin")
    if bug and len(founds) != 1:
        out.append(f"a bug needs exactly one found: label (has {len(founds)})")
    if founds and not bug:
        out.append("found: goes only on a type:bug issue")
    if origins and not bug:
        out.append("origin: goes only on a type:bug issue")
    elif bug and len(origins) > 1:
        out.append(f"a bug takes one origin: label (has {len(origins)})")
    elif bug and state == "closed":
        completed = state_reason in (None, "completed")  # issues closed before 2022 have none
        if completed and not origins:
            out.append("a bug closed as completed needs its origin: label")
        if not completed and origins:
            out.append("a bug closed as not planned or duplicate takes no origin: label")
    elif bug and origins and not has_fix_pr:
        out.append("origin: is set by the fixer, once a pull request for the fix exists")
    return out


def is_agent(user):
    return user.get("login") in AGENT_ACCOUNTS or user.get("type") == "Bot"


def plan(user, labels, state, state_reason, has_fix_pr, triaged):
    """(labels to add, labels to remove, problems found).

    Decided from the author and the issue's state, never from which event
    started the run: a form issue fires `opened` and one `labeled` per label,
    and the per-issue concurrency group can drop any of those runs."""
    if not is_agent(user) and not triaged:
        return ([] if NEEDS_TRIAGE in labels else [NEEDS_TRIAGE]), [], []
    if NEEDS_TRIAGE in labels:
        return [], [], []
    found = problems(labels, state, state_reason, has_fix_pr)
    if found and NEEDS_LABELS not in labels:
        return [NEEDS_LABELS], [], found
    if not found and NEEDS_LABELS in labels:
        return [], [NEEDS_LABELS], found
    return [], [], found


def was_triaged(events):
    """True once someone has taken `needs-triage` off the issue."""
    return any(event.get("event") == "unlabeled"
               and (event.get("label") or {}).get("name") == NEEDS_TRIAGE
               for event in events)


def cites_a_pr(events):
    """True when a pull request has referenced the issue (e.g. "Closes #N")."""
    return any(event.get("event") == "cross-referenced"
               and "pull_request" in ((event.get("source") or {}).get("issue") or {})
               for event in events)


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
    if not is_agent(user) or "type:bug" in labels and group(labels, "origin"):
        for page in range(1, TIMELINE_PAGES + 1):
            batch = api.request("GET", f"/issues/{number}/timeline?per_page=100&page={page}") or []
            events += batch
            if len(batch) < 100:
                break
    add, remove, found = plan(user, labels, issue.get("state"), issue.get("state_reason"),
                              cites_a_pr(events), was_triaged(events))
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
