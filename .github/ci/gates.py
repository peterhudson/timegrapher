"""The gates check, and the automatic mark-ready and merge (agents#64).

  gates.py     Reads REPOSITORY, GITHUB_TOKEN (or GATES_APP_ID and
               GATES_APP_KEY, from which it makes the app's token), PR (the
               event's pull request numbers, if any), ALL (1: every open
               pull request to main), AUTO_MERGE (off, ready or on),
               MERGE_LOG ("<repo>#<issue>", in the same owner's account).
               Every open pull request
               to main with the slot label is looked at on every run.

Run by .github/workflows/gates.yml. It reads only the API: it never checks
out, builds or runs a pull request's code, and reads no pull request text but
the comments of AGENT_ACCOUNT, which the agents post from.

For each open pull request to main it works out:

1. **Which gates it needs.** Code review always. A gate whose role has posted
   a verdict on the pull request at any head, a gate named by a `gate:<role>`
   label, and a gate whose files the pull request touches (PATH_GATES) are
   needed too. A `no-gate:<role>` label takes away a path gate only. Any
   other gate that has not posted is not waited for.
2. **Each gate's verdict at the current head**, from the verdict comments
   (`**<Kind> at <sha7>: CLEAR|HOLD** (Name N)`, as docs/developer/gates.md
   sets out). The latest verdict a role posted at the head counts; a line
   with HOLD anywhere in it reads as HOLD. The code reviewer's "CLEAR
   carried for all gates from <old> at <new>" carries every other gate that
   was CLEAR at <old>; its "CI-fix delta from <old>" CLEAR does the same,
   except for the gates its first line names. A carry naming no old head carries
   nothing. When this script has merged main in (below), its own comment
   carries every gate, code review included, that was CLEAR before.
3. A commit status, `gates`, on the head: success when every needed gate is
   CLEAR there, failure when one is HOLD, pending otherwise. Its description
   names each gate and the next step.

Then, when AUTO_MERGE allows it and the pull request has the `slot` label
(the coordinator's pacing), from the same repository:

- a draft whose gates are all CLEAR is marked ready, which starts full CI. If
  main's changes would stop its merge (the rule below), main is merged in
  first, so that full CI doesn't run on a head that can't merge (#3785);
- a ready one is merged at its head once its gates are all CLEAR, every
  required check on main's ruleset has concluded success there (skipped is
  not success), GitHub says it is mergeable and clean, and main has changed
  none of its files (PLAIN_DOCS aside) and no `.github/ci` baseline since
  its merge base (docs/developer/gates.md, "Behind main"). Each merge is logged on the pull
  request and on the MERGE_LOG issue;
- one that only main's changes hold up gets main merged in, when git merges
  it without a conflict. CI then runs again at the new head, with macOS's
  tests standing from the head before (tested_at.py).

One whose gates are all CLEAR and that conflicts with main says so in its
status, draft or ready: GitHub starts no CI run on it until main is merged in by hand.
"""

import base64
import json
import os
import re
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request

API = "https://api.github.com"
SLOT = "slot"
# The account the agents post verdicts from. Named, not read from the
# repository's owner, which can be an organization.
AGENT_ACCOUNT = "peterhudson"
# This script's own account: the repository's GitHub App.
GATES_ACCOUNT = "opentimegrapher-gates[bot]"

# Role names, as gates sign their verdicts, and the gate each one is.
ROLES = {
    "Trevor": "code",
    "Vernon": "code",
    "Norm": "norm",
    "Walter": "walter",
    "Hugh": "hugh",
    "Felix": "felix",
    "Max": "max",
    "Gus": "gus",
    "Paul": "paul",
    "Harold": "harold",
}
GATE_NAMES = {
    "code": "Code review",
    "norm": "Norm",
    "walter": "Walter",
    "hugh": "Hugh",
    "felix": "Felix",
    "max": "Max",
    "gus": "Gus",
    "paul": "Paul",
    "harold": "Harold",
}
GATE_LABEL_NAMES = {gate: gate for gate in GATE_NAMES if gate != "code"}

# A pull request that touches one of these needs that gate, unless it has
# the `no-gate:<gate>` label. Norm checks core's sources, where every figure
# is computed; Walter walks what the app draws; Max checks what the CLI and
# the MCP server say, and the docs agents read.
PATH_GATES = {
    "norm": ("crates/timegrapher-core/src/",),
    "walter": ("crates/timegrapher-app/src/",),
    "max": (
        "crates/timegrapher-cli/",
        "crates/timegrapher-mcp/",
        "skills/",
        "docs/reference/agent-interface.md",
    ),
}

# Used only if main's ruleset cannot be read.
DEFAULT_REQUIRED_CHECKS = (
    "mcp-renderer",
    "test (ubuntu-24.04)",
    "test (macos-latest)",
    "test (windows-latest 1/2)",
    "test (windows-latest 2/2)",
    "regress (app)",
    "regress (engine)",
    "regress (mcp)",
)

# Markdown that main and a pull request may both have changed: no test and no
# link check reads these pages (held to the tree by test_gates.py), and most
# pull requests edit the first.
PLAIN_DOCS = ("docs/reference/app.md", "docs/developer/")

CONFLICT = "conflict: merge main by hand"

COMPARE_FILE_CAP = 300  # the compare API lists at most this many files

SPEAKER_LEAD = re.compile(r"^\s*([A-Z][a-z]+) \d+:")
SPEAKER_PAREN = re.compile(r"\(([A-Z][a-z]+) \d+")
SPEAKER_ANY = re.compile(r"\b([A-Z][a-z]+) \d+\b")
BOLD = re.compile(r"\*\*(.+?)\*\*")
VERDICT_WORD = re.compile(r"\b(CLEAR|HOLD)\b")
SHA_AT = re.compile(r"\bat\s+`?([0-9a-f]{7,40})\b")
SHA_TO = re.compile(r"\bto\s+`?([0-9a-f]{7,40})\b")
SHA_FROM = re.compile(r"\bfrom\s+`?([0-9a-f]{7,40})\b")
MAIN_MERGED = re.compile(r"^Gates: merged main in at ([0-9a-f]{40}), from ([0-9a-f]{40})\.")
LEAD_VERDICT = re.compile(r"^\s*[A-Z][a-z]+ \d+:\s*(CLEAR|HOLD)\b")


def speaker(line):
    """The role name a verdict line is signed with, or None."""
    for pattern in (SPEAKER_LEAD, SPEAKER_PAREN, SPEAKER_ANY):
        match = pattern.search(line)
        if match:
            return match.group(1)
    return None


def parse_verdict(body):
    """Read a verdict comment's first line.

    Returns a dict with gate, verdict (CLEAR or HOLD), sha (as written, 7 to
    40 hex), kind ("own", "carry_all" or "ci_delta") and body, or None when
    the comment is not a gate's verdict.
    """
    line = (body or "").strip().split("\n", 1)[0]
    who = speaker(line)
    gate = ROLES.get(who or "")
    if gate is None:
        return None
    segment = None
    for bold in BOLD.findall(line):
        if VERDICT_WORD.search(bold):
            segment = bold
            break
    if segment is None:
        if not LEAD_VERDICT.search(line):
            return None
        segment = line
    # A line that says HOLD anywhere ("CLEAR → HOLD", "my CLEAR is
    # withdrawn; HOLD") reads as HOLD: when in doubt, wait.
    verdict = "HOLD" if re.search(r"\bHOLD\b", line) else "CLEAR"
    sha = None
    for text in (segment, line):
        for pattern in (SHA_AT, SHA_TO):
            match = pattern.search(text)
            if match:
                sha = match.group(1)
                break
        if sha:
            break
    if sha is None:
        return None
    kind = "own"
    lower = line.lower()
    if gate == "code" and verdict == "CLEAR":
        if "carried for all gates" in lower:
            kind = "carry_all"
        elif "ci-fix delta" in lower:
            kind = "ci_delta"
    match = SHA_FROM.search(line)
    source = match.group(1) if match else None
    return {"gate": gate, "verdict": verdict, "sha": sha, "kind": kind, "from": source, "body": body or ""}


def named_gates(text):
    """The gates whose role names appear in a piece of text."""
    return {gate for name, gate in ROLES.items() if re.search(rf"\b{name}\b", text)}


def trusted_verdicts(comments, account):
    """Verdicts from the agents' account, and this script's own merges of
    main (kind "main_merged", no gate), oldest first."""
    out = []
    for comment in sorted(comments, key=lambda c: (c["created_at"], c.get("id", 0))):
        login = (comment.get("user") or {}).get("login")
        if login == GATES_ACCOUNT:
            merged = MAIN_MERGED.match(comment.get("body") or "")
            if merged:
                out.append({"gate": None, "sha": merged[1], "kind": "main_merged", "from": merged[2]})
            continue
        if login != account:
            continue
        verdict = parse_verdict(comment.get("body"))
        if verdict:
            verdict["at"] = comment["created_at"]
            out.append(verdict)
    return out


def same_commit(a, b):
    """Two shas as written (7 to 40 hex) name the same commit."""
    return a.startswith(b) or b.startswith(a)


def gates_at_head(verdicts, head):
    """Each gate's verdict at this head, and every gate that ever posted one.

    Returns (at_head, posted): at_head maps a gate to "CLEAR" or "HOLD";
    posted is the set of gates with any verdict on the pull request.

    A carry ("CLEAR carried for all gates from <old> at <new>", or a CI-fix
    delta "from <old>") says the new head is the old one plus main, or plus a
    CI fix, and nothing else. So it carries a gate only when that gate's
    verdict at <old> (its own, or carried there) was CLEAR; a carry that
    names no old head carries nothing, and a carry never overrides a gate's
    own verdict at the new head, whenever it was posted. This script's own
    merge of main carries code review too, by the same rule. A verdict that a
    gate posts afterwards at the head merged from counts at the new head as
    well, as the gate may not know that the head moved; only a CLEAR there
    leaves the gate's own HOLD at the new head standing.
    """
    history = {}  # gate -> [(sha as written, verdict)], oldest first
    own = {}  # gate -> [(sha as written, verdict)] it posted itself
    merged = []  # (head merged from, new head) of this script's merges of main
    posted = set()

    def verdict_at(gate, sha):
        found = None
        for written, verdict in history.get(gate, []):
            if same_commit(written, sha):
                found = verdict
        return found

    for v in verdicts:
        if v["gate"]:
            posted.add(v["gate"])
            history.setdefault(v["gate"], []).append((v["sha"], v["verdict"]))
            own.setdefault(v["gate"], []).append((v["sha"], v["verdict"]))
            at = v["sha"]
            for source, new in merged:
                if same_commit(source, at):
                    at = new
                    there = [verdict for sha, verdict in own[v["gate"]] if same_commit(sha, new)]
                    if there[-1:] != ["HOLD"]:
                        history[v["gate"]].append((new, v["verdict"]))
        else:
            merged.append((v["from"], v["sha"]))
        if v["kind"] in ("carry_all", "ci_delta", "main_merged") and v["from"]:
            skip = {"code"} if v["gate"] else set()
            if v["kind"] == "ci_delta":
                skip |= named_gates(v["body"].strip().split("\n", 1)[0])
            for gate in list(history):
                if gate in skip:
                    continue
                # A gate's own verdict at the new head is never overridden.
                if any(same_commit(sha, v["sha"]) for sha, _ in own.get(gate, [])):
                    continue
                if verdict_at(gate, v["from"]) == "CLEAR":
                    history[gate].append((v["sha"], "CLEAR"))
    at_head = {}
    for gate in history:
        verdict = verdict_at(gate, head)
        if verdict:
            at_head[gate] = verdict
    return at_head, posted


def required_gates(labels, posted, files):
    """The gates this pull request needs."""
    need = {"code"} | set(posted)
    for gate in GATE_LABEL_NAMES:
        if f"gate:{gate}" in labels:
            need.add(gate)
    for gate, prefixes in PATH_GATES.items():
        if f"no-gate:{gate}" in labels:
            continue
        if any(path.startswith(prefixes) for path in files):
            need.add(gate)
    return need


def gate_state(need, at_head):
    """(state, per-gate words) for the gates status."""
    order = sorted(need, key=lambda g: list(GATE_NAMES).index(g))
    parts = []
    held = False
    waiting = False
    for gate in order:
        verdict = at_head.get(gate)
        if verdict == "CLEAR":
            parts.append(f"{GATE_NAMES[gate]} CLEAR")
        elif verdict == "HOLD":
            parts.append(f"{GATE_NAMES[gate]} HOLD")
            held = True
        else:
            parts.append(f"{GATE_NAMES[gate]} waiting")
            waiting = True
    state = "failure" if held else ("pending" if waiting else "success")
    return state, parts


def checks_state(check_runs, required):
    """(all success, missing or failing names) for the required checks at a head.

    The newest run of each name counts. Skipped, neutral or a run still going
    is not success.
    """
    newest = {}
    for run in check_runs:
        name = run.get("name")
        if name not in required:
            continue
        key = (run.get("started_at") or "", run.get("id", 0))
        if name not in newest or key > newest[name][0]:
            newest[name] = (key, run)
    bad = []
    for name in required:
        run = newest.get(name, (None, None))[1]
        if run is None or run.get("status") != "completed" or run.get("conclusion") != "success":
            bad.append(name)
    return not bad, bad


def plain_doc(path):
    return path.endswith(".md") and path.startswith(PLAIN_DOCS)


def behind_main_problems(pr_files, main_files, truncated):
    """Why main's changes since the merge base stop a merge; empty if none."""
    if truncated:
        return [f"main changed more than {COMPARE_FILE_CAP} files since the base"]
    out = sorted(f for f in set(pr_files) & set(main_files) if not plain_doc(f))
    out += sorted(
        f for f in main_files if f.startswith(".github/ci/") and "baseline" in f and f not in out
    )
    return out


def mode(value):
    value = (value or "").strip().lower()
    return value if value in ("ready", "on") else "off"


def plan(pr, gates, checks_ok, checks_bad, behind, mergeable_state, auto):
    """What to do with one pull request: (action, words for the status).

    action is "ready", "merge", "update" (merge main in) or None.
    """
    labels = {l["name"] for l in pr["labels"]}
    same_repo = pr["head"]["repo"] and pr["head"]["repo"]["full_name"] == pr["base"]["repo"]["full_name"]
    if gates != "success":
        return None, ""
    if pr.get("mergeable") is False:
        return None, CONFLICT
    if pr["draft"]:
        if SLOT not in labels:
            return None, "next: slot label"
        if auto == "off" or not same_repo:
            return None, "auto off" if auto == "off" else "fork: by hand"
        if not behind:
            return "ready", "marking ready"
    elif not checks_ok:
        return None, f"CI: {len(checks_bad)} of the required checks not green yet"
    if behind:
        files = ", ".join(behind)[:60]
        if SLOT in labels and auto == "on" and same_repo:
            return "update", "merging main in: " + files
        return None, "merge main first: " + files
    if mergeable_state != "clean":
        return None, f"GitHub says {mergeable_state}"
    if SLOT not in labels:
        return None, "next: slot label"
    if auto != "on" or not same_repo:
        return None, "auto merge off" if auto != "on" else "fork: by hand"
    return "merge", "merging"


def describe(parts, note):
    text = ", ".join(parts)
    if note:
        text += " · " + note
    return text if len(text) <= 140 else text[:139] + "…"


# ---------------------------------------------------------------- the API


class Api:
    def __init__(self, token):
        self.token = token

    def call(self, method, path, body=None, accept="application/vnd.github+json"):
        url = path if path.startswith("http") else API + path
        data = json.dumps(body).encode() if body is not None else None
        req = urllib.request.Request(url, data=data, method=method)
        req.add_header("Authorization", f"Bearer {self.token}")
        req.add_header("Accept", accept)
        req.add_header("X-GitHub-Api-Version", "2022-11-28")
        if data is not None:
            req.add_header("Content-Type", "application/json")
        with urllib.request.urlopen(req, timeout=30) as resp:
            raw = resp.read()
        return json.loads(raw) if raw else None

    def get(self, path):
        return self.call("GET", path)

    def pages(self, path, key=None, limit=10):
        out = []
        sep = "&" if "?" in path else "?"
        for page in range(1, limit + 1):
            got = self.get(f"{path}{sep}per_page=100&page={page}")
            items = got[key] if key else got
            out += items
            if len(items) < 100:
                break
        return out


def app_jwt(app_id, key_pem, now=None):
    """The app's JSON web token, signed RS256 with openssl (no third-party action)."""

    def b64(data):
        return base64.urlsafe_b64encode(data).rstrip(b"=").decode()

    now = int(time.time()) if now is None else now
    header = b64(json.dumps({"alg": "RS256", "typ": "JWT"}).encode())
    claims = b64(json.dumps({"iat": now - 60, "exp": now + 540, "iss": str(app_id)}).encode())
    signing = f"{header}.{claims}".encode()
    fd, key_path = tempfile.mkstemp(dir=os.environ.get("RUNNER_TEMP"))
    try:
        with os.fdopen(fd, "w") as f:
            f.write(key_pem)
        sig = subprocess.run(
            ["openssl", "dgst", "-sha256", "-sign", key_path],
            input=signing,
            capture_output=True,
            check=True,
        ).stdout
    finally:
        os.unlink(key_path)
    return f"{header}.{claims}.{b64(sig)}"


def app_token(app_id, key_pem, repository):
    """An installation token for the app, for this repository's installation."""
    jwt = Api(app_jwt(app_id, key_pem))
    installation = jwt.get(f"/repos/{repository}/installation")
    token = jwt.call("POST", f"/app/installations/{installation['id']}/access_tokens", {})
    return token["token"]


def merge_main_in(api, repo, pr, main_sha):
    """Merge main into the pull request's branch, on GitHub's side: (new head,
    words for the status). No new head when GitHub refuses, or when the branch
    had moved on from the head looked at, whose checks and verdicts then say
    nothing."""
    head = pr["head"]["sha"]
    try:
        made = api.call(
            "POST",
            f"/repos/{repo}/merges",
            {"base": pr["head"]["ref"], "head": main_sha, "commit_message": f"Merge main into #{pr['number']}"},
        )
    except urllib.error.HTTPError as err:
        if err.code == 409:
            return None, CONFLICT
        print(f"#{pr['number']}: merging main in: {err.code} {err.read().decode(errors='replace')[:300]}")
        return None, f"merging main in refused ({err.code}): merge it by hand"
    if made is None or [p["sha"] for p in made["parents"]] != [head, main_sha]:
        return None, "a push landed while main was merged in"
    return made["sha"], f"merged main in as {made['sha'][:7]}"


def required_checks(api, repo):
    try:
        rules = api.get(f"/repos/{repo}/rules/branches/main")
        names = [
            c["context"]
            for r in rules
            if r["type"] == "required_status_checks"
            for c in r["parameters"]["required_status_checks"]
        ]
        if names:
            return tuple(names)
    except urllib.error.HTTPError:
        pass
    return DEFAULT_REQUIRED_CHECKS


def set_status(api, repo, sha, state, description):
    current = api.get(f"/repos/{repo}/commits/{sha}/statuses?per_page=100")
    for s in current:  # newest first
        if s["context"] == "gates":
            if s["state"] == state and s["description"] == description:
                return
            break
    api.call(
        "POST",
        f"/repos/{repo}/statuses/{sha}",
        {"state": state, "context": "gates", "description": description},
    )


def mergeable_state(api, repo, number):
    pr = None
    for _ in range(4):
        pr = api.get(f"/repos/{repo}/pulls/{number}")
        if pr.get("mergeable") is not None and pr.get("mergeable_state") != "unknown":
            break
        time.sleep(5)
    return pr


def mark_ready(api, node_id):
    query = (
        "mutation($id: ID!) { markPullRequestReadyForReview(input: {pullRequestId: $id})"
        " { pullRequest { isDraft } } }"
    )
    got = api.call("POST", "/graphql", {"query": query, "variables": {"id": node_id}})
    if got.get("errors"):
        raise RuntimeError(f"mark ready refused: {got['errors']}")


def comment(api, repo, number, text):
    api.call("POST", f"/repos/{repo}/issues/{number}/comments", {"body": text})


def evaluate(api, repo, number, required, auto, log, summary):
    pr = api.get(f"/repos/{repo}/pulls/{number}")
    if pr["state"] != "open" or pr["base"]["ref"] != "main":
        return
    head = pr["head"]["sha"]
    labels = {l["name"] for l in pr["labels"]}
    files = [f["filename"] for f in api.pages(f"/repos/{repo}/pulls/{number}/files", limit=30)]
    comments = api.pages(f"/repos/{repo}/issues/{number}/comments", limit=30)
    verdicts = trusted_verdicts(comments, AGENT_ACCOUNT)
    at_head, posted = gates_at_head(verdicts, head)
    need = required_gates(labels, posted, files)
    state, parts = gate_state(need, at_head)

    checks_ok, checks_bad, behind, merge_state = False, list(required), [], "unknown"
    if state == "success" and not pr["draft"]:
        runs = api.pages(f"/repos/{repo}/commits/{head}/check-runs", key="check_runs", limit=5)
        checks_ok, checks_bad = checks_state(runs, required)
    if checks_ok or (state == "success" and pr["draft"] and SLOT in labels):
        main_sha = api.get(f"/repos/{repo}/branches/main")["commit"]["sha"]
        cmp = api.get(f"/repos/{repo}/compare/{main_sha}...{head}")
        if cmp["behind_by"]:
            base = cmp["merge_base_commit"]["sha"]
            gained = api.get(f"/repos/{repo}/compare/{base}...{main_sha}")
            main_files = [f["filename"] for f in gained.get("files", [])]
            behind = behind_main_problems(files, main_files, len(main_files) >= COMPARE_FILE_CAP)
    if checks_ok and not behind:
        # GitHub counts a pending `gates` status against "clean", so
        # post the CLEAR before asking.
        set_status(api, repo, head, state, describe(parts, "CI green; merging if GitHub says clean"))
        live = mergeable_state(api, repo, number)
        if live["head"]["sha"] != head:
            return  # a push landed; its own run judges it
        merge_state = live.get("mergeable_state") or "unknown"

    action, note = plan(pr, state, checks_ok, checks_bad, behind, merge_state, auto)
    new = None
    if action == "update":  # before the status, so each run posts one at most
        new, note = merge_main_in(api, repo, pr, main_sha)
    set_status(api, repo, head, state, describe(parts, note))
    summary.append(f"#{number} at {head[:7]}: {state}; {describe(parts, note)}")

    gates_words = ", ".join(parts)
    if action == "ready":
        live = api.get(f"/repos/{repo}/pulls/{number}")
        if live["head"]["sha"] != head or not live["draft"]:
            return
        mark_ready(api, pr["node_id"])
        comment(
            api,
            repo,
            number,
            f"Gates: marked ready at {head[:7]}, which starts full CI. {gates_words}. "
            "It merges on its own once the required checks are green there.",
        )
        summary.append(f"#{number}: marked ready")
    elif new:
        then = (
            "Gates marks it ready there, which starts full CI."
            if pr["draft"]
            else f"CI runs again there; macOS's tests stand from {head[:7]}."
        )
        comment(
            api,
            repo,
            number,
            f"Gates: merged main in at {new}, from {head}.\n\n"
            f"Main had changed since this branch's base: {', '.join(behind[:10])}. The CLEARs at {head[:7]} "
            f"carry to {new[:7]}. {then} "
            "Fetch the branch before you push to it.",
        )
    elif action == "merge":
        try:
            got = api.call(
                "PUT",
                f"/repos/{repo}/pulls/{number}/merge",
                {"sha": head, "merge_method": "merge"},
            )
        except urllib.error.HTTPError as err:
            reason = err.read().decode(errors="replace")[:300]
            set_status(api, repo, head, state, describe(parts, f"merge refused ({err.code})"))
            summary.append(f"#{number}: merge refused {err.code}: {reason}")
            return
        merged = got.get("sha", "")
        text = (
            f"Gates: merged #{number} at {head[:7]} as {merged[:7]}. {gates_words}; "
            f"the {len(required)} required checks green at {head[:7]}."
        )
        comment(api, repo, number, text)
        if log:
            log_repo, log_issue = log
            try:
                comment(api, log_repo, log_issue, f"MERGED {repo}#{number} at {head} as {merged}. {gates_words}.")
            except urllib.error.HTTPError as err:
                summary.append(f"log comment refused: {err.code}")
        summary.append(f"#{number}: merged as {merged[:7]}")


def merge_log(value, owner):
    """("owner/repo", issue) from "repo#123", or None."""
    match = re.fullmatch(r"\s*([A-Za-z0-9._-]+)#(\d+)\s*", value or "")
    return (f"{owner}/{match.group(1)}", int(match.group(2))) if match else None


def main():
    repo = os.environ["REPOSITORY"]
    owner = repo.split("/")[0]
    auto = mode(os.environ.get("AUTO_MERGE"))
    token = os.environ.get("GITHUB_TOKEN", "")
    app_id, key = os.environ.get("GATES_APP_ID"), os.environ.get("GATES_APP_KEY")
    if app_id and key:
        token = app_token(app_id, key, repo)
        print(f"::add-mask::{token}")
    elif auto != "off":
        print("::warning::AUTO_MERGE is set but the app's id or key is missing: status only")
        auto = "off"
    api = Api(token)
    log = merge_log(os.environ.get("MERGE_LOG"), owner)

    numbers = set()
    for part in re.split(r"[ ,]+", os.environ.get("PR", "").strip()):
        if part.isdigit():
            numbers.add(int(part))
    # Every pull request with the slot label is looked at on every run, so a
    # run GitHub drops from the queue (one waits per group) loses nothing
    # that could act. ALL=1 (the schedule) refreshes every status.
    every = os.environ.get("ALL") == "1"
    for pr in api.pages(f"/repos/{repo}/pulls?state=open&base=main"):
        if every or SLOT in {l["name"] for l in pr["labels"]}:
            numbers.add(pr["number"])

    required = required_checks(api, repo)
    summary = [f"AUTO_MERGE: {auto}"]
    failed = False
    for number in sorted(numbers):
        try:
            evaluate(api, repo, number, required, auto, log, summary)
        except Exception as err:  # one pull request's trouble never stops the others
            failed = True
            summary.append(f"#{number}: error {err}")
    text = "\n".join(f"- {line}" for line in summary)
    print(text)
    path = os.environ.get("GITHUB_STEP_SUMMARY")
    if path:
        with open(path, "a") as f:
            f.write(text + "\n")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
