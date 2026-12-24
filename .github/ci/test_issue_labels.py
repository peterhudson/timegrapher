"""Offline tests of the issue label check; no network."""

import unittest
from unittest import mock

import issue_labels

AGENT = {"login": "peterhudson", "type": "User"}
PERSON = {"login": "someone", "type": "User"}
BOT = {"login": "github-actions[bot]", "type": "Bot"}
BUG = {"type:bug", "area:core", "found:review"}


def plan(labels, user=AGENT, triaged=False, regression=False):
    return issue_labels.plan(user, set(labels), triaged, regression)


class Problems(unittest.TestCase):
    def test_a_complete_bug_passes(self):
        self.assertEqual(plan(BUG), ([], [], []))

    def test_a_bare_agent_issue_gets_needs_labels(self):
        add, remove, found = plan(set())
        self.assertEqual((add, remove), (["needs-labels"], []))
        self.assertEqual(len(found), 2)

    def test_a_feature_needs_no_found(self):
        self.assertEqual(plan({"type:feature", "area:app"}), ([], [], []))

    def test_two_types_or_no_area_are_flagged(self):
        self.assertIn("needs exactly one type: label (has 2)",
                      plan({"type:bug", "type:feature", "area:app", "found:user"})[2])
        self.assertIn("needs at least one area: label", plan({"type:docs"})[2])

    def test_a_bug_needs_exactly_one_found(self):
        self.assertTrue(plan({"type:bug", "area:core"})[2])
        self.assertTrue(plan(BUG | {"found:user"})[2])

    def test_found_on_a_non_bug_is_flagged(self):
        self.assertTrue(plan({"type:factory", "area:ci", "found:ci"})[2])

    def test_a_regression_gets_its_label_once(self):
        self.assertEqual(plan(BUG, regression=True), (["origin:regression"], [], []))
        self.assertEqual(plan(BUG | {"origin:regression"}, regression=True), ([], [], []))

    def test_needs_labels_comes_off_once_complete(self):
        self.assertEqual(plan(BUG | {"needs-labels"}), ([], ["needs-labels"], []))

    def test_needs_labels_is_not_added_twice(self):
        self.assertEqual(plan({"needs-labels"})[:2], ([], []))


class People(unittest.TestCase):
    def test_a_person_is_never_asked_for_labels(self):
        self.assertEqual(plan(set(), user=PERSON), (["needs-triage"], [], []))

    def test_a_form_issue_gets_needs_triage_from_any_event(self):
        # A form issue fires opened plus one labeled per label; any one of those
        # runs may be the one that survives the concurrency group (Trevor 210).
        self.assertEqual(plan({"type:bug", "found:user"}, user=PERSON), (["needs-triage"], [], []))

    def test_nothing_is_checked_while_needs_triage_is_on(self):
        self.assertEqual(plan({"needs-triage"}, user=PERSON), ([], [], []))
        self.assertEqual(plan({"needs-triage", "type:bug"}, user=PERSON, regression=True),
                         ([], [], []))

    def test_once_triaged_a_persons_issue_is_checked(self):
        self.assertEqual(plan({"type:bug"}, user=PERSON, triaged=True)[0], ["needs-labels"])
        self.assertEqual(plan({"type:bug", "area:app", "found:user"}, user=PERSON, triaged=True),
                         ([], [], []))

    def test_a_bot_is_checked_like_an_agent(self):
        self.assertEqual(plan(set(), user=BOT)[0], ["needs-labels"])


class Timeline(unittest.TestCase):
    def test_removing_needs_triage_marks_the_issue_triaged(self):
        off = {"event": "unlabeled", "label": {"name": "needs-triage"}}
        on = {"event": "labeled", "label": {"name": "needs-triage"}}
        self.assertTrue(issue_labels.was_triaged([on, off]))
        self.assertFalse(issue_labels.was_triaged([on, {"event": "unlabeled", "label": None}]))


def cites(body, user=AGENT, merged_at="2026-12-24T08:33:34Z"):
    pr = {"number": 9, "body": body, "user": user, "pull_request": {"merged_at": merged_at}}
    return [{"event": "labeled"}, {"event": "cross-referenced", "source": None},
            {"event": "cross-referenced", "source": {"issue": pr}}]


class Regression(unittest.TestCase):
    def says(self, body, number=34, **pr):
        return issue_labels.is_regression(cites(body, **pr), number)

    def test_the_line_is_read_from_the_pull_request_that_closes_the_bug(self):
        self.assertTrue(self.says("Closes #34\r\nIntroduced by #12\r\n"))
        self.assertTrue(self.says("**Introduced by #12** (the seam).\n\nFixes #34"))
        self.assertFalse(self.says("Closes #34"))
        self.assertFalse(self.says("Part of #34\nIntroduced by #12"))
        self.assertFalse(self.says("Closes #345\nIntroduced by #12"))
        self.assertTrue(self.says("Closes: #34\nIntroduced by #12"))
        self.assertFalse(self.says("Prefixes #34\nIntroduced by #12"))

    def test_only_a_line_of_its_own_counts(self):
        self.assertFalse(self.says("Closes #34\nDesign gap. Not introduced by #12."))
        self.assertFalse(self.says("Closes #34\nIntroduced by #N"))
        self.assertFalse(self.says("Closes #34\nSee the note Introduced by #12 above."))
        self.assertFalse(self.says("Closes #34\n\nThe stall was\nintroduced by #12? No."))

    def test_with_several_closed_the_line_names_its_own(self):
        body = "Closes #34\nCloses #35\nCloses #36\n"
        self.assertFalse(self.says(body + "Introduced by #12"))
        named = body + "Introduced by #12 (#34, #36)"
        self.assertEqual([self.says(named, n) for n in (34, 35, 36)], [True, False, True])

    def test_a_line_that_names_another_issue_is_not_about_this_one(self):
        self.assertFalse(self.says("Closes #34\nIntroduced by #12 (#35)"))
        self.assertFalse(self.says("Closes #35\nIntroduced by #12 (#34)"))

    def test_another_pull_request_named_on_the_line_is_not_an_issue(self):
        self.assertTrue(self.says("Closes #34\nIntroduced by #12 (Settings) and #13"))

    def test_an_unmerged_one_counts_only_from_the_agents(self):
        body = "Closes #34\nIntroduced by #12"
        self.assertTrue(self.says(body, merged_at=None))
        self.assertFalse(self.says(body, user=PERSON, merged_at=None))
        self.assertTrue(self.says(body, user=PERSON))


class Main(unittest.TestCase):
    """The whole run, on a made-up GitHub."""

    def added(self, labels, state, reason, user=AGENT):
        sent = []

        class Api:
            def __init__(self, *_):
                pass

            def request(self, method, path, body=None):
                if method != "GET":
                    sent.append((method, body))
                elif "timeline" in path:
                    return cites("Closes #34\nIntroduced by #12") + [
                        {"event": "unlabeled", "label": {"name": "needs-triage"}}]
                else:
                    return {"user": user, "state": state, "state_reason": reason,
                            "labels": [{"name": n} for n in labels]}

        env = {"ISSUE": "34", "ACTION": "closed", "REPOSITORY": "o/r", "GITHUB_TOKEN": "t",
               "GITHUB_STEP_SUMMARY": ""}
        with mock.patch.object(issue_labels, "Api", Api), mock.patch.dict("os.environ", env):
            issue_labels.main()
        return sent

    def test_a_bug_gets_the_label_once_fixed(self):
        label = [("POST", {"labels": ["origin:regression"]})]
        self.assertEqual(self.added(BUG, "closed", "completed"), label)
        self.assertEqual(self.added(BUG, "closed", "completed", PERSON), label)
        self.assertEqual(self.added(BUG, "open", None), [])
        self.assertEqual(self.added(BUG, "open", None, PERSON), [])
        self.assertEqual(self.added(BUG, "closed", "not_planned"), [])
        self.assertEqual(self.added({"type:factory", "area:ci"}, "closed", "completed"), [])


if __name__ == "__main__":
    unittest.main()
