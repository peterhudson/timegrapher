"""Offline tests that CI's regress jobs run every test that reads the corpus
(#3410). Without the corpus such a test passes without checking anything, and
only those jobs have it. Reads the workflow and the tests as text."""

import pathlib
import re
import shlex
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[2]
READS = 'var_os("TIMEGRAPHER_CORPUS")'


def commands(workflow):
    """The regress job's `cargo test` lines: (crate, programs, filters)."""
    job = re.search(r"(?ms)^  regress:\n(.*?)(?=^  [\w-]+:|\Z)", workflow).group(1)
    found = []
    for line in re.findall(r"(?m)^\s*(cargo test .*?)(?: 2>&1.*)?$", job):
        words = iter(shlex.split(line)[2:])
        crate, programs, filters = None, set(), []
        for w in words:
            if w == "-p":
                crate = next(words)
            elif w == "--test":
                programs.add(next(words))
            elif w in ("--lib", "--bins"):
                programs.add("src")
            elif not w.startswith("-"):
                filters.append(w)
        found.append((crate, programs, filters))
    return found


def corpus_tests(crate):
    """Each function of `crate` that asks for the corpus: (program, name)."""
    manifest = (crate / "Cargo.toml").read_text(encoding="utf-8")
    own = set(re.findall(r'(?m)^\[\[test\]\]\nname = "(\w+)"$', manifest))
    found = []
    for path in sorted(crate.rglob("*.rs")):
        text = path.read_text(encoding="utf-8")
        parts = path.relative_to(crate).with_suffix("").parts
        for at in [m.start() for m in re.finditer(re.escape(READS), text)]:
            function = re.findall(r"\bfn (\w+)", text[:at])[-1]
            if parts[0] == "src":
                found.append(("src", "::".join([*parts[1:], function])))
            elif parts[1] in own:
                found.append((parts[1], function))
            else:
                found.append(("all", "::".join([*parts[1:], function])))
    return found


def not_run(crate, workflow):
    """The corpus tests of `crate` that no regress command runs."""
    runs = [(programs, filters) for name, programs, filters in commands(workflow) if name == crate.name]
    return [
        f"{program}: {test}"
        for program, test in corpus_tests(crate)
        if not any(
            (not programs or program in programs) and (not filters or any(f in test for f in filters))
            for programs, filters in runs
        )
    ]


class CorpusTestsRun(unittest.TestCase):
    def test_the_regress_jobs_run_every_corpus_test(self):
        workflow = (ROOT / ".github/workflows/ci.yml").read_text(encoding="utf-8")
        crates = [c.parent for c in sorted(ROOT.glob("crates/*/Cargo.toml")) if corpus_tests(c.parent)]
        self.assertGreaterEqual(len(crates), 4)
        for crate in crates:
            self.assertEqual(not_run(crate, workflow), [], f"{crate.name}: name it in ci.yml's regress job")


if __name__ == "__main__":
    unittest.main()
