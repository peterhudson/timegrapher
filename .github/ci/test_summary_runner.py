"""Offline tests of where ci.yml's two test summaries run (Colin 29, 29 Nov):
`test (ubuntu-24.04)` and `test (macos-latest)` only read their halves'
results, so they take the workstation when one of its runners is idle as
the halves end, and GitHub's ubuntu-24.04 otherwise. Their names and their
pass/fail rule stay as they were. Reads ci.yml as text (no YAML library on
every runner); a fake `gh` stands in for the runners API; no network."""

import os
import pathlib
import re
import shutil
import subprocess
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parents[1]
SCRIPT = HERE / "linux_runner.sh"
WORKFLOW = (ROOT / ".github/workflows/ci.yml").read_text(encoding="utf-8")
HOSTED = '"ubuntu-24.04"'
SELF = '["self-hosted","otg-linux"]'
SUMMARIES = {"test-linux-result": ("test-linux", "Linux"), "test-macos-result": ("test-macos", "macOS")}


def jobs():
    body = WORKFLOW.split("\njobs:\n", 1)[1]
    parts = re.split(r"(?m)^  ([\w-]+):\n", body)
    return dict(zip(parts[1::2], parts[2::2]))


def summary_step():
    """The Summary runner step's text, from the shared test steps."""
    found = re.search(r"(?ms)^      - name: Summary runner\n(.*?)(?=^      - |^\n)", WORKFLOW)
    assert found, "no Summary runner step"
    return found.group(1)


def runs_on(output):
    """GitHub's `fromJSON(output || '"ubuntu-24.04"')`: an empty or missing
    output is falsy, so the summary falls back to GitHub's runner."""
    return output or HOSTED


class Workflow(unittest.TestCase):
    def test_summaries_keep_their_names_and_rule(self):
        found = jobs()
        for name, (halves, label) in SUMMARIES.items():
            with self.subTest(name):
                text = found[name]
                # The required check's name (branch protection, release gate).
                self.assertIn("    name: test (${{ matrix.os }})\n", text)
                # Not run when cancelled; not run (so never "passing") when
                # its halves were skipped; run after a failed half, to fail.
                # macOS's goes by its build job (a failed build skips the
                # halves, and the summary must fail then). It also runs, to
                # say so, when its jobs skipped on a push to main whose tree
                # already passed (tested_at.py), and so needs the mode job.
                if name == "test-macos-result":
                    self.assertIn("    needs: [mode, build-macos, test-macos]\n", text)
                    self.assertIn('          test "$BUILD" = success\n', text)
                    self.assertIn("    if: ${{ !cancelled() && (needs.build-macos.result != 'skipped'"
                                  " || needs.mode.outputs.macos_tested_at != '') }}\n", text)
                else:
                    self.assertIn(f"    needs: {halves}\n", text)
                    self.assertIn(f"    if: ${{{{ !cancelled() && needs.{halves}.result != 'skipped' }}}}\n", text)
                self.assertIn(f"          RESULT: ${{{{ needs.{halves}.result }}}}\n", text)
                self.assertIn('          test "$RESULT" = success\n', text)
                # Its one step needs no checkout, so any runner will do.
                self.assertNotIn("actions/checkout", text)

    def test_summaries_run_where_their_halves_found_room(self):
        found = jobs()
        for name, (halves, _) in SUMMARIES.items():
            with self.subTest(name):
                self.assertIn(
                    f"    runs-on: ${{{{ fromJSON(needs.{halves}.outputs.summary_runner || '{HOSTED}') }}}}\n",
                    found[name])
                self.assertIn("    outputs:\n      summary_runner: ${{ steps.summary.outputs.quick }}\n",
                              found[halves])
                if halves == "test-linux":
                    self.assertIn("    steps: *test-steps\n", found[halves])
                else:
                    # macOS's halves have steps of their own (they run the
                    # build job's archive), with the same Summary runner.
                    self.assertIn("      - name: Summary runner\n        id: summary\n", found[halves])
                    self.assertIn("        run: bash .github/ci/linux_runner.sh\n", found[halves])

    def test_the_step_asks_after_a_failure_never_fails_a_half_and_skips_windows(self):
        step = summary_step()
        self.assertIn("        id: summary\n", step)
        # A failed half still asks (its summary must run, and fail); a
        # cancelled one does not, and its summary does not run either.
        # Windows (job `test`) has no summary.
        self.assertIn("        if: ${{ !cancelled() && github.job != 'test' }}\n", step)
        self.assertIn("        continue-on-error: true\n", step)
        self.assertIn("        run: bash .github/ci/linux_runner.sh\n", step)
        # The token only for our own code, as mode decided it.
        self.assertIn("          GH_TOKEN: ${{ needs.mode.outputs.trusted == 'true' "
                      "&& secrets.RUNNER_STATUS_TOKEN || '' }}\n", step)
        self.assertIn("          TRUSTED: ${{ needs.mode.outputs.trusted }}\n", step)
        self.assertIn("          SWITCH: ${{ vars.SELF_HOSTED_LINUX }}\n", step)
        mode = jobs()["mode"]
        self.assertIn("      trusted: ${{ steps.runner.outputs.trusted }}\n", mode)
        self.assertIn('          echo "trusted=$TRUSTED" >> "$GITHUB_OUTPUT"\n', mode)

    def test_no_output_means_githubs_runner(self):
        self.assertEqual(runs_on(""), HOSTED)
        self.assertEqual(runs_on(SELF), SELF)


@unittest.skipIf(os.name == "nt" or not shutil.which("bash"), "needs bash")
class DryRun(unittest.TestCase):
    """The step's own command, with the env ci.yml gives it, and the
    summary's runs-on worked out from what it writes."""

    def summary_runner(self, idle="0 0", gh_status=0, **env):
        with tempfile.TemporaryDirectory() as tmp:
            tmp = pathlib.Path(tmp)
            fake = tmp / "gh"
            fake.write_text(f'#!/bin/sh\necho "{idle}"\nexit {gh_status}\n')
            fake.chmod(0o755)
            out = tmp / "out"
            full = {"PATH": f"{tmp}:{os.environ['PATH']}", "GITHUB_OUTPUT": str(out),
                    "REPO": "peterhudson/timegrapher", "TRUSTED": "true", "SWITCH": "",
                    "GH_TOKEN": "t"}
            full.update(env)
            subprocess.run(["bash", str(SCRIPT)], env=full, check=True, capture_output=True)
            picks = dict(line.split("=", 1) for line in out.read_text().split())
            return runs_on(picks.get("quick", ""))

    def test_one_idle_workstation_runner_takes_the_summary(self):
        self.assertEqual(self.summary_runner(idle="1 0"), SELF)
        self.assertEqual(self.summary_runner(idle="5 0"), SELF)

    def test_otherwise_githubs_runner(self):
        cases = {
            "all busy": {"idle": "0 0"},
            "a fork or Dependabot": {"idle": "5 0", "TRUSTED": "false", "GH_TOKEN": ""},
            "switch off (otg-runner pause)": {"idle": "5 0", "SWITCH": "off"},
            "no token": {"idle": "5 0", "GH_TOKEN": ""},
            "API error": {"idle": "5 0", "gh_status": 1},
        }
        for case, env in cases.items():
            with self.subTest(case):
                self.assertEqual(self.summary_runner(**env), HOSTED)


@unittest.skipIf(os.name == "nt" or not shutil.which("bash") or not shutil.which("jq"), "needs bash and jq")
class WithoutGh(unittest.TestCase):
    """A test half on the workstation, which has curl and jq but no gh
    (otg-runner.sh's PACKAGES): the same answer through curl, the token on
    curl's stdin, never its command line. PATH holds only the fakes and jq."""

    RUNNERS = ('{"runners": ['
               '{"status": "online", "busy": false, "labels": [{"name": "self-hosted"}, {"name": "otg-linux"}]},'
               '{"status": "online", "busy": true, "labels": [{"name": "self-hosted"}, {"name": "otg-linux"}]},'
               '{"status": "offline", "busy": false, "labels": [{"name": "self-hosted"}, {"name": "otg-linux"}]}]}')

    def run_without_gh(self, body, curl_status=0):
        with tempfile.TemporaryDirectory() as tmp:
            tmp = pathlib.Path(tmp)
            bin_dir = tmp / "bin"
            bin_dir.mkdir()
            (bin_dir / "jq").symlink_to(shutil.which("jq"))
            seen = tmp / "seen"
            (tmp / "body.json").write_text(body + "\n")
            curl = bin_dir / "curl"
            curl.write_text(f'#!{shutil.which("bash")}\n'
                            f'echo "argv: $*" > "{seen}"\n'
                            f'IFS= read -r given; echo "stdin: $given" >> "{seen}"\n'
                            f'[ {curl_status} = 0 ] || exit {curl_status}\n'
                            f'while IFS= read -r line; do echo "$line"; done < "{tmp / "body.json"}"\n')
            curl.chmod(0o755)
            out = tmp / "out"
            env = {"PATH": str(bin_dir), "GITHUB_OUTPUT": str(out), "REPO": "peterhudson/timegrapher",
                   "TRUSTED": "true", "SWITCH": "", "GH_TOKEN": "secret-token"}
            subprocess.run([shutil.which("bash"), str(SCRIPT)], env=env, check=True, capture_output=True)
            picks = dict(line.split("=", 1) for line in out.read_text().split())
            return runs_on(picks.get("quick", "")), seen.read_text()

    def test_one_idle_runner_read_through_curl(self):
        got, seen = self.run_without_gh(self.RUNNERS)
        self.assertEqual(got, SELF)
        argv, stdin = seen.splitlines()
        self.assertIn("https://api.github.com/repos/peterhudson/timegrapher/actions/runners?per_page=100", argv)
        self.assertNotIn("secret-token", argv)
        self.assertEqual(stdin, 'stdin: header = "Authorization: Bearer secret-token"')

    def test_none_idle_or_curl_fails_means_githubs_runner(self):
        busy = self.RUNNERS.replace('"busy": false', '"busy": true')
        self.assertEqual(self.run_without_gh(busy)[0], HOSTED)
        self.assertEqual(self.run_without_gh(self.RUNNERS, curl_status=22)[0], HOSTED)


if __name__ == "__main__":
    unittest.main()
