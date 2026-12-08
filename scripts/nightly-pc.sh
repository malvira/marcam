#!/bin/sh
# The nightly, started by Mar's PC itself: Windows' Task Scheduler task "marcam nightly tag" runs this at
# 2:17 AM local time every day, whether or not a Claude session is up (scheduled tasks in the cloud and
# GitHub's crons fire hours late). See docs/release.md, "The nightly".
#
#   sh scripts/nightly-pc.sh [--dry-run]
#
# Run from a checkout of its own, detached at main's head (the task's wrapper brings it there first, so
# that the scripts run are main's own). Inside a hold of the PC's test lock it runs scripts/nightly-tag.sh
# (the next full-<n> tag, GitHub's full run on it). When that says no run started (exit 3), it starts
# the PC's own full run on that commit (scripts/pc-full.mjs, which takes its own hold). Everything goes
# to <logs>/<date>.log (MARCAM_NIGHTLY_LOGS, or marcam-nightly-logs beside the clone), and the last line
# of <logs>/last says how it ended, for the session that checks it.
# --dry-run: everything but the tag's push and the full run (said instead).
cd "$(dirname "$0")/.." || exit 2
here=$(pwd)
logs=${MARCAM_NIGHTLY_LOGS:-$here/../marcam-nightly-logs}
lock=${PC_TEST_LOCK:-$here/../pc-test-lock/pc-test-lock.sh}
dry=""
[ "$1" = --dry-run ] && dry=--dry-run
mkdir -p "$logs" || exit 2
log="$logs/$(date -u +%Y-%m-%d)${dry:+-dry}.log"
say() { echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) $*"; }
{
  say "the nightly from the PC $dry"
  git fetch -q --tags origin || { say "fetch failed"; echo "$(date -u +%FT%TZ) failed: fetch" >> "$logs/last"; exit 2; }
  head=$(git rev-parse --short origin/main)
  say "main at $head: $(git log -1 --format=%s origin/main)"
  PC_TEST_LOCK_STALE=86400 bash "$lock" nightly -- sh scripts/nightly-tag.sh $dry
  r=$?
  say "nightly-tag exit $r"
  case $r in
  0) echo "$(date -u +%FT%TZ) $head: tagged (or nothing new to run): GitHub's full run" >> "$logs/last" ;;
  3)
    if [ -n "$dry" ]; then
      say "(dry run) would start: node scripts/pc-full.mjs $head"
    else
      say "no GitHub run started: the PC's full run on $head"
      node scripts/pc-full.mjs "$head"
      r=$?
      say "pc-full exit $r"
    fi
    echo "$(date -u +%FT%TZ) $head: the PC's full run, exit $r" >> "$logs/last"
    ;;
  *) echo "$(date -u +%FT%TZ) $head: nightly-tag failed, exit $r" >> "$logs/last" ;;
  esac
  say "done"
} >> "$log" 2>&1
