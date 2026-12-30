#!/usr/bin/env bash
# What scripts/lean.sh must refuse, planted one at a time in a copy: `just lean` and CI run it after the
# build. Each fault has to be refused for its own reason.
set -euo pipefail
cd "$(dirname "$0")/.."
copy="$(mktemp -d "${TMPDIR:-/tmp}/weapon-lean.XXXXXX")"
trap 'rm -rf "$copy"' EXIT
mkdir -p "$copy/scripts" "$copy/tests"
cp scripts/lean.sh "$copy/scripts/"
refused() { # <what> <what the refusal says>
    local said
    if said="$(bash "$copy/scripts/lean.sh" 2>&1)"; then
        echo "NOT REFUSED: $1: $said" >&2
        exit 1
    fi
    grep -q "$2" <<< "$said" || { echo "refused $1 for another reason: $said" >&2; exit 1; }
    echo "refused: $1"
}
fresh() {
    rm -rf "$copy/lean"
    cp -R lean "$copy/lean"
    cp tests/proof-cases.json "$copy/tests/"
}
fresh
bash "$copy/scripts/lean.sh" > /dev/null
echo 'theorem planted : False := by sorry' >> "$copy/lean/Weapon/Basic.lean"
refused "a sorry" "declaration uses"
fresh
echo 'axiom planted : False' >> "$copy/lean/Weapon/Basic.lean"
refused "an axiom of our own" "not proven from Lean's own axioms: \[planted\]"
fresh
echo 'theorem planted : 2 + 2 = 4 := by native_decide' >> "$copy/lean/Weapon/Basic.lean"
refused "native_decide" "not proven from Lean's own axioms: .*native_decide"
fresh
echo 'theorem planted : False := by sorry' > "$copy/lean/Weapon/Alone.lean"
refused "a file that nothing imports" "does not import Weapon/Alone.lean"
fresh
echo 'theorem planted : 1 = 1 := rfl' >> "$copy/lean/Weapon/Basic.lean"
refused "a theorem that the list lacks" "theorems.txt is not what"
fresh
sed 's/def cap : Nat := 25/def cap : Nat := 60/' lean/Weapon/Correlation.lean > "$copy/lean/Weapon/Correlation.lean"
refused "a cap changed in the model alone" "proof-cases.json is not what the models answer"
fresh
echo 'def Weapon.planted : Nat := 1' >> "$copy/lean/Weapon/Basic.lean"
refused "a model that no question reaches" "proof-cases.json is not what the models answer"
fresh
sed 's/\[true, false\].flatMap fun on/[false].flatMap fun on/' lean/Check.lean > "$copy/lean/Check.lean"
refused "a question that every case answers alike" "exec: every case has the same answer"
