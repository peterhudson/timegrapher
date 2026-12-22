#!/usr/bin/env bash
# Which runner the heavy Linux jobs of ci.yml use (agents#48): the
# self-hosted runners labelled otg-linux on Peter's workstation, or GitHub's
# ubuntu-24.04. Writes test=, regress=, heavy= and summary= to $GITHUB_OUTPUT,
# each JSON for runs-on: test for the two Linux test halves, regress for the
# MCP regress check, heavy for the engine and app regress checks, summary for
# the halves' summary checks, which take seconds.
#
# Repository variable SELF_HOSTED_REGRESS picks one of two arms (agents#47,
# Otto 10's trial, 29 Nov):
#   unset or anything but "all" (arm B): engine and app always on GitHub's
#     runners. The workstation is CPU-bound with 5 jobs at once (user CPU
#     92% at p90, run queue 19 on 20 threads), and there those two, a run's
#     longest jobs, took 1.5 to 2.6 times as long and set the run's end.
#   "all" (arm A, as before #2612): all three regress checks together.
#
# The workstation is used only when all of these hold:
#   - the code is ours: a push to main, a run started by hand, or a pull
#     request from a branch of this repository (never a fork's, never
#     Dependabot's). TRUSTED is worked out in ci.yml from the event.
#   - the switch is not off: repository variable SELF_HOSTED_LINUX
#     ("off" sends every run to GitHub; `otg-runner pause` sets it).
#   - enough otg-linux runners are online and idle, read live from the
#     runners API with RUNNER_STATUS_TOKEN (a read-only token; GitHub's own
#     token cannot list runners). No token or an API error means GitHub's
#     runners, so nothing waits on a sleeping machine.
# Idle, not just online (agents#47): a few runners would otherwise queue
# every run's Linux jobs behind each other while GitHub's sat free. So each
# group goes to the workstation only if it fits there now:
#   arm B: idle >= 3: the MCP check and the test halves; 2: the test
#   halves (two jobs off GitHub's cap, not one); 1: the MCP check (its
#   corpus audio is kept on the machine; on GitHub it restores 7 GB).
#   arm A: idle >= 5: the three regress checks and the test halves; 3 or 4:
#   the regress checks; 2: the test halves.
#   Either arm: a summary check needs 1.
# Two runs deciding at once can both count the same idle runners; one then
# waits a job's length, as it would for a busy hosted runner.
# Runners installed before #2606 carry the label tg-linux instead. A job
# can name only one of the two labels, so the label with more idle runners
# is used (otg-linux on a tie), and only its runners count.
# Inputs: TRUSTED, SWITCH, REGRESS, REPO, GH_TOKEN. Offline tests: test_linux_runner.py.
set -u
# "<idle otg-linux> <idle tg-linux>". With gh where it is installed (GitHub's
# runners); else curl and jq, which the workstation has (otg-runner.sh's
# PACKAGES) and gh is not among, for ci.yml's Summary runner step run in a
# test half there. The token goes to curl on stdin, not its command line.
filter='[.runners[] | select(.status == "online" and .busy == false) | [.labels[].name]] as $idle
  | ([$idle[] | select(index("otg-linux"))] | length | tostring) + " "
  + ([$idle[] | select(index("tg-linux"))] | length | tostring)'
idle_counts() {
  local url="repos/$REPO/actions/runners?per_page=100"
  if command -v gh >/dev/null 2>&1; then
    gh api "$url" --jq "$filter"
  else
    set -o pipefail
    printf 'header = "Authorization: Bearer %s"\n' "$GH_TOKEN" \
      | curl -fsS -K - -H "Accept: application/vnd.github+json" "${GITHUB_API_URL:-https://api.github.com}/$url" \
      | jq -r "$filter"
  fi
}
hosted='"ubuntu-24.04"'
label=otg-linux
idle=0
if [ "${TRUSTED:-}" != true ]; then
  echo "Not our own branch: GitHub's runners."
elif [ "${SWITCH:-}" = off ]; then
  echo "SELF_HOSTED_LINUX is off: GitHub's runners."
elif [ -z "${GH_TOKEN:-}" ]; then
  echo "No RUNNER_STATUS_TOKEN: GitHub's runners."
elif ! counts="$(idle_counts)"; then
  echo "Could not read the runners: GitHub's runners."
else
  read -r otg tg rest <<< "$counts"
  if [ -n "${rest:-}" ] || ! [[ "${otg:-x}${tg:-x}" =~ ^[0-9]+$ ]]; then
    echo "Unreadable runner count: GitHub's runners."
  elif [ "$tg" -gt "$otg" ]; then
    label=tg-linux idle=$tg
  else
    idle=$otg
  fi
fi
echo "idle $label runners: $idle"
self="[\"self-hosted\",\"$label\"]"
regress="$hosted" heavy="$hosted" test="$hosted" summary="$hosted"
if [ "${REGRESS:-}" = all ]; then
  echo "SELF_HOSTED_REGRESS is all: the three regress checks together (arm A)."
  if [ "$idle" -ge 5 ]; then
    regress="$self" heavy="$self" test="$self"
  elif [ "$idle" -ge 3 ]; then
    regress="$self" heavy="$self"
  elif [ "$idle" -ge 2 ]; then
    test="$self"
  fi
elif [ "$idle" -ge 3 ]; then
  regress="$self" test="$self"
elif [ "$idle" -ge 2 ]; then
  test="$self"
elif [ "$idle" -ge 1 ]; then
  regress="$self"
fi
if [ "$idle" -ge 1 ]; then summary="$self"; fi
for pair in "test=$test" "regress=$regress" "heavy=$heavy" "summary=$summary"; do
  echo "$pair"
  echo "$pair" >> "$GITHUB_OUTPUT"
done
