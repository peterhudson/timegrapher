# Gates: automatic mark-ready and merge

The **Gates** workflow (`.github/workflows/gates.yml`, logic in `.github/ci/gates.py`) reads the review verdicts on each pull request and does the two mechanical steps that follow them: it marks a draft ready for full CI, and it merges once CI is green. The project's agents only post verdicts and labels. Decided on 2 December 2026 (agents#64, in the private agents repository).

## What it reads

**Verdict comments.** A verdict counts only when it is posted from the account the agents post from (`AGENT_ACCOUNT` in `gates.py`). Its first line names the head and the result, and is signed with the gate's role name and number:

```
**Code review at 543c8b6: CLEAR** (Trevor 217)
**Math review at 543c8b6: HOLD** (Norm 120)
Max 112: **CLI/MCP at 543c8b6: CLEAR** (Max 112)
```

The latest verdict a role posts at the current head is the one that counts, so a later HOLD withdraws an earlier CLEAR. A first line with HOLD anywhere in it reads as HOLD. A verdict at an older head does not count.

Two lines from the code reviewer carry other gates' verdicts to a new head:

- `**CLEAR carried for all gates from <old7> at <new7>** (Name N)` (a pure merge of main) carries every gate that was CLEAR at `<old7>`, by its own verdict or by an earlier carry.
- `**Code review at <new7>: CLEAR** (Name N), as a CI-fix delta from <old7>` does the same, except for the gates whose role names that first line mentions: those post again. Role names further down the comment change nothing.

A carry that names no old head carries nothing, and a carry never overrides a gate's own verdict at the new head, even one posted before it. When Gates merges main in (below), its own comment carries every CLEAR in the same way, code review included, and a HOLD posted later at the head before still counts. A gate that was not CLEAR at the old head, for example one that walked an earlier head but not the old one, is waited for again.

**Which gates a pull request needs:**

- Code review (Trevor or Vernon), always.
- Each gate named by a label: `gate:norm`, `gate:walter`, `gate:hugh`, `gate:felix`, `gate:max`, `gate:gus`, `gate:paul`, `gate:harold`. Whoever asks a gate to review adds its label at the same time.
- Every gate whose role has posted a verdict on the pull request, at any head.
- By path: Norm when the pull request touches `crates/timegrapher-core/src/`, Walter when it touches `crates/timegrapher-app/src/`, and Max when it touches the CLI, the MCP server, `skills/` or `docs/reference/agent-interface.md`. A `no-gate:norm`, `no-gate:walter` or `no-gate:max` label takes away only that path rule, for a change with nothing for that gate to check.

**A gate with no label, no verdict and no path rule is not waited for.** Asking a gate in a message is not enough: add its label.

## What it does

- Posts a commit status, **gates**, on the head: green when every needed gate is CLEAR there, red when one is HOLD, pending otherwise. Its description lists each gate and the next step.
- **Mark ready:** a draft with the `slot` label whose gates are all CLEAR is marked ready, which starts full CI. If main's changes would stop its merge (behind main, below), Gates merges main in first and marks the new head ready, so full CI doesn't run on a head that can't merge. The `slot` label is the coordinator's pacing: it decides how many pull requests run full CI at once. Taking the label off stops both steps.
- **Merge:** a ready pull request with the `slot` label is merged at its head (a merge commit) when all of these hold at that moment:
  - every needed gate is CLEAR at the head;
  - every check main's ruleset requires has concluded `success` at the head (skipped is not success);
  - GitHub says it is mergeable and `clean`;
  - **behind main:** main has changed none of the pull request's files, and no `.github/ci` baseline, since their merge base. Otherwise main goes into the pull request first (next step). `docs/reference/app.md` and the Markdown in `docs/developer/` (`PLAIN_DOCS` in `gates.py`) don't count when both changed them, because no test or link check reads them and a conflict already fails `clean`. Every other file counts, the user guide included.
- **Merge main in:** when every other condition holds and only main's changes stop the merge, Gates merges main into the pull request's branch itself and comments with the new head. CI runs again there, on everything but macOS's tests: those stand from the head before, where they passed (`.github/ci/tested_at.py`). If main changes the same files again meanwhile, Gates merges it in again, and that time macOS's tests run too. Fetch the branch before pushing to it.
- **Conflict:** when a pull request whose gates are all CLEAR conflicts with main, draft or ready, the status says "conflict: merge main by hand". GitHub starts no CI run until the builder has done it.
- After a merge, it comments on the pull request and on the merge log issue.

It does none of this for a pull request from a fork; those are merged by hand.

## The off switch

The repository variable `AUTO_MERGE` (Settings, Secrets and variables, Actions, Variables):

| Value | What happens |
|---|---|
| `on` | Marks ready, merges main in, and merges. |
| `ready` | Marks ready only. Merges are by hand. |
| anything else, or unset | Only the gates status. |

## Safety

The repository is public, so the workflow runs on GitHub's own machines, never the self-hosted runners. It checks out only main's copy of `gates.py`, never a pull request's code, and puts no event text into a shell command. It acts through the repository's GitHub App (variable `GATES_APP_ID`, secret `GATES_APP_KEY`), because what the built-in Actions token does starts no other workflow: a pull request it marked ready would never run full CI. The app has no bypass of main's ruleset.

It runs on each pull request comment, each finished CI run, and every 10 minutes, so a new label or push usually shows within about 10 minutes.

## What it does not check

The behind-main rule here compares files. A change on main to code that the pull request's code calls, in a file it does not touch, is not caught until main's own CI run after the merge.

When Gates has merged main into a ready pull request, a clash between the two that shows only on a Mac is not caught there either. Main's own CI runs macOS's tests at most every four hours, and a release needs a run that ran them.
