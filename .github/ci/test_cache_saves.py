"""Offline tests that ci.yml saves no Actions cache from a pull request
(agents#47, Colin 43). A pull request's cache is kept under its own ref,
where no other run can restore it, and it pushes main's caches out of the
repository's 10 GB by age (the macOS rust cache missed this way). Reads the
workflow as text (no YAML library on every runner); no network or git."""

import pathlib
import re
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[2]
WORKFLOW = (ROOT / ".github/workflows/ci.yml").read_text(encoding="utf-8")
ON_MAIN = "github.ref == 'refs/heads/main'"


def indent(line):
    return len(line) - len(line.lstrip(" "))


def steps_using(workflow, action):
    """The text of each step whose `uses:` names `action` (any version)."""
    lines = workflow.splitlines()
    found = []
    pattern = re.compile(r"^\s*(?:- )?uses: " + re.escape(action) + r"@")
    for i, line in enumerate(lines):
        if not pattern.match(line):
            continue
        start = i
        while not lines[start].lstrip().startswith("- "):
            start -= 1
        dash = indent(lines[start])
        end = i + 1
        while end < len(lines) and (not lines[end].strip() or indent(lines[end]) > dash):
            end += 1
        found.append("\n".join(lines[start:end]))
    return found


def field(step, name):
    """The one-line value of `name:` in a step (its own or under `with:`)."""
    got = re.search(r"(?m)^\s*(?:- )?" + name + r": (.*)$", step)
    return got.group(1).strip() if got else None


def only_on_main(expression):
    """True when the expression can be true only on main: main's test is
    one term of a chain of && with no ||, so no other term can stand in."""
    if expression is None or "||" in expression:
        return False
    inner = expression.strip()
    if inner.startswith("${{") and inner.endswith("}}"):
        inner = inner[3:-2]
    return ON_MAIN in [term.strip() for term in inner.split("&&")]


def problems(workflow):
    """Each cache step that could save from a pull request."""
    bad = []
    for step in steps_using(workflow, "actions/cache"):
        # The plain action saves at the end of any passing job.
        bad.append(f"actions/cache saves on every event:\n{step}")
    for step in steps_using(workflow, "actions/cache/save"):
        if not only_on_main(field(step, "if")):
            bad.append(f"actions/cache/save not only on main:\n{step}")
    for step in steps_using(workflow, "Swatinem/rust-cache"):
        save_if = field(step, "save-if")
        if save_if != "false" and not only_on_main(save_if):
            bad.append(f"rust-cache save-if not only on main:\n{step}")
    return bad


class NoCacheSaveOffMain(unittest.TestCase):
    def test_no_cache_step_saves_off_main(self):
        self.assertEqual(problems(WORKFLOW), [])

    def test_every_cache_kind_is_found(self):
        # So the test above cannot pass by finding nothing.
        self.assertGreaterEqual(len(steps_using(WORKFLOW, "Swatinem/rust-cache")), 3)

    def test_the_corpus_audio_is_in_no_cache(self):
        # It filled the repository's whole 10 GB, and Linux's builds found no
        # cache of theirs (#3774).
        self.assertEqual(steps_using(WORKFLOW, "actions/cache/restore"), [])
        self.assertEqual(steps_using(WORKFLOW, "actions/cache/save"), [])

    def test_the_old_shapes_are_caught(self):
        old = """jobs:
  a:
    steps:
      - uses: Swatinem/rust-cache@v2
        with:
          save-if: ${{ matrix.part != '2/2' }}
      - name: Corpus audio cache
        uses: actions/cache@v6
        with:
          key: k
      - uses: actions/cache/save@v6
        if: github.ref == 'refs/heads/main' || github.event_name == 'pull_request'
      - uses: Swatinem/rust-cache@v2
"""
        self.assertEqual(len(problems(old)), 4)

    def test_main_as_one_term_of_an_and_chain_passes(self):
        self.assertTrue(only_on_main("${{ github.ref == 'refs/heads/main' && matrix.check == 'app' }}"))
        self.assertTrue(only_on_main("success() && github.ref == 'refs/heads/main'"))
        self.assertFalse(only_on_main("${{ github.ref != 'refs/heads/main' }}"))
        self.assertFalse(only_on_main(None))


if __name__ == "__main__":
    unittest.main()
