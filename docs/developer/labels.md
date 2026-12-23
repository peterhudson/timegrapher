# Issue labels

Every issue carries labels from four groups, so bugs can be counted by where they are, who found them and why they happened. This page is the one place their meanings are written down. Decided on 1 December 2026 ([#2803](https://github.com/peterhudson/timegrapher/issues/2803)).

## Who adds them

- **Someone filing an issue is never asked for labels.** The issue forms set a `type:` where they can, and the issue gets `needs-triage`. A maintainer adds the rest and then removes `needs-triage`.
- **Issues the project's agents file** (from the maintainer's account) carry `type:`, `area:` and, on a bug, `found:` from the moment they are opened.
- **`origin:`** is added by whoever fixes the bug, once the pull request for the fix exists. It is never set when the bug is filed.
- The **Issue labels** workflow (`.github/workflows/issue-labels.yml`) adds `needs-labels` to an issue whose labels are incomplete or wrong, and takes it off once they are right. It never comments.

## `type`: exactly one on every issue

What kind of work the issue is.

| Label | Meaning |
|---|---|
| `type:bug` | The program does something wrong today: a crash or freeze, a reading or figure that is wrong or missing, a control that does nothing or the wrong thing, a file written or read wrongly, or words in the app, CLI or MCP output that state something false. Behaviour that works as designed but should be different is `type:feature`. A fault only in CI, tests or process is `type:factory`. |
| `type:feature` | New behaviour, or a change to something that works as designed: a new pane, figure, command, option or setting, a layout change, or better wording where the current words are not false. A ruling that changes a design is a feature, even when it began as a bug report. |
| `type:factory` | The machinery that builds and checks the program: CI workflows and scripts, test harnesses, flaky tests, runners, ratchets and guards, packaging and release steps, and the agents' own process. A test that fails because the product is wrong is `type:bug`. |
| `type:docs` | Words read outside the running program: the user guide, `docs/`, README, CONTRIBUTING, ROADMAP, the website and the watchmaker skill. Wrong words shown inside the app, CLI or MCP output are `type:bug`. |
| `type:data` | Reference data the program ships or reads: calibre rows and makers, contributed recordings, corpus takes, and the period and white-noise tables. A wrong value in the data is `type:data`; right data read wrongly by the code is `type:bug`. |
| `type:question` | Needs an answer or a decision before anyone knows whether a change is needed. Once the answer shows work is needed, change the type to that work. |

## `area`: one or more on every issue

Where the change will be made: the code or files that must change, not where the symptom shows. If that is not known when the issue is filed, use where the symptom shows; the fixer corrects it.

| Label | Meaning |
|---|---|
| `area:core` | `crates/timegrapher-core`: audio and clock handling, beat detection, every reading and statistic, takes and session files, the calibre lookup and its data, and the words core writes for the other surfaces. Corpus takes (the `timegrapher-corpus` repository) count here too, since core's tests read them. |
| `area:app` | `crates/timegrapher-app`: what the desktop app draws and how it behaves. |
| `area:cli` | `crates/timegrapher-cli`: the `timegrapher` command, its options, and its text and JSON output. |
| `area:mcp` | `crates/timegrapher-mcp` with its viewer page, and `skills/watchmaker`. |
| `area:ci` | `.github` (workflows, CI scripts, issue forms), `packaging/`, runners, and the release build. |
| `area:docs` | `docs/`, README, CONTRIBUTING, ROADMAP, AGENTS.md and other text in the repository. |
| `area:site` | The website at opentimegrapher.org, when the issue is filed here. |

## `found`: exactly one on every bug

Who or what first found the bug. Set when the bug is filed. Only `type:bug` issues carry it.

| Label | Meaning |
|---|---|
| `found:user` | A person using the program for real: an issue from a user, a report on a forum or by email, or the maintainer using the app on a watch. Not the maintainer passing on something an agent found. |
| `found:shakedown` | A planned test of the running program: a shakedown run, a walkthrough, a hands-on check of a release candidate, or a planned before-and-after comparison. |
| `found:audit` | A planned read of the code, data or process, not a run of it: code audits, hygiene audits, duplicate-logic audits and outside audits. |
| `found:review` | A reviewer of a pull request found it in code already on main. A fault in the pull request itself is fixed there and gets no issue. |
| `found:ci` | An automated check failed: CI on main, a scheduled run, the holdout check or the CI watchdog. |
| `found:agent` | An agent found it while doing other work, outside a planned test, audit or review. |

## `origin`: exactly one on every bug fixed

Why the bug existed. Added by the fixer once the fix's pull request exists. A bug closed as not planned or as a duplicate gets none.

| Label | Meaning |
|---|---|
| `origin:regression` | It worked, and a named merged pull request broke it. The issue or the fixing pull request says "Introduced by #N". It is still a regression when the fix needed a new ruling. |
| `origin:latent` | Wrong since the code was first written; no later pull request broke it. |
| `origin:design-gap` | The code did what it was designed to do, but the design missed this case or got it wrong, and nothing that worked before was broken. The fix needed a new decision, not only a code correction. |
| `origin:unknown` | The fixer looked and could not tell. The closing comment says why. This should be rare. |

## Process labels

Set by the workflow, not by people.

| Label | Meaning |
|---|---|
| `needs-labels` | An agent-filed issue, or a triaged one, whose labels are incomplete or wrong. The workflow run's summary lists what is wrong. |
| `needs-triage` | An issue filed by a person, waiting for a maintainer to add its labels. While it is on, nothing else is checked. |

## What the workflow checks

- `type:` exactly one; `area:` at least one.
- On `type:bug`: `found:` exactly one; at most one `origin:`. An open bug with an `origin:` must have a pull request that references it. A bug closed as completed needs one `origin:`; one closed as not planned or duplicate has none.
- `found:` and `origin:` only on `type:bug`.

It cannot tell whether a label is the right one, only whether the set is complete. Issues opened by the workflow token (the CI watchdog's) start no workflow run, so they are not checked.

## Pull request labels

These go on pull requests, not issues, and the Issue labels workflow does not check them. The Gates workflow reads them ([gates.md](gates.md)).

| Label | Meaning |
|---|---|
| `slot` | The pull request may be marked ready and merged by the Gates workflow once its gates are CLEAR. Taking it off stops both. |
| `gate:<role>` | The pull request needs that gate's CLEAR. Added when the gate is asked to review (`gate:norm`, `gate:walter`, `gate:hugh`, `gate:felix`, `gate:max`, `gate:gus`, `gate:paul`, `gate:harold`). |
| `no-gate:norm`, `no-gate:walter`, `no-gate:felix` | The pull request touches files that normally need that gate, but has nothing for it to check. |
