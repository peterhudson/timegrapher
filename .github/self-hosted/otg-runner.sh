#!/usr/bin/env bash
# The workstation's self-hosted CI runners (agents#48): install, pause,
# resume and status. ci.yml sends its heavy Linux jobs (the Linux test
# halves, quick and the MCP regress check) here only for our own branches
# and main, never a fork's pull request, and only while a runner is online;
# otherwise GitHub's runners take them (.github/ci/linux_runner.sh).
#
#   sudo bash otg-runner.sh install TOKEN [COUNT [REMOVE_TOKEN]]
#       Once. TOKEN is the registration token from GitHub, Settings >
#       Actions > Runners > New self-hosted runner (it lasts an hour and
#       registers any number). COUNT runners (default 4), each its own
#       service under the account `otgrunner`, which has no sudo and cannot
#       see /home/peter. Installs the build packages, and this script as
#       /usr/local/bin/otg-runner.
#       Run it again to update an installed machine's service settings:
#       `otg-runner pause`, then `sudo bash otg-runner.sh install - COUNT`
#       (no token needed once every runner is registered), then
#       `otg-runner resume`.
#       A smaller COUNT than the runners present stops, deregisters and
#       deletes the runners above it, with their build folders and caches
#       (#2601). That needs a removal token: REMOVE_TOKEN, or else it is
#       fetched with your own `gh` login (`gh api -X POST
#       repos/peterhudson/timegrapher/actions/runners/remove-token`).
#   otg-runner pause         Stop now (before recording a take). Jobs on the
#                            runners are cut off and their runs started again
#                            on GitHub's runners. Every runner service on the
#                            machine stops, beyond the saved count too.
#   otg-runner pause --drain Send no more jobs here, let running ones
#                            finish (up to 45 min), then stop.
#   otg-runner resume        Start again.
#   otg-runner status        Services, jobs running, and the switch.
#   sudo otg-runner uninstall TOKEN
#       Remove the runners (TOKEN from the same page, "Remove") and the
#       account.
#
# Names (#2606): a new install uses otg names (account otgrunner, home
# /home/otgrunner, label and runners otg-linux-N, /etc/otg-runner.conf,
# command otg-runner). A machine installed before that keeps its tg names
# (tgrunner, tg-linux-N, /etc/tg-runner.conf, command tg-runner) until its
# runners are moved, and this script still updates, pauses and removes it
# under those names.
#
# If the machine drops off after a run's mode job picked it, that run's
# Linux jobs wait (up to GitHub's 24 h). Fix: "Re-run all jobs" on the
# run's page (not "Re-run failed jobs"), and mode then picks GitHub.
#
# pause and resume run as you, not root: they use sudo for the services and
# your own `gh` login (if any) for the repository switch SELF_HOSTED_LINUX
# and the re-runs. Without gh they still stop and start the runners; ci.yml
# then sees them offline and uses GitHub's runners for new runs.
set -euo pipefail

REPO=peterhudson/timegrapher
# otg, or tg on a machine installed before the move (the comment at the top).
if [ ! -e /etc/otg-runner.conf ] && [ -e /etc/tg-runner.conf ]; then P=tg; else P=otg; fi
CMD=$P-runner
USER_NAME=${P}runner
HOME_DIR=/home/$USER_NAME
CONF=/etc/$CMD.conf
HOOK=/usr/local/lib/$CMD/job-started.sh
LABEL=$P-linux
# Packages the Linux jobs need beyond what a runner brings (ci.yml's apt
# steps skip themselves when these are present).
PACKAGES=(git curl ca-certificates jq python3 build-essential pkg-config
  libasound2-dev pandoc tar unzip xz-utils)

say() { printf '%s\n' "$*"; }
die() { printf '%s: %s\n' "$CMD" "$*" >&2; exit 1; }

count() {
  if [ -r "$CONF" ]; then . "$CONF"; fi
  echo "${COUNT:-4}"
}

# Where the runner services' unit files and drop-ins live.
UNITS=/etc/systemd/system

unit() { echo "actions.runner.${REPO/\//-}.$LABEL-$1.service"; }

units() {
  local n
  for n in $(seq 1 "$(count)"); do unit "$n"; done
}

# Numbers of the runner services systemd knows, whatever the saved count
# (#2601: an install with a smaller COUNT once left runners above it).
present() {
  systemctl list-unit-files --no-legend "$(unit '*')" 2>/dev/null | awk '{print $1}' \
    | sed -n "s/^actions\.runner\.${REPO/\//-}\.$LABEL-\([0-9][0-9]*\)\.service$/\1/p"
}

# Numbers of every runner on the machine: services and runner folders
# (the folders only for root, the runner home is closed to others).
known() {
  local d
  present
  for d in "$HOME_DIR"/runner-*; do
    [ -d "$d" ] || continue
    case "${d##*/runner-}" in ''|*[!0-9]*) ;; *) echo "${d##*/runner-}" ;; esac
  done
}

# 1 to the saved count, and any runner service present above it.
all_units() {
  local n
  for n in $( { seq 1 "$(count)"; present; } | sort -nu); do unit "$n"; done
}

have_gh() { command -v gh >/dev/null && gh auth status >/dev/null 2>&1; }

switch() {
  if have_gh; then
    if gh variable set SELF_HOSTED_LINUX --body "$1" -R "$REPO" >/dev/null; then
      say "switch SELF_HOSTED_LINUX: $1"
    else
      say "could not set SELF_HOSTED_LINUX (your gh login needs admin on $REPO); carrying on"
    fi
  else
    say "no gh login: the switch is left as it is (stopped runners read as offline anyway)"
  fi
}

busy() { pgrep -u "$USER_NAME" -f Runner.Worker >/dev/null 2>&1; }

# Runs with a job that was on, or waiting for, these runners: cancel them
# and run them again from the start, so the mode job picks GitHub's runners.
rerun_cut_off() {
  have_gh || { say "no gh login: re-run any cut-off CI run by hand (Re-run all jobs)"; return 0; }
  local id st left
  for st in in_progress queued; do
    for id in $(gh run list -R "$REPO" --workflow ci.yml --status "$st" --limit 30 --json databaseId --jq '.[].databaseId'); do
      left="$(gh api "repos/$REPO/actions/runs/$id/jobs?per_page=100" \
        --jq "[.jobs[] | select(.labels | index(\"$LABEL\")) | select(.status != \"completed\" or (.conclusion != \"success\" and .conclusion != \"skipped\"))] | length")"
      [ "${left:-0}" -gt 0 ] || continue
      say "run $id had jobs here: cancelling and starting it again"
      gh run cancel "$id" -R "$REPO" >/dev/null || true
      for _ in $(seq 1 30); do
        [ "$(gh api "repos/$REPO/actions/runs/$id" --jq .status)" = completed ] && break
        sleep 10
      done
      if [ "$(gh api "repos/$REPO/actions/runs/$id" --jq .status)" != completed ]; then
        gh api -X POST "repos/$REPO/actions/runs/$id/force-cancel" >/dev/null || true
        sleep 15
      fi
      gh run rerun "$id" -R "$REPO" >/dev/null || say "could not re-run $id: Re-run all jobs on its page"
    done
  done
}

cmd_pause() {
  switch off
  if [ "${1:-}" = --drain ]; then
    say "waiting for running jobs to finish (up to 45 min)"
    local quiet=0 waited=0
    while [ "$waited" -lt 2700 ] && [ "$quiet" -lt 60 ]; do
      if busy; then quiet=0; else quiet=$((quiet + 10)); fi
      sleep 10; waited=$((waited + 10))
    done
  fi
  # Disabled as well as stopped, so a reboot keeps them paused. Every
  # runner service present, not only 1 to the saved count.
  # shellcheck disable=SC2046
  sudo systemctl disable --now $(all_units)
  say "runners stopped"
  rerun_cut_off
  say "paused. Resume with: $CMD resume"
}

cmd_resume() {
  # shellcheck disable=SC2046
  sudo systemctl enable --now $(units)
  switch on
  say "runners started"
}

cmd_status() {
  local u
  for u in $(all_units); do printf '%-60s %s\n' "$u" "$(systemctl is-active "$u" || true)"; done
  if busy; then say "jobs running: $(pgrep -u "$USER_NAME" -fc Runner.Worker)"; else say "jobs running: 0"; fi
  if have_gh; then say "switch SELF_HOSTED_LINUX: $(gh variable get SELF_HOSTED_LINUX -R "$REPO" 2>/dev/null || echo 'not set (on)')"; fi
}

# A removal token for deregistering runners: the one given, else one from
# the gh login of the account that ran sudo (root's own login otherwise).
remove_token() {
  local t="${1:-}"
  if [ -z "$t" ] && [ -n "${SUDO_USER:-}" ] && [ "$SUDO_USER" != root ]; then
    t="$(sudo -u "$SUDO_USER" -H gh api -X POST "repos/$REPO/actions/runners/remove-token" --jq .token 2>/dev/null)" || t=""
  fi
  if [ -z "$t" ] && command -v gh >/dev/null; then
    t="$(gh api -X POST "repos/$REPO/actions/runners/remove-token" --jq .token 2>/dev/null)" || t=""
  fi
  echo "$t"
}

# Stop, deregister and delete runner K: its service, settings, runner folder
# and build cache (the disk floor counts only the runners kept).
remove_runner() {
  local k="$1" token="$2" u dir="$HOME_DIR/runner-$1"
  u="$(unit "$k")"
  systemctl disable --now "$u" 2>/dev/null || true
  rm -f "$UNITS/$u"
  rm -rf "$UNITS/$u.d"
  if [ -f "$dir/.runner" ]; then
    (cd "$dir" && sudo -u "$USER_NAME" ./config.sh remove --token "$token") \
      || say "warning: GitHub still lists $LABEL-$k; remove it at https://github.com/$REPO/settings/actions/runners"
  fi
  rm -rf "$dir" "$HOME_DIR/cache/$k"
  say "removed runner $k"
}

runner_tarball() {
  local release version sha file
  release="$(curl -fsSL https://api.github.com/repos/actions/runner/releases/latest)"
  version="$(jq -r .tag_name <<< "$release")"; version="${version#v}"
  sha="$(jq -r .body <<< "$release" | sed -n 's/.*<!-- BEGIN SHA linux-x64 -->\([0-9a-f]\{64\}\)<!-- END SHA linux-x64 -->.*/\1/p' | head -1)"
  [ -n "$sha" ] || die "no SHA-256 for linux-x64 in the runner release notes"
  file="$HOME_DIR/actions-runner-linux-x64-$version.tar.gz"
  curl -fsSL -o "$file" "https://github.com/actions/runner/releases/download/v$version/actions-runner-linux-x64-$version.tar.gz"
  echo "$sha  $file" | sha256sum -c - >&2 || die "runner download does not match its SHA-256"
  echo "$file"
}

cmd_install() {
  [ "$(id -u)" = 0 ] || die "install runs as root: sudo bash $0 install TOKEN [COUNT]"
  # COUNT defaults to the count saved at the last install (4 on a first).
  local token="${1:-}" n="${2:-$(count)}" tarball dir k rtoken="" extra=()
  case "$n" in ''|*[!0-9]*) die "COUNT must be a number";; esac
  [ "$n" -ge 1 ] || die "COUNT must be 1 or more (uninstall removes them all)"
  # Runners above COUNT go (#2601). Their removal token is found before any
  # change, so a missing one changes nothing.
  for k in $(known | sort -nu); do [ "$k" -le "$n" ] || extra+=("$k"); done
  if [ "${#extra[@]}" -gt 0 ]; then
    rtoken="$(remove_token "${3:-}")"
    [ -n "$rtoken" ] || die "runners ${extra[*]} are above COUNT $n and need a removal token: give it as the third argument, from: gh api -X POST repos/$REPO/actions/runners/remove-token --jq .token"
  fi
  if [ -z "$token" ] || [ "$token" = - ]; then
    for i in $(seq 1 "$n"); do
      [ -f "$HOME_DIR/runner-$i/.runner" ] || die "give the registration token from Settings > Actions > Runners > New self-hosted runner"
    done
    token=""
  fi
  local threads=$(( $(nproc) / n )); [ "$threads" -ge 1 ] || threads=1
  # Each runner's memory cap: the runners together get at most three
  # quarters of the RAM, and one never more than 24 GB (3 on 125 GB: 24 GB
  # each; 5: 18 GB each, near a hosted runner's 16 GB).
  local mem=$(( $(awk '/^MemTotal:/ {print $2}' /proc/meminfo) * 3 / 4 / n / 1048576 ))
  [ "$mem" -le 24 ] || mem=24; [ "$mem" -ge 4 ] || mem=4

  say "== packages"
  apt-get update
  apt-get install -y "${PACKAGES[@]}"

  say "== account $USER_NAME (no sudo, home only its own)"
  id "$USER_NAME" >/dev/null 2>&1 || useradd --create-home --home-dir "$HOME_DIR" --shell /bin/bash "$USER_NAME"
  # The home may be a drive of its own mounted there first, owned by root.
  mkdir -p "$HOME_DIR"
  chown "$USER_NAME:" "$HOME_DIR"
  chmod 700 "$HOME_DIR"
  if [ -d /home/peter ] && [ $(( 8#$(stat -c %a /home/peter) & 8#007 )) -ne 0 ]; then
    say "note: /home/peter is readable by other accounts; the runner services are kept out of it anyway (InaccessiblePaths)"
  fi

  say "== job-started hook (refuses forks' and other repositories' jobs)"
  install -d -o root -g root -m 755 "$(dirname "$HOOK")"
  install -o root -g root -m 755 "$(dirname "$0")/job-started.sh" "$HOOK"

  # A job checks free disk only when it starts, so the floor leaves room
  # for every runner to build from cold at once (about 40 GB each).
  # The 100 GB keeps room for Peter's takes, needed only when the runners
  # share a disk with his files; on a disk of their own, 20 GB is slack.
  # Decided once the home exists (above), and fails closed: if df cannot
  # name both disks, it keeps 100.
  local base=100 own home
  own="$(df --output=source "$HOME_DIR" 2>/dev/null | tail -n +2)" || own=""
  home="$(df --output=source /home 2>/dev/null | tail -n +2)" || home=""
  if [ -n "$own" ] && [ -n "$home" ] && [ "$own" != "$home" ]; then base=20; fi
  local floor=$(( base + 40 * n ))
  local free; free="$(df --output=avail -BG "$HOME_DIR" | tail -1 | tr -dc '0-9')"
  say "== disk: ${free} GB free on the disk that holds $HOME_DIR"
  say "   up to about 70 GB per runner (60 GB build folder, 7 GB audio); a job starts only with ${floor} GB free (${base} GB plus 40 GB per runner)"
  if [ "$free" -lt "$floor" ]; then
    say "   warning: under ${floor} GB free now, so jobs here would refuse to start; use fewer runners or free some space"
  fi

  say "== runner"
  tarball=""
  for i in $(seq 1 "$n"); do
    [ -f "$HOME_DIR/runner-$i/.runner" ] || { tarball="$(runner_tarball)"; break; }
  done
  for i in $(seq 1 "$n"); do
    dir="$HOME_DIR/runner-$i"
    # A runner already registered keeps its registration; its service
    # settings below are written again, so re-running install updates them.
    if [ -f "$dir/.runner" ]; then
      say "runner $i is already registered; updating its service settings"
    else
      install -d -o "$USER_NAME" -g "$USER_NAME" "$dir" "$HOME_DIR/cache/$i"
      sudo -u "$USER_NAME" tar -xzf "$tarball" -C "$dir"
      if [ "$i" = 1 ]; then "$dir/bin/installdependencies.sh"; fi
      (cd "$dir" && sudo -u "$USER_NAME" ./config.sh --unattended --replace \
        --url "https://github.com/$REPO" --token "$token" \
        --name "$LABEL-$i" --labels "$LABEL" --work _work)
      (cd "$dir" && ./svc.sh install "$USER_NAME")
    fi
    # CPUQuota is the runner's share of the cores, and Rust's
    # available_parallelism reads it, so cargo test and the code's own
    # thread pools (cores::on_every_core) start that many threads, not 20.
    # A test past MemoryMax then fails alone (OOMPolicy=continue) instead
    # of stopping the runner, and a stopped runner starts again (28 Nov,
    # job 141119174809: 20 corpus readers in 16 GB stopped tg-linux-3).
    # Each setting goes under its OTG_ name and also its TG_ name, which
    # copies of .github/ci from before #2606 still read, until no branch
    # needs them (#2606 step 4).
    # Each runner has its own Rust toolchains (RUSTUP_HOME, CARGO_HOME): one
    # shared ~/.rustup was updated by three jobs at once when Rust 1.100.1
    # came out and broke for all of them (28 Nov).
    # Root-owned, so the runner account cannot change it: the job-started
    # hook that refuses anything but our own code (job-started.sh), each
    # job's build folder and corpus audio (.github/ci/self_hosted_prep.sh)
    # and share of the cores; Peter's work first, and none of his files,
    # media or temporary files in reach.
    mkdir -p "/etc/systemd/system/$(unit "$i").d"
    cat > "/etc/systemd/system/$(unit "$i").d/$CMD.conf" <<EOF
[Service]
Environment=ACTIONS_RUNNER_HOOK_JOB_STARTED=$HOOK
Environment=OTG_RUNNER_REPO=$REPO
Environment=TG_RUNNER_REPO=$REPO
Environment=OTG_CACHE=$HOME_DIR/cache/$i
Environment=TG_CACHE=$HOME_DIR/cache/$i
Environment=RUSTUP_HOME=$HOME_DIR/cache/$i/rustup
Environment=CARGO_HOME=$HOME_DIR/cache/$i/cargo
Environment=CARGO_BUILD_JOBS=$threads
Environment=NEXTEST_TEST_THREADS=$threads
Environment=OTG_MIN_FREE_GB=$floor
Environment=TG_MIN_FREE_GB=$floor
Nice=10
CPUWeight=20
IOWeight=20
MemoryMax=${mem}G
CPUQuota=${threads}00%
OOMPolicy=continue
Restart=on-failure
RestartSec=10
InaccessiblePaths=-/home/peter -/media -/mnt -/run/media
PrivateTmp=yes
NoNewPrivileges=yes
EOF
  done
  [ -z "$tarball" ] || rm -f "$tarball"
  if [ "${#extra[@]}" -gt 0 ]; then
    say "== runners above $n: stopping, deregistering and deleting ${extra[*]}"
    for k in "${extra[@]}"; do remove_runner "$k" "$rtoken"; done
  fi
  printf 'COUNT=%s\n' "$n" > "$CONF"
  install -m 755 "$0" "/usr/local/bin/$CMD"
  systemctl daemon-reload
  # shellcheck disable=SC2046
  systemctl enable $(units)
  # shellcheck disable=SC2046
  systemctl restart $(units)
  say "== done: $n runners, $threads threads each. Check: $CMD status"
}

cmd_uninstall() {
  [ "$(id -u)" = 0 ] || die "uninstall runs as root"
  local token="${1:-}" i dir
  [ -n "$token" ] || die "give the removal token from Settings > Actions > Runners"
  for i in $( { seq 1 "$(count)"; known; } | sort -nu); do
    dir="$HOME_DIR/runner-$i"
    [ -d "$dir" ] || continue
    (cd "$dir" && ./svc.sh stop || true; ./svc.sh uninstall || true)
    rm -rf "$UNITS/$(unit "$i").d"
    (cd "$dir" && sudo -u "$USER_NAME" ./config.sh remove --token "$token" || true)
  done
  systemctl daemon-reload
  # A home that is a disk of its own (the workstation's SSD, filesystem
  # label otg-ci, or tg-ci before the move) stays:
  # deleting the home with the account would empty the whole disk.
  if mountpoint -q "$HOME_DIR"; then
    userdel "$USER_NAME" 2>/dev/null || true
    # No runner credentials left behind under a deleted account's UID.
    rm -f "$HOME_DIR"/runner-*/.credentials* "$HOME_DIR"/runner-*/.runner
    say "kept $HOME_DIR: it is a mounted disk, not removed"
  else
    userdel -r "$USER_NAME" 2>/dev/null || true
  fi
  rm -f "$CONF" "/usr/local/bin/$CMD"
  rm -rf "$(dirname "$HOOK")"
  say "removed"
}

main() {
  case "${1:-}" in
    install) shift; cmd_install "$@" ;;
    pause) shift; cmd_pause "$@" ;;
    resume) cmd_resume ;;
    status) cmd_status ;;
    uninstall) shift; cmd_uninstall "$@" ;;
    *) sed -n '2,/^set -euo/p' "$0" | sed '$d'; exit 2 ;;
  esac
}

# Run, unless sourced by the offline tests (.github/ci/test_otg_runner.py).
if [ "${BASH_SOURCE[0]}" = "$0" ]; then main "$@"; fi
