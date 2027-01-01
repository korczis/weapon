#!/usr/bin/env bash
# Runs one script of CI and keeps what it said, with the commit, so that the site can show how each
# test ended.
#
# The shell of a CI step whose output is evidence: it runs the script, shows what it says and keeps it
# in evidence/<job>.log, which the site is built from (crates/weapon-site/src/results.rs). One pipe
# keeps the order of what cargo and the tests write. The first line names the commit. The last line, with
# the date, is written only when the script passed, so a log cut short is never taken for a whole one.
# Usage: bash scripts/evidence.sh <job> [options of bash] <script>     it stops at an error in any case
set -euo pipefail
job="$1"
shift
commit="${GITHUB_SHA:-$(git rev-parse HEAD)}"
mkdir -p evidence
{
    echo "evidence: $job of $commit"
    "$BASH" --noprofile --norc -eo pipefail "$@" 2>&1
    echo "evidence: $job is whole on $(date -u +%F)"
} | tee "evidence/$job.log"
