"""Offline tests of the workstation runner rule (agents#48): linux_runner.sh
picks the self-hosted otg-linux runners (or tg-linux, their name before
#2606) only for our own code, with the switch on and a runner online, and
ci.yml sends only the heavy Linux jobs there. A fake `gh` stands in for the
API; no network."""

import json

import os
import pathlib
import re
import shutil
import subprocess
import tempfile
import time
import unittest

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parents[1]
SCRIPT = HERE / "linux_runner.sh"
PREP = HERE / "self_hosted_prep.sh"
WORKFLOW = (ROOT / ".github/workflows/ci.yml").read_text(encoding="utf-8")
HOSTED = '"ubuntu-24.04"'
SELF = '["self-hosted","otg-linux"]'
OLD = '["self-hosted","tg-linux"]'
PICKS = {"test-linux": "linux_test", "quick": "linux_quick", "regress": "linux_regress"}


def jobs():
    body = WORKFLOW.split("\njobs:\n", 1)[1]
    parts = re.split(r"(?m)^  ([\w-]+):\n", body)
    return dict(zip(parts[1::2], parts[2::2]))


@unittest.skipIf(os.name == "nt" or not shutil.which("bash"), "needs bash")
class Script(unittest.TestCase):
    def run_script(self, gh_output="5 0", gh_status=0, **env):
        with tempfile.TemporaryDirectory() as tmp:
            tmp = pathlib.Path(tmp)
            calls = tmp / "calls"
            fake = tmp / "gh"
            fake.write_text(f'#!/bin/sh\necho "$@" >> "{calls}"\necho "{gh_output}"\nexit {gh_status}\n')
            fake.chmod(0o755)
            out = tmp / "out"
            full = {"PATH": f"{tmp}:{os.environ['PATH']}", "GITHUB_OUTPUT": str(out),
                    "REPO": "peterhudson/timegrapher", "TRUSTED": "true", "SWITCH": "",
                    "GH_TOKEN": "t"}
            full.update(env)
            subprocess.run(["bash", str(SCRIPT)], env=full, check=True, capture_output=True)
            called = calls.read_text() if calls.exists() else ""
            picks = dict(line.split("=", 1) for line in out.read_text().split())
            return picks, called

    def picks(self, test, regress, quick, heavy=HOSTED):
        return {"test": test, "regress": regress, "heavy": heavy, "quick": quick}

    def test_groups_go_to_the_workstation_only_when_they_fit_on_idle_runners(self):
        cases = {
            "5": self.picks(SELF, SELF, SELF),
            "4": self.picks(SELF, SELF, SELF),
            "3": self.picks(SELF, SELF, SELF),
            "2": self.picks(SELF, HOSTED, SELF),
            "1": self.picks(HOSTED, SELF, SELF),
            "0": self.picks(HOSTED, HOSTED, HOSTED),
        }
        for idle, want in cases.items():
            with self.subTest(idle=idle):
                got, called = self.run_script(gh_output=f"{idle} 0")
                self.assertEqual(got, want)
                self.assertIn("repos/peterhudson/timegrapher/actions/runners", called)

    def test_arm_a_puts_all_three_regress_checks_on_the_workstation_together(self):
        cases = {
            "5": self.picks(SELF, SELF, SELF, heavy=SELF),
            "4": self.picks(HOSTED, SELF, SELF, heavy=SELF),
            "3": self.picks(HOSTED, SELF, SELF, heavy=SELF),
            "2": self.picks(SELF, HOSTED, SELF),
            "1": self.picks(HOSTED, HOSTED, SELF),
            "0": self.picks(HOSTED, HOSTED, HOSTED),
        }
        for idle, want in cases.items():
            with self.subTest(idle=idle):
                got, _ = self.run_script(gh_output=f"{idle} 0", REGRESS="all")
                self.assertEqual(got, want)
        # Anything but "all" is arm B.
        got, _ = self.run_script(gh_output="5 0", REGRESS="mcp")
        self.assertEqual(got, self.picks(SELF, SELF, SELF))

    def test_runners_still_named_tg_linux_take_the_jobs_until_moved(self):
        # The fake gh prints "<idle otg-linux> <idle tg-linux>".
        cases = {
            "0 5": self.picks(OLD, OLD, OLD),
            "0 3": self.picks(OLD, OLD, OLD),
            "2 3": self.picks(OLD, OLD, OLD),
            "3 3": self.picks(SELF, SELF, SELF),
            "1 0": self.picks(HOSTED, SELF, SELF),
            "0 0": self.picks(HOSTED, HOSTED, HOSTED),
        }
        for counts, want in cases.items():
            with self.subTest(counts=counts):
                got, _ = self.run_script(gh_output=counts)
                self.assertEqual(got, want)

    @unittest.skipIf(not shutil.which("jq"), "needs jq")
    def test_the_api_query_counts_idle_runners_of_each_label(self):
        script = SCRIPT.read_text(encoding="utf-8")
        query = script.split("\nfilter='", 1)[1].split("'\n", 1)[0]
        def runner(label, status="online", busy=False):
            return {"status": status, "busy": busy,
                    "labels": [{"name": "self-hosted"}, {"name": label}]}
        api = {"runners": [runner("otg-linux"), runner("otg-linux", busy=True),
                           runner("tg-linux"), runner("tg-linux"),
                           runner("tg-linux", status="offline"), runner("linux-other")]}
        got = subprocess.run(["jq", "-r", query], input=json.dumps(api), text=True,
                             capture_output=True, check=True).stdout.strip()
        self.assertEqual(got, "1 2")

    def test_busy_runners_do_not_count(self):
        script = SCRIPT.read_text(encoding="utf-8")
        self.assertIn('select(.status == "online" and .busy == false)', script)

    def test_a_fork_never_goes_to_the_workstation_and_the_api_is_not_asked(self):
        got, called = self.run_script(TRUSTED="false")
        self.assertEqual(got, self.picks(HOSTED, HOSTED, HOSTED))
        self.assertEqual(called, "")

    def test_the_switch_off_no_token_or_no_api_mean_github(self):
        for env in ({"SWITCH": "off"}, {"GH_TOKEN": ""},
                    {"gh_status": 1, "gh_output": ""}, {"gh_output": "garbage"},
                    {"gh_output": "5"}, {"gh_output": "5 x"}, {"gh_output": "5 5 5"}):
            with self.subTest(env=env):
                got, _ = self.run_script(**env)
                self.assertEqual(got, self.picks(HOSTED, HOSTED, HOSTED))


@unittest.skipIf(os.name == "nt" or not shutil.which("bash"), "needs bash")
class Prep(unittest.TestCase):
    def run_prep(self, **env):
        with tempfile.TemporaryDirectory() as tmp:
            tmp = pathlib.Path(tmp)
            (tmp / "work").mkdir()
            out = tmp / "env"
            full = {"PATH": os.environ["PATH"], "HOME": str(tmp / "home"),
                    "RUNNER_NAME": "r1", "GITHUB_ENV": str(out), "OTG_MIN_FREE_GB": "0"}
            full.update({k: v.format(tmp=tmp) for k, v in env.items()})
            subprocess.run(["bash", str(PREP)], env=full, cwd=tmp / "work", check=True,
                           capture_output=True)
            target = os.readlink(tmp / "work" / "target")
            return (out.read_text().strip().replace(str(tmp), "{tmp}"),
                    target.replace(str(tmp), "{tmp}"))

    def test_the_cache_setting_is_read_under_its_otg_name_then_its_tg_name(self):
        cases = [
            ({"OTG_CACHE": "{tmp}/new", "TG_CACHE": "{tmp}/old"}, "{tmp}/new"),
            ({"TG_CACHE": "{tmp}/old"}, "{tmp}/old"),
            ({}, "{tmp}/home/otg-cache/r1"),
        ]
        for env, cache in cases:
            with self.subTest(env=env):
                written, target = self.run_prep(**env)
                self.assertEqual(target, f"{cache}/target")
                self.assertEqual(written, f"OTG_CACHE={cache}\nHOME={cache}/home")

    def test_each_runner_gets_a_home_of_its_own(self):
        # #2730: five runners shared one ~, and install-action's
        # ~/.install-action/tmp was deleted under another runner's install.
        homes = set()
        for runner in ("1", "2"):
            written, _ = self.run_prep(OTG_CACHE=f"{{tmp}}/cache/{runner}")
            lines = dict(line.split("=", 1) for line in written.splitlines())
            self.assertEqual(lines["HOME"], f"{{tmp}}/cache/{runner}/home")
            homes.add(lines["HOME"])
        self.assertEqual(len(homes), 2)

    def test_temp_files_go_in_the_runners_temp_folder(self):
        # 2 Dec: tests' scratch folders filled the runners' private /tmp,
        # which is RAM-backed and emptied only when the service restarts.
        written, _ = self.run_prep(OTG_CACHE="{tmp}/cache", RUNNER_TEMP="{tmp}/_temp")
        lines = dict(line.split("=", 1) for line in written.splitlines())
        self.assertEqual(lines["TMPDIR"], "{tmp}/_temp")
        written, _ = self.run_prep(OTG_CACHE="{tmp}/cache")
        self.assertNotIn("TMPDIR=", written)

    def sweep(self, mount_root):
        # A fake /tmp with an old folder and a new one, and a fake mount
        # table whose /tmp has the given root.
        with tempfile.TemporaryDirectory() as tmp:
            tmp = pathlib.Path(tmp)
            (tmp / "work").mkdir()
            fake = tmp / "faketmp"
            (fake / "old").mkdir(parents=True)
            (fake / "old" / "f").write_text("x")
            (fake / "new").mkdir()
            hour_ago = time.time() - 3600
            os.utime(fake / "old", (hour_ago, hour_ago))
            mounts = tmp / "mountinfo"
            # As a runner service sees it: the shared /tmp, then its own
            # stacked on top, then its private /var/tmp after both (so a
            # rule that read the last mount of any kind would miss /tmp).
            mounts.write_text("3371 3325 0:43 / /tmp rw,noatime - tmpfs tmpfs rw\n"
                              f"3500 3371 0:43 {mount_root} /tmp rw,noatime - tmpfs tmpfs rw\n"
                              "3501 3325 259:2 /var/tmp/systemd-private-ab94-x/tmp /var/tmp "
                              "rw,noatime - ext4 /dev/nvme0n1p2 rw\n")
            env = {"PATH": os.environ["PATH"], "HOME": str(tmp / "home"),
                   "OTG_CACHE": str(tmp / "cache"), "GITHUB_ENV": str(tmp / "env"),
                   "OTG_MIN_FREE_GB": "0", "OTG_TMP_ROOT": str(fake),
                   "OTG_MOUNTINFO": str(mounts)}
            subprocess.run(["bash", str(PREP)], env=env, cwd=tmp / "work", check=True,
                           capture_output=True)
            return sorted(p.name for p in fake.iterdir())

    def test_a_private_tmp_loses_what_older_jobs_left(self):
        # 2 Dec: 47 GB of old jobs' scratch folders in the runners' private
        # /tmp, which only a service restart (and a sudo prompt) cleared.
        root = "/systemd-private-ab94-actions.runner.x.service-4FdqDV/tmp"
        self.assertEqual(self.sweep(root), ["new"])

    def test_a_shared_tmp_is_never_swept(self):
        self.assertEqual(self.sweep("/"), ["new", "old"])

    def test_the_home_folder_is_made(self):
        with tempfile.TemporaryDirectory() as tmp:
            tmp = pathlib.Path(tmp)
            (tmp / "work").mkdir()
            env = {"PATH": os.environ["PATH"], "HOME": str(tmp / "shared"),
                   "OTG_CACHE": str(tmp / "cache"), "GITHUB_ENV": str(tmp / "env"),
                   "OTG_MIN_FREE_GB": "0"}
            subprocess.run(["bash", str(PREP)], env=env, cwd=tmp / "work", check=True,
                           capture_output=True)
            self.assertTrue((tmp / "cache" / "home").is_dir())

    def test_the_settings_fall_back_to_their_tg_names(self):
        script = PREP.read_text(encoding="utf-8")
        self.assertIn('max="${OTG_TARGET_MAX_GB:-${TG_TARGET_MAX_GB:-60}}"', script)
        self.assertIn('floor="${OTG_MIN_FREE_GB:-${TG_MIN_FREE_GB:-100}}"', script)

    def test_the_workflow_reads_the_cache_under_the_name_prep_writes(self):
        self.assertEqual(WORKFLOW.count('"$OTG_CACHE/corpus-audio"'), 2)
        self.assertNotIn("TG_CACHE", WORKFLOW.replace("OTG_CACHE", ""))


class Workflow(unittest.TestCase):
    def test_prep_runs_before_any_tool_install_on_the_workstation(self):
        # A workstation job gets its own home from the prep step (#2730),
        # so every install-action step must come after it.
        found = jobs()
        for name in list(PICKS) + ["regress"]:
            text = found[name]
            if "*test-steps" in text:
                text = found["test"]
            with self.subTest(job=name):
                prep = text.index("bash .github/ci/self_hosted_prep.sh")
                self.assertLess(text.index("- uses: actions/checkout@v7"), prep)
                for install in re.finditer(r"uses: taiki-e/install-action", text):
                    self.assertLess(prep, install.start())

    def test_only_the_heavy_linux_jobs_can_run_on_the_workstation(self):
        found = jobs()
        for name, text in found.items():
            with self.subTest(job=name):
                if name == "regress":
                    # Engine and app always on GitHub's runners; only MCP picks.
                    self.assertIn("runs-on: ${{ fromJSON(matrix.check == 'mcp' && needs.mode.outputs."
                                  "linux_regress || needs.mode.outputs.linux_regress_heavy) }}", text)
                    self.assertIn("check: [engine, app, mcp]", text)
                    self.assertIn("permissions:\n      contents: read\n", text)
                elif name in PICKS:
                    self.assertIn(f"runs-on: ${{{{ fromJSON(needs.mode.outputs.{PICKS[name]}) }}}}", text)
                    self.assertIn("permissions:\n      contents: read\n", text)
                else:
                    self.assertNotIn("needs.mode.outputs.linux_", text)
                    self.assertNotIn("self-hosted", re.findall(r"(?m)^    runs-on: .*$", text)[0])

    def test_forks_and_dependabot_are_never_trusted(self):
        mode = jobs()["mode"]
        self.assertIn("github.event.pull_request.head.repo.full_name == github.repository", mode)
        self.assertIn("!github.event.pull_request.head.repo.fork", mode)
        self.assertIn("github.event.pull_request.user.login != 'dependabot[bot]'", mode)
        for group in ("test", "regress", "quick"):
            self.assertIn(f"linux_{group}: ${{{{ steps.runner.outputs.{group} }}}}", mode)
        self.assertIn("linux_regress_heavy: ${{ steps.runner.outputs.heavy }}", mode)
        self.assertIn("REGRESS: ${{ vars.SELF_HOSTED_REGRESS }}", mode)
        self.assertIn(".github/ci/linux_runner.sh", mode)

    def test_github_runner_only_steps_are_skipped_on_the_workstation(self):
        for step in re.findall(r"(?ms)^      - uses: Swatinem/rust-cache@v2\n        if: ([^\n]*)", WORKFLOW):
            self.assertIn("runner.environment == 'github-hosted'", step)
        self.assertRegex(WORKFLOW, r"Make disk room for the corpus audio\n        if: [^\n]*runner.environment == 'github-hosted'")
        self.assertRegex(WORKFLOW, r"Corpus audio cache\n        id: audio\n        if: [^\n]*runner.environment == 'github-hosted'")


if __name__ == "__main__":
    unittest.main()
