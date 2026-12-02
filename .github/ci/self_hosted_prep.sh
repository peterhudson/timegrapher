#!/usr/bin/env bash
# First step after the checkout on a self-hosted runner (agents#48). The
# checkout has just cleaned the workspace, as on GitHub's runners. The build
# folder and the corpus audio live outside it, one set per runner, so builds
# stay warm without the Actions cache: `target` is a link to this runner's
# build folder. OTG_CACHE comes from the runner's service (otg-runner.sh
# install). A build folder past OTG_TARGET_MAX_GB (default 60) starts again
# empty, and the job stops if free disk stays under OTG_MIN_FREE_GB (default
# 100). Each OTG_ setting falls back to its TG_ name, which runners
# installed before #2606 set. It also gives the rest of the job a home
# folder of this runner's own (the end of this file).
set -eu
cache="${OTG_CACHE:-${TG_CACHE:-$HOME/otg-cache/${RUNNER_NAME:-runner}}}"
max="${OTG_TARGET_MAX_GB:-${TG_TARGET_MAX_GB:-60}}"
mkdir -p "$cache/target"
used="$(du -s --block-size=1G "$cache/target" | cut -f1)"
echo "build folder $cache/target: ${used} GB (limit ${max})"
if [ "$used" -gt "$max" ]; then
  echo "over the limit: starting it again empty"
  rm -rf "$cache/target"
  mkdir -p "$cache/target"
fi
# A floor of free disk (OTG_MIN_FREE_GB: 100 here, and otg-runner.sh install
# sets 100 GB plus 40 per runner, as this is checked only at the start):
# the workstation's disk also holds Peter's takes. Below it, this runner's build folder goes
# first; if that is not enough, the job fails rather than fill the disk.
floor="${OTG_MIN_FREE_GB:-${TG_MIN_FREE_GB:-100}}"
free_gb() { df --output=avail -BG "$cache" | tail -1 | tr -dc '0-9'; }
if [ "$(free_gb)" -lt "$floor" ]; then
  echo "under ${floor} GB free: emptying this runner's build folder"
  rm -rf "$cache/target"
  mkdir -p "$cache/target"
fi
if [ "$(free_gb)" -lt "$floor" ]; then
  echo "only $(free_gb) GB free, under the ${floor} GB floor: not running here" >&2
  exit 1
fi
rm -rf target
ln -s "$cache/target" target
echo "OTG_CACHE=$cache" >> "$GITHUB_ENV"
# The runners share one account, so one home folder. Tools that keep
# scratch files under ~ then race each other: taiki-e/install-action
# downloads into ~/.install-action/tmp and deletes that folder when it is
# done, so one runner's finished install deleted another's download before
# its checksum ran (#2730, 30 Nov: "sha256sum: tmp: No such file or
# directory"). RUSTUP_HOME and CARGO_HOME are already per runner
# (otg-runner.sh), so this changes no toolchain or installed tool.
mkdir -p "$cache/home"
echo "HOME=$cache/home" >> "$GITHUB_ENV"
# Temp files go in the runner's own temp folder, which the runner empties
# for every job, on the runner disk. The services run with a private /tmp
# on the workstation's RAM-backed /tmp, which nothing empties until the
# service restarts: test scratch folders piled up there for four days and
# filled it (2 Dec, "No space left on device" in quick).
if [ -n "${RUNNER_TEMP:-}" ]; then
  mkdir -p "$RUNNER_TEMP"
  echo "TMPDIR=$RUNNER_TEMP" >> "$GITHUB_ENV"
fi
# What older jobs left in /tmp (before TMPDIR moved, or from tools that ignore
# TMPDIR) goes now, but only when this runner's /tmp is the service's own
# private one (PrivateTmp=yes: its mount's root is a systemd-private
# folder). Runners run one job at a time, so nothing in a private /tmp is
# in use by another job; the five-minute margin spares anything this job
# has just made. A shared /tmp is never swept.
tmp_root="${OTG_TMP_ROOT:-/tmp}"
mountinfo="${OTG_MOUNTINFO:-/proc/self/mountinfo}"
# The last /tmp mount is the one in force (systemd stacks the private one
# on the shared one).
if awk -v t=/tmp '$5 == t { root = $4 } END { exit root !~ /^\/systemd-private-/ }' "$mountinfo" 2>/dev/null; then
  before="$(du -s --block-size=1M "$tmp_root" 2>/dev/null | cut -f1)"
  find "$tmp_root" -mindepth 1 -maxdepth 1 -user "$(id -u)" -mmin +5 -exec rm -rf {} + 2>/dev/null || true
  after="$(du -s --block-size=1M "$tmp_root" 2>/dev/null | cut -f1)"
  echo "private /tmp swept: ${before:-?} MB before, ${after:-?} MB after"
else
  echo "/tmp is not this runner's private one: not swept"
fi
