"""Every file of a crate's tests folder is in one of its test programs
(#3774). The crates turn cargo's own search for them off, so a new file that
tests/all.rs doesn't name would never run, and nothing would say so."""

import pathlib
import re
import unittest

CRATES = pathlib.Path(__file__).resolve().parents[2] / "crates"


def not_run(crate):
    """The test files of `crate` that no program of its own holds."""
    manifest = (crate / "Cargo.toml").read_text(encoding="utf-8")
    if "\nautotests = false\n" not in manifest:
        return []
    named = set(re.findall(r'(?m)^\[\[test\]\]\nname = "(\w+)"$', manifest))
    if "all" in named:
        named |= set(re.findall(r"(?m)^mod (\w+);$", (crate / "tests/all.rs").read_text(encoding="utf-8")))
    return sorted(p.stem for p in (crate / "tests").glob("*.rs") if p.stem not in named)


class OneTestProgram(unittest.TestCase):
    def test_every_test_file_runs(self):
        crates = [c for c in sorted(CRATES.iterdir()) if (c / "tests").is_dir()]
        self.assertGreaterEqual(len(crates), 3)
        for crate in crates:
            self.assertEqual(not_run(crate), [], f"{crate.name}: add `mod <name>;` to tests/all.rs")


if __name__ == "__main__":
    unittest.main()
