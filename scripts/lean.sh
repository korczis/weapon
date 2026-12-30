#!/usr/bin/env bash
# Build the proofs and judge what they rest on: `just lean` and CI run this one script.
# A warning is an error, so a `sorry` fails. Every file under lean/Weapon is imported, so none is left
# out of the build. lean/Check.lean then looks at the axioms of every theorem and puts the cases of
# tests/proof-cases.json to the models. `--write` renews lean/theorems.txt; otherwise it must be equal.
set -euo pipefail
cd "$(dirname "$0")/../lean"

for file in $(find Weapon -name '*.lean' | sort); do
    module="${file%.lean}"
    grep -qx "import ${module//\//.}" Weapon.lean \
        || { echo "lean/Weapon.lean does not import $file, so nothing builds it" >&2; exit 1; }
done
lake build --wfail
told="$(lake env lean Check.lean)" || { echo "$told" >&2; exit 1; }
if [ "${1:-}" = "--write" ]; then
    echo "$told" > theorems.txt
fi
diff theorems.txt <(echo "$told") \
    || { echo "lean/theorems.txt is not what the proofs say; run scripts/lean.sh --write" >&2; exit 1; }
echo "$(wc -l < theorems.txt | tr -d ' ') theorems, all from Lean's own axioms"
