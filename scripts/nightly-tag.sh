#!/bin/sh
# The nightly full run, started from Mar's PC (Mar, 2026-12-07: "yes tag the nightly"). GitHub's
# scheduled runs came 8 to 9 hours late or not at all (12-06's 09:17 slot ran at 17:52; 12-07's at
# none), so a tag starts it instead: at 2:17 AM Denver (09:17 UTC) this pushes the next `full-<n>` on
# main's head, and ci.yml runs on it within a minute ([docs/testing.md](../docs/testing.md)).
#
#   sh scripts/nightly-tag.sh [--dry-run]
#
# Run it inside a hold of the PC's test lock (pushes happen only there). No tag when main's head
# already has a full-<n> whose run was all green (or is still running): nothing new to run. It then
# waits up to 15 minutes for the run to start. Exit 0: started (or nothing to run); 3: no run
# started, the caller starts the PC's full suite instead (scripts/pc-full.mjs); others: an error.
cd "$(dirname "$0")/.." || exit 2
REPO=malvira/marcam
api() { curl -fsS "https://api.github.com/repos/$REPO/$1"; }
git fetch -q --tags origin || exit 2
head=$(git rev-parse origin/main) || exit 2
last=$(git tag -l 'full-*' | sed -n 's/^full-\([0-9][0-9]*\)$/\1/p' | sort -n | tail -n 1)
n=$(( ${last:-0} + 1 ))
# (main's head already tagged: its run, the newest one on such a tag)
for t in $(git tag -l 'full-*' --points-at "$head"); do
  r=$(api "actions/workflows/ci.yml/runs?branch=$t&per_page=1" | node -e 'let s="";process.stdin.on("data",(d)=>(s+=d)).on("end",()=>{const r=JSON.parse(s).workflow_runs[0];console.log(r?`${r.status} ${r.conclusion}`:"none")})')
  echo "$t on ${head%"${head#???????}"}: $r"
  case "$r" in "completed success" | in_progress* | queued* | waiting*) echo "main has not changed since $t, its run green or under way: no nightly tonight"; exit 0 ;; esac
done
tag=full-$n
echo "pushing $tag on ${head%"${head#???????}"} ($(git log -1 --format=%s "$head"))"
[ "$1" = --dry-run ] && exit 0
git tag "$tag" "$head" && git push -q origin "refs/tags/$tag" || exit 2
# (the run, within 15 minutes)
i=0
while [ $i -lt 30 ]; do
  r=$(api "actions/workflows/ci.yml/runs?branch=$tag&per_page=1" | node -e 'let s="";process.stdin.on("data",(d)=>(s+=d)).on("end",()=>{const r=JSON.parse(s).workflow_runs[0];console.log(r?`${r.id} ${r.status}`:"")})')
  [ -n "$r" ] && { echo "$tag started: run $r"; exit 0; }
  sleep 30; i=$((i + 1))
done
echo "$tag pushed, no run after 15 minutes: start the PC's full suite"
exit 3
