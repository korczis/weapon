#!/usr/bin/env bash
# Builds every Lean 4 proof, refuses one that is unfinished or rests on an axiom of ours, and puts
# the shared cases to the models.
#
# Build the proofs and judge what they rest on: `just lean` and CI run this one script.
# A warning is an error, so a `sorry` fails. Every file under lean/Weapon is imported, so none is left
# out of the build. lean/Check.lean then looks at the axioms of every theorem, writes down what it states, and puts its questions to
# the models. `--write` renews lean/theorems.txt and tests/proof-cases.json, the models' answers;
# otherwise both must be equal.
set -euo pipefail
cd "$(dirname "$0")/../lean"

for file in $(find Weapon -name '*.lean' | sort); do
    module="${file%.lean}"
    grep -qx "import ${module//\//.}" Weapon.lean \
        || { echo "lean/Weapon.lean does not import $file, so nothing builds it" >&2; exit 1; }
done
lake build --wfail
cases="$(mktemp "${TMPDIR:-/tmp}/weapon-cases.XXXXXX")"
trap 'rm -f "$cases"' EXIT
told="$(WEAPON_CASES="$cases" lake env lean Check.lean)" || { echo "$told" >&2; exit 1; }
if [ "${1:-}" = "--write" ]; then
    echo "$told" > theorems.txt
    cat "$cases" > ../tests/proof-cases.json
fi
diff theorems.txt <(echo "$told") \
    || { echo "lean/theorems.txt is not what the proofs say; run scripts/lean.sh --write" >&2; exit 1; }
diff ../tests/proof-cases.json "$cases" \
    || { echo "tests/proof-cases.json is not what the models answer; run scripts/lean.sh --write" >&2; exit 1; }
echo "$(grep -c '^[^ ]' theorems.txt) theorems, all from Lean's own axioms"
