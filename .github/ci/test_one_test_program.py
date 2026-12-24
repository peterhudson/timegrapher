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
    # Cargo takes tests/<name>.rs and tests/<name>/main.rs for a program.
    files = {p.stem for p in (crate / "tests").glob("*.rs")} | {p.parent.name for p in (crate / "tests").glob("*/main.rs")}
    return sorted(files - named)


class OneTestProgram(unittest.TestCase):
    def test_every_test_file_runs(self):
        crates = [c for c in sorted(CRATES.iterdir()) if (c / "tests").is_dir()]
        self.assertGreaterEqual(len(crates), 3)
        for crate in crates:
            self.assertEqual(not_run(crate), [], f"{crate.name}: add `mod <name>;` to tests/all.rs")

    def test_a_file_that_sets_the_environment_has_a_program_of_its_own(self):
        # `cargo test` runs a program's tests as threads of one process, which
        # share the environment. nextest gives each test its own process.
        for every in sorted(CRATES.glob("*/tests/all.rs")):
            for name in re.findall(r"(?m)^mod (\w+);$", every.read_text(encoding="utf-8")):
                text = (every.parent / f"{name}.rs").read_text(encoding="utf-8")
                self.assertNotRegex(text, r"\b(set_var|remove_var|set_current_dir)\(",
                                    f"{name}.rs: give it a [[test]] in Cargo.toml instead of a line in all.rs")


if __name__ == "__main__":
    unittest.main()
