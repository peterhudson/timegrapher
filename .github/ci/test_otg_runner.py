"""Offline tests of the workstation runners' script (#2601): an install with
a smaller COUNT removes the runners above it, and pause reaches every runner
service present. The script is sourced with fake sudo, systemctl, gh and
pgrep on PATH; nothing touches the machine. No network."""

import os
import pathlib
import shutil
import subprocess
import tempfile
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[2]
SCRIPT = ROOT / ".github/self-hosted/otg-runner.sh"
SVC = "actions.runner.peterhudson-timegrapher.otg-linux-{}.service"

NEEDS_BASH = unittest.skipIf(os.name == "nt" or not shutil.which("bash"), "needs bash")

FAKES = {
    # Drops sudo's own options and runs the rest, noting whom it ran as.
    "sudo": """#!/usr/bin/env bash
as=root
while [ "${1:-}" != "${1#-}" ]; do
  case "$1" in -u) as="$2"; shift 2 ;; *) shift ;; esac
done
echo "sudo-as $as" >> "$LOG"
FAKE_AS="$as" exec "$@"
""",
    "systemctl": """#!/usr/bin/env bash
if [ "$1" = list-unit-files ]; then
  [ -f "$FAKE_UNITS" ] && sed 's/$/ disabled enabled/' "$FAKE_UNITS"
  exit 0
fi
[ "$1" = is-active ] && { echo inactive; exit 3; }
echo "systemctl $*" >> "$LOG"
""",
    "gh": """#!/usr/bin/env bash
echo "gh ${FAKE_AS:-me} $*" >> "$LOG"
if [ -n "${FAKE_TOKEN_FOR:-}" ] && [ "${FAKE_AS:-me}" = "$FAKE_TOKEN_FOR" ] \\
   && [ "$1 $2 $3" = "api -X POST" ]; then echo removal-token; exit 0; fi
exit 1
""",
    "pgrep": "#!/usr/bin/env bash\nexit 1\n",
}

CONFIG_SH = """#!/usr/bin/env bash
echo "config.sh $(basename "$PWD") $*" >> "$LOG"
"""


class Script(unittest.TestCase):
    def setUp(self):
        self.tmp = pathlib.Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.tmp)
        self.bin = self.tmp / "bin"
        self.bin.mkdir()
        for name, body in FAKES.items():
            (self.bin / name).write_text(body)
            (self.bin / name).chmod(0o755)
        self.home = self.tmp / "home"
        self.home.mkdir()
        self.units = self.tmp / "units"
        self.units.mkdir()
        self.log = self.tmp / "log"
        self.log.write_text("")
        self.conf = self.tmp / "otg-runner.conf"

    def runners(self, *numbers):
        """Registered runners with services, folders and build caches."""
        (self.tmp / "unit-list").write_text("".join(SVC.format(k) + "\n" for k in numbers))
        for k in numbers:
            d = self.home / f"runner-{k}"
            d.mkdir()
            (d / ".runner").write_text("{}")
            (d / "config.sh").write_text(CONFIG_SH)
            (d / "config.sh").chmod(0o755)
            (self.home / "cache" / str(k)).mkdir(parents=True)
            (self.units / SVC.format(k)).write_text("[Unit]\n")
            (self.units / (SVC.format(k) + ".d")).mkdir()

    def run_script(self, call, count=None, **env):
        if count is not None:
            self.conf.write_text(f"COUNT={count}\n")
        # otg names whatever /etc holds: a machine with /etc/tg-runner.conf
        # (the workstation's runners) would source as tg (Trevor 159).
        script = (f'source "{SCRIPT}"\nP=otg CMD=otg-runner USER_NAME=otgrunner LABEL=otg-linux\n'
                  f'HOME_DIR="{self.home}"\nUNITS="{self.units}"\nCONF="{self.conf}"\n'
                  f'HOOK="{self.tmp}/hook/job-started.sh"\n{call}\n')
        full_env = {"PATH": f"{self.bin}:{os.environ['PATH']}", "LOG": str(self.log),
                    "FAKE_UNITS": str(self.tmp / "unit-list"), **env}
        return subprocess.run(["bash", "-c", script], env=full_env, capture_output=True,
                              text=True)

    def calls(self, prefix):
        return [line for line in self.log.read_text().splitlines() if line.startswith(prefix)]

    @NEEDS_BASH
    def test_pause_stops_every_runner_service_beyond_the_saved_count(self):
        self.runners(1, 2, 3, 4, 5)
        got = self.run_script("cmd_pause", count=3)
        self.assertEqual(got.returncode, 0, got.stderr)
        self.assertEqual(self.calls("systemctl"),
                         ["systemctl disable --now " + " ".join(SVC.format(k) for k in range(1, 6))])

    @NEEDS_BASH
    def test_status_lists_every_runner_and_resume_starts_only_the_saved_count(self):
        self.runners(1, 2, 3, 4, 5)
        status = self.run_script("cmd_status", count=3)
        self.assertEqual(status.returncode, 0, status.stderr)
        for k in range(1, 6):
            self.assertIn(SVC.format(k), status.stdout)
        resume = self.run_script("cmd_resume", count=3)
        self.assertEqual(resume.returncode, 0, resume.stderr)
        self.assertEqual(self.calls("systemctl"),
                         ["systemctl enable --now " + " ".join(SVC.format(k) for k in range(1, 4))])

    @NEEDS_BASH
    def test_removing_a_runner_deregisters_it_and_deletes_its_service_folder_and_cache(self):
        self.runners(1, 2, 3, 4, 5)
        got = self.run_script('for k in 4 5; do remove_runner "$k" removal-token; done')
        self.assertEqual(got.returncode, 0, got.stderr)
        self.assertEqual(self.calls("config.sh"),
                         ["config.sh runner-4 remove --token removal-token",
                          "config.sh runner-5 remove --token removal-token"])
        self.assertEqual(self.calls("sudo-as"), ["sudo-as otgrunner", "sudo-as otgrunner"])
        self.assertEqual(self.calls("systemctl"), [f"systemctl disable --now {SVC.format(k)}"
                                                   for k in (4, 5)])
        for k in (4, 5):
            self.assertFalse((self.home / f"runner-{k}").exists())
            self.assertFalse((self.home / "cache" / str(k)).exists())
            self.assertFalse((self.units / SVC.format(k)).exists())
            self.assertFalse((self.units / (SVC.format(k) + ".d")).exists())
        for k in (1, 2, 3):
            self.assertTrue((self.home / f"runner-{k}" / ".runner").exists())
            self.assertTrue((self.home / "cache" / str(k)).exists())
            self.assertTrue((self.units / SVC.format(k)).exists())

    @NEEDS_BASH
    def test_install_with_a_smaller_count_and_no_removal_token_changes_nothing(self):
        self.runners(1, 2, 3, 4, 5)
        (self.bin / "id").write_text("#!/usr/bin/env bash\necho 0\n")
        (self.bin / "id").chmod(0o755)
        (self.bin / "apt-get").write_text('#!/usr/bin/env bash\necho "apt-get $*" >> "$LOG"\n')
        (self.bin / "apt-get").chmod(0o755)
        got = self.run_script("cmd_install - 3", count=5, SUDO_USER="peter")
        self.assertNotEqual(got.returncode, 0)
        self.assertIn("runners 4 5 are above COUNT 3 and need a removal token", got.stderr)
        self.assertEqual(self.calls("apt-get"), [])
        self.assertEqual(self.calls("systemctl"), [])
        self.assertEqual(self.calls("config.sh"), [])
        for k in range(1, 6):
            self.assertTrue((self.home / f"runner-{k}" / ".runner").exists())

    @NEEDS_BASH
    def test_the_removal_token_comes_from_the_argument_else_the_sudo_users_gh(self):
        given = self.run_script("remove_token given-token", SUDO_USER="peter",
                                FAKE_TOKEN_FOR="peter")
        self.assertEqual(given.stdout.strip(), "given-token")
        self.assertEqual(self.calls("gh"), [])
        fetched = self.run_script("remove_token", SUDO_USER="peter", FAKE_TOKEN_FOR="peter")
        self.assertEqual(fetched.stdout.strip(), "removal-token")
        self.assertEqual(self.calls("gh"), [
            "gh peter api -X POST repos/peterhudson/timegrapher/actions/runners/remove-token "
            "--jq .token"])
        none = self.run_script("remove_token", SUDO_USER="peter")
        self.assertEqual(none.stdout.strip(), "")

    @NEEDS_BASH
    def test_runners_above_count_are_found_from_services_and_folders(self):
        self.runners(1, 2, 3)
        (self.home / "runner-6").mkdir()
        (self.home / "runner-x").mkdir()
        (self.tmp / "unit-list").write_text(
            "".join(SVC.format(k) + "\n" for k in (1, 2, 3, 5)))
        got = self.run_script("known | sort -nu | tr '\\n' ' '")
        self.assertEqual(got.stdout.strip(), "1 2 3 5 6")

    def fake(self, name, body):
        (self.bin / name).write_text("#!/usr/bin/env bash\n" + body)
        (self.bin / name).chmod(0o755)

    @NEEDS_BASH
    def test_install_with_count_0_stops_before_any_change(self):
        self.runners(1, 2)
        self.fake("id", "echo 0\n")
        self.fake("apt-get", 'echo "apt-get $*" >> "$LOG"\n')
        got = self.run_script("cmd_install - 0", count=2)
        self.assertNotEqual(got.returncode, 0)
        self.assertIn("COUNT must be 1 or more", got.stderr)
        self.assertEqual(self.calls("apt-get"), [])
        self.assertEqual(self.calls("systemctl"), [])

    @NEEDS_BASH
    def test_the_removal_token_falls_back_to_roots_own_gh(self):
        for sudo_user in ({"SUDO_USER": "root"}, {}):
            with self.subTest(sudo_user=sudo_user):
                self.log.write_text("")
                got = self.run_script("remove_token", FAKE_TOKEN_FOR="me", **sudo_user)
                self.assertEqual(got.stdout.strip(), "removal-token")
                # Root's own login, not through sudo as root.
                self.assertEqual(self.calls("sudo-as"), [])
                self.assertEqual(len(self.calls("gh me api -X POST")), 1)

    @NEEDS_BASH
    def test_uninstall_reaches_runners_above_the_saved_count(self):
        self.runners(1, 2, 3, 4, 5)
        for k in range(1, 6):
            svc = self.home / f"runner-{k}" / "svc.sh"
            svc.write_text('#!/usr/bin/env bash\necho "svc.sh $(basename "$PWD") $*" >> "$LOG"\n')
            svc.chmod(0o755)
        self.fake("id", "echo 0\n")
        self.fake("userdel", 'echo "userdel $*" >> "$LOG"\n')
        self.fake("mountpoint", "exit 1\n")
        (self.tmp / "hook").mkdir()
        got = self.run_script("CMD=otg-runner-test-absent\ncmd_uninstall removal-token", count=3)
        self.assertEqual(got.returncode, 0, got.stderr)
        self.assertEqual(self.calls("config.sh"),
                         [f"config.sh runner-{k} remove --token removal-token" for k in range(1, 6)])

    @NEEDS_BASH
    def test_present_reads_only_numbered_runner_services(self):
        (self.tmp / "unit-list").write_text("".join(
            SVC.format(k) + "\n" for k in ("x", "4a", "", "5", "12")))
        got = self.run_script("present | tr '\\n' ' '")
        self.assertEqual(got.returncode, 0, got.stderr)
        self.assertEqual(got.stdout.strip(), "5 12")

    def test_install_removes_the_runners_above_count_after_setting_up_the_kept_ones(self):
        text = SCRIPT.read_text(encoding="utf-8")
        body = text.split("cmd_install() {", 1)[1].split("\n}\n", 1)[0]
        token = body.index('rtoken="$(remove_token "${3:-}")"')
        self.assertLess(token, body.index("apt-get update"))
        self.assertLess(body.index('for k in "${extra[@]}"; do remove_runner "$k" "$rtoken"; done'),
                        body.index('printf \'COUNT=%s\\n\' "$n" > "$CONF"'))


if __name__ == "__main__":
    unittest.main()
