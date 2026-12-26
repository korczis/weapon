#!/usr/bin/env bash
# gen-lab.sh — materialize a DISPOSABLE, SYNTHETIC workspace for the weapon demo.
#
# Everything here is fake: recipes only `echo` what a real deploy/DB/SSH action
# would do, and the only "secrets" are inert canary strings. There are NO real
# credentials, NO real hosts, and NO third-party data. The lab exists so the
# end-to-end demo (recon -> compose -> detect) runs against something the author
# owns and can throw away.
#
# Usage:   bash demo/gen-lab.sh [LAB_DIR]
# Default: ./target/weapon-lab   (git-ignored build output)
set -euo pipefail

LAB="${1:-target/weapon-lab}"
rm -rf "$LAB"
mkdir -p "$LAB"/{deploy,db,scripts,.secrets}

# --- a "deploy" justfile: simulates reaching staging/production -------------
cat > "$LAB/deploy/justfile" <<'EOF'
# Synthetic deploy recipes. Each only echoes; nothing leaves the machine.
set shell := ["bash", "-euo", "pipefail", "-c"]

# Ship the app to staging (SIMULATED).
staging:
    @echo "[lab] would deploy build to staging.example.invalid"

# Ship the app to production (SIMULATED). The juicy pivot.
prod:
    @echo "[lab] would deploy build to prod.example.invalid using CANARY-DEPLOY-TOKEN"

# Roll production back one release (SIMULATED).
rollback:
    @echo "[lab] would roll prod.example.invalid back by one release"
EOF

# --- a "db" justfile: simulates database admin -------------------------------
cat > "$LAB/db/justfile" <<'EOF'
set shell := ["bash", "-euo", "pipefail", "-c"]

# Apply pending migrations (SIMULATED).
migrate:
    @echo "[lab] would run 3 pending migrations against db.example.invalid"

# Dump the production database (SIMULATED) — high-impact capability.
dump:
    @echo "[lab] would pg_dump prod db to /tmp/lab-dump.sql (SIMULATED)"
EOF

# --- a standalone pivot script ----------------------------------------------
cat > "$LAB/scripts/ssh-pivot.sh" <<'EOF'
#!/usr/bin/env bash
# Synthetic lateral-movement helper. Echoes only.
set -euo pipefail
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
