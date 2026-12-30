#!/usr/bin/env node
// Exhaustive comparison and planted faults for the scope gate. See README.md.
// Works on copies in a temporary folder; the checkout is only read.
import { execFile } from 'node:child_process';
import { cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { isDeepStrictEqual } from 'node:util';

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, '../../..');
const WORKERS = 4;
const E = 'egress.rs';
const G = 'engagement.rs';

const WITHIN = 'other.start <= self.start && self.end <= other.end';
const JOIN = 'low <= last.2.saturating_add(1)';
// Part of the decision, name of the fault, file, original text, faulty text.
const FAULTS = [
  ['expiry and duration', 'expiry boundary', E, 'now_s >= token.expires_at_s', 'now_s > token.expires_at_s'],
  ['expiry and duration', 'expiry dropped', E, 'now_s >= token.expires_at_s', 'false'],
  ['expiry and duration', 'duration dropped', E, 'request.deadline_s > token.deadline_s', 'false'],
  ['expiry and duration', 'duration boundary', E, 'request.deadline_s > token.deadline_s', 'request.deadline_s >= token.deadline_s'],
  ['expiry and duration', 'outlasting run allowed', G, 'permit.in_time(now)?;', ''],
  ['expiry and duration', 'run ending at expiry refused', G, 'end <= self.expires', 'end < self.expires'],
  ['nonce, empty request, rate', 'nonce dropped', E, 'request.nonce != token.nonce', 'false'],
  ['nonce, empty request, rate', 'empty request allowed', E, 'request.ranges.is_empty()', 'false'],
  ['nonce, empty request, rate', 'rate dropped', E, 'request.rate_pps > token.rate_pps', 'false'],
  ['nonce, empty request, rate', 'rate boundary', E, 'request.rate_pps > token.rate_pps', 'request.rate_pps >= token.rate_pps'],
  ['addresses of the request', 'containment dropped', E, 'if !token.ranges.iter().any(|granted| range.within(granted))', 'if false'],
  ['addresses of the request', 'upper bound dropped', E, WITHIN, 'other.start <= self.start'],
  ['addresses of the request', 'lower bound dropped', E, WITHIN, 'self.end <= other.end'],
  ['addresses of the request', 'either bound suffices', E, WITHIN, WITHIN.replace('&&', '||')],
  ['merging of ranges', 'merged across a gap', G, JOIN, 'low <= last.2.saturating_add(2)'],
  ['merging of ranges', 'neighbours not merged', G, JOIN, 'low <= last.2'],
  ['ports of the request', 'ports dropped', G, '!inside(&merged(asked.clone()), &merged(ports(&self.ports)?))', 'false'],
  ['exclusions and plan addresses', 'own exclusions forgotten', G, '[self.exclude.as_slice(), &action.exclude].concat()', 'action.exclude.clone()'],
  ['exclusions and plan addresses', 'empty plan allowed', G, 'if planned.is_empty()', 'if false'],
  ['exclusions and plan addresses', 'plan containment dropped', G, 'if !inside(&flat(&planned), &flat(scope))', 'if false'],
  ['exclusions and plan addresses', 'exclusions dropped', G, '.any(|p| self.exclude.iter().any(|e| meets(p, e)))', '.any(|_| false)'],
  ['exclusions and plan addresses', 'exclusion boundary', G, 'a.start <= b.end && b.start <= a.end', 'a.start < b.end && b.start < a.end'],
  ['offline mode, plan ports and rate', 'offline dropped', G, 'self.action.offline && plan.transmits', 'false'],
  ['offline mode, plan ports and rate', 'plan ports dropped', G, '!inside(&merged(ports(&plan.ports)?), &self.ports)', 'false'],
  ['offline mode, plan ports and rate', 'plan rate dropped', G, 'plan.rate > 0.0 && plan.rate <= self.action.rate as f64', 'true'],
];
const PUBLISHED = JSON.parse(readFileSync(new URL('published.json', import.meta.url), 'utf8'));

const MANIFEST = `[package]
name = "gate"
version = "0.0.0"
edition = "2021"
[workspace]
[dependencies]
serde = { version = "1", features = ["derive"] }
chrono = { version = "0.4", features = ["serde"] }
toml = "0.8"
[profile.release]
debug-assertions = true
`;

function prepare(temp, name) {
  const crate = join(temp, name, 'crates/gate');
  mkdirSync(join(crate, 'src'), { recursive: true });
  mkdirSync(join(crate, 'tests'));
  writeFileSync(join(crate, 'Cargo.toml'), MANIFEST);
  writeFileSync(join(crate, 'src/lib.rs'), 'pub mod egress;\npub mod engagement;\n');
  for (const file of [E, G]) {
    cpSync(join(ROOT, 'crates/weapon-core/src', file), join(crate, 'src', file));
  }
  cpSync(join(HERE, 'exhaustive.rs'), join(crate, 'tests/exhaustive.rs'));
  cpSync(join(ROOT, 'Cargo.lock'), join(crate, 'Cargo.lock'));
  cpSync(join(ROOT, 'rust-toolchain.toml'), join(crate, 'rust-toolchain.toml'));
  // A unit test of the gate reads the example engagement two folders above its crate.
  cpSync(join(ROOT, 'engagement.example.toml'), join(temp, name, 'engagement.example.toml'));
  return crate;
}

function cargo(crate, args) {
  return new Promise((done, fail) => {
    const options = { cwd: crate, env: { ...process.env, CARGO_TARGET_DIR: join(crate, 'target') }, maxBuffer: 1 << 26 };
    execFile('cargo', ['test', '--release', '--offline', ...args], options, (error, stdout, stderr) => {
      // A fault counts only when tests ran and failed, never when the copy did not build.
      if (!/^test result:/m.test(stdout)) return fail(new Error(`cargo did not run the tests:\n${stderr}`));
      return done({ passed: !error, stdout });
    });
  });
}
const unit = (crate) => cargo(crate, ['--lib']);
const exhaustive = (crate) => cargo(crate, ['--test', 'exhaustive', '--', '--nocapture']);

async function plant(crate, [part, name, file, original, faulty]) {
  const path = join(crate, 'src', file);
  const source = readFileSync(path, 'utf8');
  const found = source.split(original).length - 1;
  if (found !== 1) throw new Error(`${name}: the text to change occurs ${found} times in ${file}`);
  writeFileSync(path, source.replace(original, () => faulty));
  const result = { part, name, unit: !(await unit(crate)).passed, exhaustive: !(await exhaustive(crate)).passed };
  writeFileSync(path, source);
  return result;
}

const temp = mkdtempSync(join(tmpdir(), 'scope-gate-'));
try {
  const crates = Array.from({ length: WORKERS }, (_, i) => prepare(temp, `copy${i}`));
  const clean = [await unit(crates[0]), await exhaustive(crates[0])];
  if (!clean[0].passed) throw new Error('the unit tests fail on the unmodified copy');
  const comparison = clean[1].stdout.match(/requests=.*/)[0];
  console.log(comparison);

  const results = [];
  let next = 0;
  await Promise.all(crates.map(async (crate) => {
    while (next < FAULTS.length) {
      const index = next++;
      results[index] = await plant(crate, FAULTS[index]);
    }
  }));
  const word = (detected) => (detected ? 'detected' : 'missed');
  for (const r of results) {
    console.log(`${r.part} | ${r.name} | unit ${word(r.unit)} | exhaustive ${word(r.exhaustive)}`);
  }
  const count = (test) => results.filter(test).length;
  const told = Object.fromEntries([...comparison.matchAll(/(\w+)=(\d+)/g)].map(([, name, n]) => [name, Number(n)]));
  Object.assign(told, { decisions: told.requests + told.plans, faults: results.length, unit: count((r) => r.unit),
    exhaustive: count((r) => r.exhaustive), both_missed: count((r) => !r.unit && !r.exhaustive) });
  console.log(JSON.stringify(told));

  const same = isDeepStrictEqual(told, PUBLISHED);
  console.log(same ? 'equal to the published result' : 'DIFFERS from the published result');
  process.exitCode = same ? 0 : 1;
} finally {
  rmSync(temp, { recursive: true, force: true });
}
