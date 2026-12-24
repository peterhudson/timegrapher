"""Offline tests for gates.py (agents#64). The verdict lines are real first
lines from merged pull requests' comments."""

import os
import pathlib
import sys
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[2]
sys.path[:0] = [str(ROOT / ".github/ci"), str(ROOT / "packaging")]

import changes  # noqa: E402
import docs_html  # noqa: E402
import gates  # noqa: E402

HEAD = "543c8b6aa0f6a2f1d0b2c3e4f5a6b7c8d9e0f1a2"


def comment(body, at, login="peterhudson", cid=0):
    return {"body": body, "created_at": at, "user": {"login": login}, "id": cid}


def pr(draft=False, labels=(), fork=False):
    base = {"full_name": "o/r"}
    return {
        "draft": draft,
        "labels": [{"name": n} for n in labels],
        "head": {"repo": {"full_name": "x/r" if fork else "o/r"}, "sha": HEAD},
        "base": {"repo": base, "ref": "main"},
    }


class ParseVerdict(unittest.TestCase):
    def check(self, line, gate, verdict, sha, kind="own"):
        got = gates.parse_verdict(line + "\n\nmore")
        self.assertIsNotNone(got, line)
        self.assertEqual((got["gate"], got["verdict"], got["sha"], got["kind"]), (gate, verdict, sha, kind))

    def test_the_forms_gates_post(self):
        self.check("**Math review at 4356a28: CLEAR** (Norm 120)", "norm", "CLEAR", "4356a28")
        self.check("**CLI/MCP at 4356a28: HOLD** (Max 112)", "max", "HOLD", "4356a28")
        self.check("Max 111: **MCP/CLI at 5414f9f: HOLD** (Max 111)", "max", "HOLD", "5414f9f")
        self.check("**Walkthrough at 543c8b6: CLEAR** (Walter 134), carried from d12adc6 as READ only.", "walter", "CLEAR", "543c8b6")
        self.check("**Code review at fe2bdc7: CLEAR, as a delta from 23335db** (Trevor 211)", "code", "CLEAR", "fe2bdc7")
        self.check("**Code review at e46a882: HOLD** (Vernon 9), as a delta from e1b8f45. One ask.", "code", "HOLD", "e46a882")
        self.check("Hugh 79: CLEAR at 5b7980b on the words.", "hugh", "CLEAR", "5b7980b")
        self.check("Hugh 79: CLEAR carried to 23335db. Since 5b7980b, only layout changed.", "hugh", "CLEAR", "23335db")
        self.check("Norm 88: **Math review at 38fef7a: CLEAR** (Norm 88), carried from `e46a882`.", "norm", "CLEAR", "38fef7a")

    def test_the_code_reviewers_carries(self):
        self.check("**CLEAR carried for all gates from df366ed at 7219e4a** (Trevor 158)", "code", "CLEAR", "7219e4a", "carry_all")
        self.check("**CLEAR carried for all gates at e1b8f45** (Trevor 158). READY: full CI is green", "code", "CLEAR", "e1b8f45", "carry_all")
        self.check("**Code review at 1234abc: CLEAR** (Trevor 3), as a CI-fix delta from 0000aaa", "code", "CLEAR", "1234abc", "ci_delta")

    def test_a_line_with_both_words_reads_as_hold(self):
        self.check("**Code review at ccccccc: CLEAR → HOLD** (Trevor 223)", "code", "HOLD", "ccccccc")
        self.check("Trevor 223: **CLEAR** is withheld; HOLD stands at ccccccc", "code", "HOLD", "ccccccc")

    def test_a_withdrawal_reads_as_the_verdict_it_gives(self):
        self.check("**Code review at e1b8f45: HOLD** (Trevor 158). This withdraws the carried CLEAR", "code", "HOLD", "e1b8f45")
        self.check("Norm 88: **Math review at 620f335: HOLD** (Norm 88). This withdraws my CLEAR at 620f335.", "norm", "HOLD", "620f335")

    def test_every_role_is_a_gate_its_label_can_name(self):
        for gate in set(gates.ROLES.values()):
            self.assertIn(gate, gates.GATE_NAMES)
        self.assertEqual(gates.required_gates({"gate:harold"}, set(), []), {"code", "harold"})

    def test_harolds_verdict(self):
        self.check("**Horology and design at 543c8b6: CLEAR** (Harold 1)", "harold", "CLEAR", "543c8b6")

    def test_comments_that_are_not_verdicts(self):
        for line in (
            "Ike 62: new head **d12adc6** for re-gating (Trevor 217, Norm 120, Max 112). Since 4356a28:",
            "Ike 39: **Peter's before and after: OK.** At 16:28Z",
            "Norm 88: **Ruling on the 10/11 dB floor (#2696, asked by Ike 39 before a push)**",
            "Trevor 158: interim note at `a037463`. This is not a verdict",
            "Walter 130: filed the note from my walk at 8697f65 as #2822. It does not hold this PR.",
            "Gates: marked ready at 543c8b6, which starts full CI. Code review CLEAR.",
            "**Code review: CLEAR** (Trevor 1)",  # no head named
            "",
        ):
            self.assertIsNone(gates.parse_verdict(line), line)


class AtHead(unittest.TestCase):
    def verdicts(self, *rows, login="peterhudson"):
        return gates.trusted_verdicts(
            [comment(body, f"2026-12-02T{i:02d}:00:00Z", login, i) for i, body in enumerate(rows)],
            "peterhudson",
        )

    def test_the_latest_verdict_at_the_head_counts(self):
        v = self.verdicts(
            "**Math review at 543c8b6: CLEAR** (Norm 1)",
            "**Math review at 543c8b6: HOLD** (Norm 1). This replaces my CLEAR above.",
        )
        at, posted = gates.gates_at_head(v, HEAD)
        self.assertEqual(at, {"norm": "HOLD"})
        self.assertEqual(posted, {"norm"})

    def test_a_verdict_at_an_older_head_does_not_count(self):
        at, posted = gates.gates_at_head(self.verdicts("**Walkthrough at d12adc6: CLEAR** (Walter 1)"), HEAD)
        self.assertEqual(at, {})
        self.assertEqual(posted, {"walter"})

    def test_only_the_owners_account_counts(self):
        at, posted = gates.gates_at_head(
            self.verdicts("**Code review at 543c8b6: CLEAR** (Trevor 1)", login="someone"), HEAD
        )
        self.assertEqual((at, posted), ({}, set()))

    def test_carried_for_all_gates_carries_only_what_was_clear_at_the_named_head(self):
        v = self.verdicts(
            "**Math review at d12adc6: CLEAR** (Norm 1)",
            "**Walkthrough at d12adc6: HOLD** (Walter 1)",
            "**CLI/MCP at aaaaaaa: CLEAR** (Max 1)",
            "**CLEAR carried for all gates from d12adc6 at 543c8b6** (Trevor 1)",
        )
        at, _ = gates.gates_at_head(v, HEAD)
        self.assertEqual(at, {"code": "CLEAR", "norm": "CLEAR"})

    def test_a_carry_past_an_unwalked_head_leaves_the_gate_waiting(self):
        # Walter CLEAR at A; code pushed at B and reviewed; main merged at C.
        v = self.verdicts(
            "**Walkthrough at aaaaaaa: CLEAR** (Walter 1)",
            "**Code review at bbbbbbb: CLEAR** (Trevor 1)",
            "**CLEAR carried for all gates from bbbbbbb at 543c8b6** (Trevor 1)",
        )
        at, _ = gates.gates_at_head(v, HEAD)
        self.assertEqual(at, {"code": "CLEAR"})

    def test_carries_chain_through_a_carried_head(self):
        v = self.verdicts(
            "**Math review at aaaaaaa: CLEAR** (Norm 1)",
            "**CLEAR carried for all gates from aaaaaaa at bbbbbbb** (Trevor 1)",
            "**CLEAR carried for all gates from bbbbbbb at 543c8b6** (Trevor 1)",
        )
        at, _ = gates.gates_at_head(v, HEAD)
        self.assertEqual(at, {"code": "CLEAR", "norm": "CLEAR"})

    def test_a_carry_after_a_gates_own_hold_at_the_head_leaves_the_hold(self):
        v = self.verdicts(
            "**Walkthrough at d12adc6: CLEAR** (Walter 1)",
            "**Walkthrough at 543c8b6: HOLD** (Walter 1)",
            "**CLEAR carried for all gates from d12adc6 at 543c8b6** (Trevor 1)",
        )
        at, _ = gates.gates_at_head(v, HEAD)
        self.assertEqual(at, {"code": "CLEAR", "walter": "HOLD"})

    def test_a_carry_that_names_no_old_head_carries_nothing(self):
        v = self.verdicts(
            "**Math review at aaaaaaa: CLEAR** (Norm 1)",
            "**CLEAR carried for all gates at 543c8b6** (Trevor 1)",
        )
        at, _ = gates.gates_at_head(v, HEAD)
        self.assertEqual(at, {"code": "CLEAR"})

    def test_only_the_code_reviewers_line_carries(self):
        v = self.verdicts(
            "**Math review at d12adc6: CLEAR** (Norm 1)",
            "**Walkthrough at 543c8b6: CLEAR** (Walter 9), as a CI-fix delta from d12adc6",
            "**Walkthrough at 543c8b6: CLEAR** (Walter 9), CLEAR carried for all gates from d12adc6",
        )
        at, _ = gates.gates_at_head(v, HEAD)
        self.assertEqual(at, {"walter": "CLEAR"})

    def test_a_later_hold_at_the_head_beats_a_carry(self):
        v = self.verdicts(
            "**Walkthrough at d12adc6: CLEAR** (Walter 1)",
            "**CLEAR carried for all gates from d12adc6 at 543c8b6** (Trevor 1)",
            "**Walkthrough at 543c8b6: HOLD** (Walter 1)",
        )
        at, _ = gates.gates_at_head(v, HEAD)
        self.assertEqual(at["walter"], "HOLD")

    def test_a_ci_fix_delta_does_not_carry_the_gates_it_names(self):
        v = self.verdicts(
            "**Math review at d12adc6: CLEAR** (Norm 1)",
            "**Walkthrough at d12adc6: CLEAR** (Walter 1)",
            "**Code review at 543c8b6: CLEAR** (Trevor 1), as a CI-fix delta from d12adc6; Walter to walk again"
            "\n\nNorm carries; nothing in core changed.",
        )
        at, _ = gates.gates_at_head(v, HEAD)
        self.assertEqual(at, {"code": "CLEAR", "norm": "CLEAR"})

    def test_a_plain_delta_carries_nothing(self):
        v = self.verdicts(
            "**Math review at d12adc6: CLEAR** (Norm 1)",
            "**Code review at 543c8b6: CLEAR** (Trevor 1), as a delta from d12adc6",
        )
        at, _ = gates.gates_at_head(v, HEAD)
        self.assertEqual(at, {"code": "CLEAR"})


class Needed(unittest.TestCase):
    def test_code_review_always(self):
        self.assertEqual(gates.required_gates(set(), set(), ["docs/x.md"]), {"code"})

    def test_core_sources_need_norm(self):
        files = ["crates/timegrapher-core/src/rate.rs"]
        self.assertEqual(gates.required_gates(set(), set(), files), {"code", "norm"})
        self.assertEqual(gates.required_gates({"no-gate:norm"}, set(), files), {"code"})

    def test_a_gate_that_posted_a_label_and_a_path(self):
        need = gates.required_gates({"gate:hugh"}, {"norm"}, ["crates/timegrapher-app/src/ui.rs"])
        self.assertEqual(need, {"code", "norm", "hugh", "walter"})

    def test_no_gate_label_drops_only_a_path_gate(self):
        files = ["crates/timegrapher-cli/src/main.rs"]
        self.assertEqual(gates.required_gates({"no-gate:max"}, set(), files), {"code"})
        self.assertEqual(gates.required_gates({"no-gate:max"}, {"max"}, files), {"code", "max"})

    def test_state(self):
        self.assertEqual(gates.gate_state({"code"}, {"code": "CLEAR"})[0], "success")
        self.assertEqual(gates.gate_state({"code", "norm"}, {"code": "CLEAR"})[0], "pending")
        self.assertEqual(gates.gate_state({"code", "norm"}, {"code": "CLEAR", "norm": "HOLD"})[0], "failure")
        self.assertEqual(gates.gate_state({"code", "walter"}, {"code": "HOLD"})[0], "failure")


class Checks(unittest.TestCase):
    REQ = ("a", "b")

    def run_(self, name, conclusion, started, status="completed", i=0):
        return {"name": name, "conclusion": conclusion, "status": status, "started_at": started, "id": i}

    def test_all_success(self):
        ok, bad = gates.checks_state([self.run_("a", "success", "1"), self.run_("b", "success", "1")], self.REQ)
        self.assertTrue(ok)

    def test_skipped_missing_or_running_is_not_green(self):
        for runs in (
            [self.run_("a", "success", "1"), self.run_("b", "skipped", "1")],
            [self.run_("a", "success", "1")],
            [self.run_("a", "success", "1"), self.run_("b", None, "1", status="in_progress")],
        ):
            self.assertEqual(gates.checks_state(runs, self.REQ), (False, ["b"]))

    def test_the_newest_run_of_a_name_counts(self):
        runs = [
            self.run_("a", "success", "1"),
            self.run_("b", "failure", "1", i=1),
            self.run_("b", "success", "2", i=2),
        ]
        self.assertTrue(gates.checks_state(runs, self.REQ)[0])
        runs[2]["started_at"] = "0"
        self.assertFalse(gates.checks_state(runs, self.REQ)[0])


class BehindMain(unittest.TestCase):
    def test_shared_files_and_baselines_stop_it(self):
        self.assertEqual(gates.behind_main_problems(["a.rs"], ["b.rs"], False), [])
        self.assertEqual(gates.behind_main_problems(["a.rs"], ["a.rs", "b.rs"], False), ["a.rs"])
        self.assertEqual(
            gates.behind_main_problems(["a.rs"], [".github/ci/literal_baseline.json"], False),
            [".github/ci/literal_baseline.json"],
        )
        self.assertTrue(gates.behind_main_problems([], [], True))

    def test_a_shared_plain_doc_does_not_stop_it(self):
        docs = ["docs/reference/app.md", "docs/developer/math-standards.md"]
        self.assertEqual(gates.behind_main_problems(docs + ["a.rs"], docs + ["b.rs"], False), [])
        self.assertEqual(gates.behind_main_problems(docs + ["a.rs"], docs + ["a.rs"], False), ["a.rs"])
        baseline = ".github/ci/literal_baseline.json"
        self.assertEqual(gates.behind_main_problems(docs, docs + [baseline], False), [baseline])
        self.assertTrue(gates.behind_main_problems(docs, docs, True))

    def test_every_other_shared_file_still_stops_it(self):
        for path in sorted(changes.MCP_DOCS) + [
            "README.md",
            "skills/watchmaker/SKILL.md",
            "crates/timegrapher-core/data/README.md",
            "docs/research/validation.md",
            "docs/reference/install.md",
            "docs/user-guide/20-positions-test.md",
            "docs/developer/picture.png",
            ".github/ci/gates.py",
        ]:
            self.assertEqual(gates.behind_main_problems([path], [path], False), [path])

    def test_no_check_reads_a_plain_doc(self):
        # A page joins changes.py's lists when a test reads it, and
        # docs_html.py's when the link check renders it.
        rendered = {path for name in docs_html.PLATFORMS for path in docs_html.outputs(name)}
        pages = [p.relative_to(ROOT).as_posix() for p in (ROOT / "docs").rglob("*.md")]
        plain = [p for p in pages if gates.plain_doc(p)]
        self.assertGreater(len(plain), 5)
        for path in plain:
            self.assertTrue(changes.light([("M", path)]), path)
            self.assertNotIn(path, rendered)

    def test_a_conflict_in_a_plain_doc_still_stops_the_merge(self):
        behind = gates.behind_main_problems(["docs/reference/app.md"], ["docs/reference/app.md"], False)
        for state in ("dirty", "unknown"):
            self.assertIsNone(gates.plan(pr(False, ["slot"]), "success", True, [], behind, state, "on")[0], state)
        self.assertEqual(gates.plan(pr(False, ["slot"]), "success", True, [], behind, "clean", "on")[0], "merge")


class Plan(unittest.TestCase):
    def test_a_draft_is_marked_ready_only_with_the_slot_and_auto(self):
        self.assertEqual(gates.plan(pr(True, ["slot"]), "success", False, [], [], "unknown", "ready")[0], "ready")
        self.assertEqual(gates.plan(pr(True, ["slot"]), "success", False, [], [], "unknown", "on")[0], "ready")
        self.assertIsNone(gates.plan(pr(True, ["slot"]), "success", False, [], [], "unknown", "off")[0])
        self.assertIsNone(gates.plan(pr(True, []), "success", False, [], [], "unknown", "on")[0])
        self.assertIsNone(gates.plan(pr(True, ["slot"]), "pending", False, [], [], "unknown", "on")[0])
        self.assertIsNone(gates.plan(pr(True, ["slot"], fork=True), "success", False, [], [], "unknown", "on")[0])

    def test_a_draft_main_already_stops_is_not_marked_ready(self):
        for auto, want in (("on", ("update", "merging main in: a.rs")), ("ready", (None, "merge main first: a.rs"))):
            self.assertEqual(gates.plan(pr(True, ["slot"]), "success", False, [], ["a.rs"], "unknown", auto), want)
        for args in ((pr(True, []), "on"), (pr(True, ["slot"], fork=True), "on"), (pr(True, ["slot"]), "off")):
            self.assertIsNone(gates.plan(args[0], "success", False, [], ["a.rs"], "unknown", args[1])[0])

    def test_a_conflict_with_main_is_said(self):
        # #3759: ready, its fix pushed, and GitHub started no CI on it, as it
        # conflicted with main. The status said only that CI was not green.
        for draft, behind in ((False, []), (True, []), (True, ["a.rs"])):
            conflicted = dict(pr(draft, ["slot"]), mergeable=False)
            self.assertEqual(gates.plan(conflicted, "success", False, ["quick"], behind, "unknown", "on"),
                             (None, "conflict: merge main by hand"), (draft, behind))
        # Not worked out yet is not a conflict.
        self.assertEqual(gates.plan(dict(pr(True, ["slot"]), mergeable=None), "success", False, [], [], "unknown", "on")[0], "ready")

    def test_a_ready_one_merges_only_when_everything_holds(self):
        good = (pr(False, ["slot"]), "success", True, [], [], "clean", "on")
        self.assertEqual(gates.plan(*good)[0], "merge")
        for i, bad in ((1, "failure"), (2, False), (5, "blocked"), (6, "ready")):
            args = list(good)
            args[i] = bad
            self.assertIsNone(gates.plan(*args)[0], (i, bad))
        self.assertIsNone(gates.plan(pr(False, []), *good[1:])[0])
        self.assertIsNone(gates.plan(pr(False, ["slot"], fork=True), *good[1:])[0])

    def test_main_goes_in_only_where_nothing_else_stops_the_merge(self):
        behind = (pr(False, ["slot"]), "success", True, [], ["a.rs"], "unknown", "on")
        self.assertEqual(gates.plan(*behind), ("update", "merging main in: a.rs"))
        for i, bad in ((0, pr(False, [])), (0, pr(False, ["slot"], fork=True)), (1, "pending"), (2, False),
                       (6, "ready"), (6, "off")):
            args = list(behind)
            args[i] = bad
            self.assertIsNone(gates.plan(*args)[0], (i, bad))

    def test_merge_log(self):
        self.assertEqual(gates.merge_log("agents#65", "o"), ("o/agents", 65))
        for bad in ("", None, "agents", "#65", "a/b#65", "agents#x"):
            self.assertIsNone(gates.merge_log(bad, "o"), bad)

    def test_mode(self):
        self.assertEqual([gates.mode(v) for v in ("on", " ON ", "ready", "", None, "yes")], ["on", "on", "ready", "off", "off", "off"])

    def test_description_fits_a_status(self):
        self.assertLessEqual(len(gates.describe(["x" * 200], "note")), 140)


class RepositoryOfAnOrganization(unittest.TestCase):
    """evaluate() counts the agents' verdicts whoever owns the repository."""

    def status(self, login):
        posted = []

        class Api:
            def get(self, path):
                return [] if "/statuses" in path else dict(pr(draft=True), state="open")

            def pages(self, path, **_):
                if path.endswith("/files"):
                    return [{"filename": "README.md"}]
                return [comment("**Code review at 543c8b6: CLEAR** (Trevor 1)", "2026-12-22T00:00:00Z", login)]

            def call(self, method, path, body=None):
                posted.append(body["state"])

        gates.evaluate(Api(), "some-org/timegrapher", 1, ["quick"], "off", None, [])
        return posted

    def test_the_agents_account_counts(self):
        self.assertEqual(self.status("peterhudson"), ["success"])

    def test_the_organization_and_others_do_not(self):
        for login in ("some-org", "someone"):
            self.assertEqual(self.status(login), ["pending"], login)


class MergeMainIn(unittest.TestCase):
    """evaluate() on a ready pull request, all green, whose file main changed."""

    MAIN, NEW = "a" * 40, "b" * 40

    def run_at(self, head, comments, made=None, code=None, behind=1, draft=False):
        """What evaluate() posted: (path's last part, body) pairs."""
        test, calls = self, []
        live = dict(pr(draft, ["slot"]), state="open", number=7, node_id="n")
        live["head"] = dict(live["head"], sha=head, ref="topic")

        class Api:
            def get(self, path):
                if path.endswith("/branches/main"):
                    return {"commit": {"sha": test.MAIN}}
                if path.endswith(f"/compare/{test.MAIN}...{head}"):
                    return {"behind_by": behind, "merge_base_commit": {"sha": "c" * 40}}
                if "/compare/" in path:
                    return {"files": [{"filename": "README.md"}]}
                return [] if "/statuses" in path else dict(live, mergeable=True, mergeable_state="clean")

            def pages(self, path, **_):
                if path.endswith("/files"):
                    return [{"filename": "README.md"}]
                if path.endswith("/check-runs"):
                    return [{"name": "quick", "status": "completed", "conclusion": "success"}]
                return comments

            def call(self, method, path, body=None):
                calls.append((path.rsplit("/", 1)[1], body))
                if path.endswith("/merges"):
                    if code:
                        raise gates.urllib.error.HTTPError(path, code, "", {}, None)
                    return made
                return {}

        gates.evaluate(Api(), "o/r", 7, ["quick"], "on", None, [])
        return calls

    def merged(self, *parents):
        return {"sha": self.NEW, "parents": [{"sha": p} for p in parents]}

    CLEAR = [comment("**Code review at 543c8b6: CLEAR** (Vernon 1)", "2026-12-22T00:00:00Z"),
             comment("**Math review at 543c8b6: CLEAR** (Norm 1)", "2026-12-22T00:01:00Z")]

    def test_it_merges_main_and_its_comment_carries_every_clear(self):
        calls = self.run_at(HEAD, self.CLEAR, self.merged(HEAD, self.MAIN))
        self.assertEqual([b for p, b in calls if p == "merges"],
                         [{"base": "topic", "head": self.MAIN, "commit_message": "Merge main into #7"}])
        self.assertNotIn("merge", [p for p, _ in calls])
        said = [b["body"] for p, b in calls if p == "comments"]
        self.assertEqual(len(said), 1)
        for login, want in ((gates.GATES_ACCOUNT, {"code": "CLEAR", "norm": "CLEAR"}), ("someone", {}),
                            ("peterhudson", {})):
            v = gates.trusted_verdicts(self.CLEAR + [comment(said[0], "2026-12-22T01:00:00Z", login)], "peterhudson")
            at, posted = gates.gates_at_head(v, self.NEW)
            self.assertEqual((at, posted), (want, {"code", "norm"}), login)

    def test_the_pull_request_merges_at_the_new_head_once_it_is_green(self):
        calls = self.run_at(HEAD, self.CLEAR, self.merged(HEAD, self.MAIN))
        said = [b["body"] for p, b in calls if p == "comments"]
        comments = self.CLEAR + [comment(said[0], "2026-12-22T01:00:00Z", gates.GATES_ACCOUNT)]
        after = self.run_at(self.NEW, comments, behind=0)
        self.assertIn(("merge", {"sha": self.NEW, "merge_method": "merge"}), after)
        self.assertNotIn("merges", [p for p, _ in after])

    def test_a_draft_gets_main_first_and_is_marked_ready_at_the_new_head(self):
        calls = self.run_at(HEAD, self.CLEAR, self.merged(HEAD, self.MAIN), draft=True)
        self.assertEqual([p for p, _ in calls], ["merges", HEAD, "comments"])  # not marked ready
        said = calls[-1][1]["body"]
        self.assertNotIn("macOS", said)  # no full CI ran at the head before
        comments = self.CLEAR + [comment(said, "2026-12-22T01:00:00Z", gates.GATES_ACCOUNT)]
        after = self.run_at(self.NEW, comments, behind=0, draft=True)
        self.assertEqual([p for p, _ in after], [self.NEW, "graphql", "comments"])

    def test_a_draft_in_conflict_is_not_marked_ready(self):
        calls = self.run_at(HEAD, self.CLEAR, None, 409, draft=True)
        self.assertEqual([p for p, _ in calls], ["merges", HEAD])
        self.assertIn("conflict: merge main by hand", calls[-1][1]["description"])

    def test_a_conflict_or_a_new_push_carries_nothing(self):
        for made, code, words in ((None, 409, "conflict: merge main by hand"), (None, 403, "refused (403)"),
                                  (None, None, "a push landed"), (self.merged("d" * 40, self.MAIN), None, "a push landed")):
            calls = self.run_at(HEAD, self.CLEAR, made, code)
            self.assertEqual([p for p, _ in calls], ["merges", HEAD], words)  # one status, after the try
            self.assertIn(words, calls[-1][1]["description"])

    def test_a_later_verdict_at_the_head_merged_from_counts_at_the_new_head(self):
        merge = comment(f"Gates: merged main in at {self.NEW}, from {HEAD}.", "2026-12-22T01:00:00Z", gates.GATES_ACCOUNT)
        again = comment(f"Gates: merged main in at {'e' * 40}, from {self.NEW}.", "2026-12-22T01:30:00Z", gates.GATES_ACCOUNT)
        OLD, NEW = HEAD[:7], self.NEW[:7]
        for rows, want in (
            ([(OLD, "HOLD")], "HOLD"),
            ([(OLD, "HOLD"), (OLD, "CLEAR")], "CLEAR"),
            ([(OLD, "HOLD"), (NEW, "CLEAR")], "CLEAR"),
            ([(NEW, "CLEAR"), (OLD, "HOLD")], "HOLD"),
            ([(NEW, "HOLD"), (OLD, "CLEAR")], "HOLD"),
            ([(NEW, "CLEAR"), (OLD, "HOLD"), (OLD, "CLEAR")], "CLEAR"),
        ):
            later = [comment(f"**Math review at {sha}: {word}** (Norm 1)", f"2026-12-22T02:0{i}:00Z")
                     for i, (sha, word) in enumerate(rows)]
            v = gates.trusted_verdicts(self.CLEAR + [merge] + later, "peterhudson")
            self.assertEqual(gates.gates_at_head(v, self.NEW)[0], {"code": "CLEAR", "norm": want}, rows)
        # Through two merges, and for code review.
        late = comment(f"**Code review at {OLD}: HOLD** (Vernon 1)", "2026-12-22T02:00:00Z")
        v = gates.trusted_verdicts(self.CLEAR + [merge, again, late], "peterhudson")
        self.assertEqual(gates.gates_at_head(v, "e" * 40)[0], {"code": "HOLD", "norm": "CLEAR"})

    def test_only_what_was_clear_is_carried(self):
        v = gates.trusted_verdicts(self.CLEAR + [
            comment("**Math review at 543c8b6: HOLD** (Norm 1)", "2026-12-22T00:02:00Z"),
            comment(f"Gates: merged main in at {self.NEW}, from {HEAD}.", "2026-12-22T01:00:00Z", gates.GATES_ACCOUNT),
        ], "peterhudson")
        self.assertEqual(gates.gates_at_head(v, self.NEW)[0], {"code": "CLEAR"})
        # A fix on top names the merge, and its carry goes back through it.
        v += gates.trusted_verdicts([comment(
            "**Code review at ddddddd: CLEAR** (Vernon 1), as a CI-fix delta from bbbbbbb", "2026-12-22T02:00:00Z",
        )], "peterhudson")
        self.assertEqual(gates.gates_at_head(v, "d" * 40)[0], {"code": "CLEAR"})
        v[1]["verdict"] = v[2]["verdict"] = "CLEAR"
        self.assertEqual(gates.gates_at_head(v, "d" * 40)[0], {"code": "CLEAR", "norm": "CLEAR"})


class AppJwt(unittest.TestCase):
    def test_signed_with_the_key_and_names_the_app(self):
        import base64, json, shutil, subprocess, tempfile
        if not shutil.which("openssl"):
            self.skipTest("no openssl")
        with tempfile.TemporaryDirectory() as tmp:
            key = os.path.join(tmp, "k.pem")
            pub = os.path.join(tmp, "p.pem")
            subprocess.run(["openssl", "genrsa", "-out", key, "2048"], check=True, capture_output=True)
            subprocess.run(["openssl", "rsa", "-in", key, "-pubout", "-out", pub], check=True, capture_output=True)
            with open(key) as f:
                token = gates.app_jwt(42, f.read(), now=1000)
            head, claims, sig = token.split(".")
            pad = lambda s: s + "=" * (-len(s) % 4)
            body = json.loads(base64.urlsafe_b64decode(pad(claims)))
            self.assertEqual(body, {"iat": 940, "exp": 1540, "iss": "42"})
            sig_path = os.path.join(tmp, "sig")
            with open(sig_path, "wb") as f:
                f.write(base64.urlsafe_b64decode(pad(sig)))
            ok = subprocess.run(
                ["openssl", "dgst", "-sha256", "-verify", pub, "-signature", sig_path],
                input=f"{head}.{claims}".encode(), capture_output=True,
            )
            self.assertEqual(ok.returncode, 0, ok.stdout + ok.stderr)


if __name__ == "__main__":
    unittest.main()
