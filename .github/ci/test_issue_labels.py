"""Offline tests of the issue label check; no network."""

import unittest

import issue_labels

AGENT = {"login": "peterhudson", "type": "User"}
PERSON = {"login": "someone", "type": "User"}
BOT = {"login": "github-actions[bot]", "type": "Bot"}
BUG = {"type:bug", "area:core", "found:review"}


def plan(labels, user=AGENT, state="open", reason=None, fix_pr=False, triaged=False):
    return issue_labels.plan(user, set(labels), state, reason, fix_pr, triaged)


class Problems(unittest.TestCase):
    def test_a_complete_open_bug_passes(self):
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

    def test_found_or_origin_on_a_non_bug_is_flagged(self):
        self.assertTrue(plan({"type:factory", "area:ci", "found:ci"})[2])
        self.assertTrue(plan({"type:feature", "area:app", "origin:latent"}, state="closed")[2])

    def test_origin_on_an_open_bug_waits_for_a_fix_pr(self):
        # #2816: an open bug filed with origin:design-gap and no fix yet.
        self.assertEqual(plan(BUG | {"origin:design-gap"})[0], ["needs-labels"])
        self.assertEqual(plan(BUG | {"origin:design-gap"}, fix_pr=True), ([], [], []))

    def test_a_fixed_bug_needs_one_origin(self):
        self.assertEqual(plan(BUG, state="closed", reason="completed")[0], ["needs-labels"])
        self.assertEqual(plan(BUG, state="closed", reason=None)[0], ["needs-labels"])
        self.assertEqual(plan(BUG | {"origin:latent"}, state="closed", reason="completed"),
                         ([], [], []))
        self.assertTrue(plan(BUG | {"origin:latent", "origin:regression"}, state="closed",
                             reason="completed")[2])

    def test_a_bug_not_fixed_takes_no_origin(self):
        self.assertEqual(plan(BUG, state="closed", reason="not_planned"), ([], [], []))
        self.assertTrue(plan(BUG | {"origin:latent"}, state="closed", reason="duplicate")[2])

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
        self.assertEqual(plan({"needs-triage", "type:bug"}, user=PERSON, state="closed",
                              reason="completed"), ([], [], []))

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

    def test_a_pull_request_reference_counts_as_a_fix(self):
        pr = {"event": "cross-referenced", "source": {"issue": {"number": 9, "pull_request": {}}}}
        issue = {"event": "cross-referenced", "source": {"issue": {"number": 8}}}
        self.assertTrue(issue_labels.cites_a_pr([{"event": "labeled"}, pr]))
        self.assertFalse(issue_labels.cites_a_pr([issue, {"event": "labeled"}]))
        self.assertFalse(issue_labels.cites_a_pr([{"event": "cross-referenced", "source": None}]))


if __name__ == "__main__":
    unittest.main()
