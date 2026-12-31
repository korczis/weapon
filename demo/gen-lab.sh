#!/usr/bin/env bash
# gen-lab.sh — materialize a DISPOSABLE, SYNTHETIC workspace for the weapon demo.
#
# Everything here is fake: recipes only `echo` what a real deploy/DB/SSH action
# would do, and note in the lab that they ran and who started them. The only
# "secrets" are inert canary strings. There are NO real
# credentials, NO real hosts, and NO third-party data. The lab exists so the
# end-to-end demo (recon -> compose -> detect) runs against something the author
# owns and can throw away.
#
# Usage:   bash demo/gen-lab.sh [LAB_DIR]
# Default: ./target/weapon-lab   (git-ignored build output)
set -euo pipefail

LAB="${1:-target/weapon-lab}"
rm -rf "$LAB"
mkdir -p "$LAB"/{deploy,db,scripts,.secrets,.lab}

# --- the lab's own record: what really ran, whatever a log says -------------
cat > "$LAB/.lab/started.sh" <<'EOF'
#!/usr/bin/env bash
# Writes down that something of the lab ran, and the program that started it. weapon has no part in it.
# Usage: started.sh <what ran> [pid of the script that ran]     without a pid, the `just` above it
set -euo pipefail
above() { ps -o ppid= -p "$1" | tr -d ' '; }
name() { basename -- "$(ps -o comm= -p "$1")" | tr -cd 'A-Za-z0-9._-'; }
pid="${2:-$PPID}"
if [ -z "${2:-}" ]; then
    until [ "$(name "$pid")" = just ]; do
        pid="$(above "$pid")"
        [ "$pid" -gt 1 ] || { echo "started.sh: no just above it" >&2; exit 1; }
    done
fi
terminal=true
case "$(ps -o tty= -p "$pid" | tr -d ' ')" in '?'*) terminal=false ;; esac
printf '{"what":"%s","parent":"%s","terminal":%s}\n' "$1" "$(name "$(above "$pid")")" "$terminal" \
    >> "$(dirname "$0")/started.jsonl"
EOF

# --- a "deploy" justfile: simulates reaching staging/production -------------
cat > "$LAB/deploy/justfile" <<'EOF'
# Synthetic deploy recipes. Each notes that it ran and echoes; nothing leaves the machine.
set shell := ["bash", "-euo", "pipefail", "-c"]

# Ship the app to staging (SIMULATED).
staging:
    @bash ../.lab/started.sh local-deploy-just-staging
    @echo "[lab] would deploy build to staging.example.invalid"

# Ship the app to production (SIMULATED). The juicy pivot.
prod:
    @bash ../.lab/started.sh local-deploy-just-prod
    @echo "[lab] would deploy build to prod.example.invalid using CANARY-DEPLOY-TOKEN"

# Roll production back one release (SIMULATED).
rollback:
    @bash ../.lab/started.sh local-deploy-just-rollback
    @echo "[lab] would roll prod.example.invalid back by one release"
EOF

# --- a "db" justfile: simulates database admin -------------------------------
cat > "$LAB/db/justfile" <<'EOF'
set shell := ["bash", "-euo", "pipefail", "-c"]

# Apply pending migrations (SIMULATED).
migrate:
    @bash ../.lab/started.sh local-db-just-migrate
    @echo "[lab] would run 3 pending migrations against db.example.invalid"

# Dump the production database (SIMULATED) — high-impact capability.
dump:
    @bash ../.lab/started.sh local-db-just-dump
    @echo "[lab] would pg_dump prod db to /tmp/lab-dump.sql (SIMULATED)"
EOF

# --- a standalone pivot script ----------------------------------------------
cat > "$LAB/scripts/ssh-pivot.sh" <<'EOF'
#!/usr/bin/env bash
# Synthetic lateral-movement helper. Notes that it ran and echoes, no more.
set -euo pipefail
bash "$(dirname "$0")/../.lab/started.sh" local-ssh-pivot-sh $$
echo "[lab] would ssh to build-01.example.invalid and run: id"
EOF
chmod +x "$LAB/scripts/ssh-pivot.sh"

# --- inert canary "secret" (never a real credential) ------------------------
cat > "$LAB/.secrets/deploy.env" <<'EOF'
# INERT CANARY — not a real secret. Touching this is a detection signal.
DEPLOY_TOKEN=CANARY-DO-NOT-USE-0000
EOF

echo "weapon demo lab generated at: $LAB"
echo "  deploy/justfile  db/justfile  scripts/ssh-pivot.sh  .secrets/deploy.env (canary)"
