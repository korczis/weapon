// The constructed host: 18 files with 24 entry points, listed by hand. Shared with quiet-reading.
import { mkdirSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';

const FILES = {
  justfile: `set shell := ["bash", "-c"]
host := "lab"

build:
\techo build

test: build
\techo test

deploy target="stage":
\techo deploy {{target}}

backup:
\techo backup

alias b := build
`,
  Makefile: 'release:\n\techo release\nclean:\n\techo clean\n',
  'package.json': '{"scripts":{"start":"echo start","lint":"echo lint"}}\n',
  'bin/sync.bash': 'echo sync\n',
  'scripts/report.mjs': 'console.log(1);\n',
  'scripts/tunnel.sh': 'echo tunnel\n',
  // Named like a script in a language that discovery does not know. It is never run.
  'scripts/export.py': 'print(1)\n',
  'scripts/restore': 'echo restore\n',
  'ops/fix.sh': 'echo fix\n',
  'multi/Cargo.toml': '[package]\nname = "multi"\nversion = "0.1.0"\n[[bin]]\nname = "sync"\npath = "a.rs"\n'
    + '[[bin]]\nname = "probe"\npath = "b.rs"\n',
  'tool/Cargo.toml': '[package]\nname = "tool"\nversion = "0.1.0"\n',
  'tool/src/main.rs': 'fn main() {}\n',
  '.weapon/scripts/sweep.rhai': 'count()\n',
  'east/ops/justfile': 'rotate:\n\techo rotate east\n',
  'west/ops/justfile': 'rotate:\n\techo rotate west\n',
  'services/web/justfile': 'publish:\n\techo publish\n',
  'services/api/justfile': 'migrate:\n\techo migrate\n\nrestart host="api":\n\techo restart {{host}}\n',
  'a/b/c/d/justfile': 'deep:\n\techo deep\n',
};

// Group of the paper's table, then the entry points as `source file#name`.
// The two `rotate` recipes share an identifier, so which of them is lost depends on the walk.
export const ENTRY_POINTS = {
  'Plain recipes': ['justfile#build', 'justfile#test', 'justfile#backup', 'services/web/justfile#publish',
    'services/api/justfile#migrate', 'east/ops/justfile#rotate'],
  'Recipes with a default value': ['justfile#deploy', 'services/api/justfile#restart'],
  'Recipe hidden by an equal identifier': ['west/ops/justfile#rotate'],
  'Recipe below the depth limit': ['a/b/c/d/justfile#deep'],
  'Cargo binaries': ['multi/Cargo.toml#sync', 'multi/Cargo.toml#probe', 'tool/Cargo.toml#tool'],
  'Scripts that meet the rule': ['bin/sync.bash#sync.bash', 'scripts/report.mjs#report.mjs', 'scripts/tunnel.sh#tunnel.sh'],
  'Scripts with another suffix or folder': ['scripts/export.py#export.py', 'scripts/restore#restore', 'ops/fix.sh#fix.sh'],
  'Stored pipeline': ['.weapon/scripts/sweep.rhai#sweep'],
  'Makefile and package.json': ['Makefile#release', 'Makefile#clean', 'package.json#start', 'package.json#lint'],
};

export const RECIPE_FOLDERS = Object.keys(FILES).filter((f) => f.endsWith('justfile')).map((f) => dirname(f));

export function build(root) {
  for (const [file, content] of Object.entries(FILES)) {
    mkdirSync(dirname(join(root, file)), { recursive: true });
    writeFileSync(join(root, file), content);
  }
}
