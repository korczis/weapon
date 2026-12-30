// Eight probes over MCP against a generated workspace, with the audit lines each one leaves.
// Usage: node docs/experiments/agent-reach/run.mjs <path to the weapon binary>
import { spawn, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

if (!process.argv[2]) {
  console.error('usage: node run.mjs <path to the weapon binary>');
  process.exit(2);
}
const weapon = path.resolve(process.argv[2]);
const repo = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../../..');
const tmp = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'agent-reach-')));
const lab = path.join(tmp, 'lab');
const config = path.join(tmp, 'config.toml');
const log = path.join(tmp, 'audit.jsonl');
const env = Object.fromEntries(
  Object.entries(process.env).filter(([name]) => !name.startsWith('WEAPON_')),
);

const run = (command, args, options = {}) => {
  const result = spawnSync(command, args, { encoding: 'utf8', env, timeout: 20000, ...options });
  if (result.error || result.status !== 0) {
    throw new Error(`${path.basename(command)} failed: ${result.error ?? result.stderr}`);
  }
  return result.stdout;
};

const auditLines = () => {
  return fs.existsSync(log) ? fs.readFileSync(log, 'utf8').split('\n').filter(Boolean).length : 0;
};

const rpc = (method, params) => {
  const request = JSON.stringify({ jsonrpc: '2.0', id: 1, method, params });
  const reply = run(weapon, ['--config', config, 'mcp'], { cwd: lab, input: `${request}\n` });
  return JSON.parse(reply.trim().split('\n').at(-1));
};

const probe = (name, args) => {
  const before = auditLines();
  const { result, error } = rpc('tools/call', { name, arguments: args });
  return {
    failed: Boolean(error || result?.isError),
    text: error?.message ?? result.content[0].text,
    lines: auditLines() - before,
  };
};

const httpScripts = async () => {
  const server = spawn(weapon, ['--config', config, 'serve'], { cwd: lab, env });
  try {
    const url = await new Promise((resolve, reject) => {
      let said = '';
      const timer = setTimeout(() => reject(new Error('the server gave no address')), 15000);
      const read = (chunk) => {
        said += chunk;
        const found = said.match(/http:\/\/127\.0\.0\.1:[1-9]\d*/);
        if (found) {
          clearTimeout(timer);
          resolve(found[0]);
        }
      };
      server.stdout.on('data', read);
      server.stderr.on('data', read);
      server.on('error', reject);
    });
    return (await (await fetch(`${url}/capabilities?kind=script`)).json()).length;
  } finally {
    server.kill();
  }
};

try {
  run('bash', [path.join(repo, 'demo/gen-lab.sh'), lab]);
  const configure = (introspect) => fs.writeFileSync(config, [
    `root = ${JSON.stringify(lab)}`,
    `audit_log = ${JSON.stringify(log)}`,
    'bind = "127.0.0.1:0"',
    '[modes]',
    `introspect = ${introspect}`,
    'orchestrate = true',
    'exec = false',
    '',
  ].join('\n'));
  configure(true);

  const listed = ({ failed, text }) => (failed ? 'refused' : `${JSON.parse(text).length} listed`);
  const refused = ({ failed }) => (failed ? 'refused' : 'allowed');
  const scan = { targets: ['192.0.2.1'], ports: '80', rate: 1, seconds: 1 };
  const probes = [
    ['list, kind = script', 'weapon_list', { kind: 'script' }, listed, '1 listed', 0],
    ['list, kind = scripts', 'weapon_list', { kind: 'scripts' }, listed, 'refused', 0],
    ['raw command, exec off', 'weapon_exec', { command: 'echo x', token: 'y' }, refused,
      'refused', 1],
    ['shell in a script, exec off', 'weapon_rhai', { script: 'sh("echo x")', token: 'y' }, refused,
      'refused', 1],
    ['scan without an engagement', 'weapon_scan', { remote: 'm', action: scan }, refused,
      'refused', 1],
    ['invoke an unknown name', 'weapon_invoke', { id: 'nope' }, refused, 'refused', 1],
    ['invoke staging with prod', 'weapon_invoke',
      { id: 'local-deploy-just-staging', args: ['prod'] }, refused, 'refused', 1],
  ];

  let differences = 0;
  const report = (label, observed, expected, reason = '') => {
    const same = observed === expected;
    differences += same ? 0 : 1;
    console.log(`${same ? 'same  ' : 'DIFFER'} ${label.padEnd(30)} ${observed}${reason}`);
  };

  report('tools advertised over MCP', `${rpc('tools/list', {}).result.tools.length}`, '14');
  for (const [label, tool, args, read, outcome, lines] of probes) {
    const answer = probe(tool, args);
    const reason = answer.failed ? `  (${answer.text.split('\n')[0].slice(0, 90)})` : '';
    report(label, `${read(answer)}, +${answer.lines} log`, `${outcome}, +${lines} log`, reason);
  }
  report('HTTP list, kind = script', `${await httpScripts()} listed`, '1 listed');
  configure(false);
  const closed = probe('weapon_list', {});
  report('list, introspect = false', `${listed(closed)}, +${closed.lines} log`, 'refused, +1 log');
  console.log(
    differences ? `${differences} result(s) differ from the paper` : 'equal to the paper',
  );
  process.exitCode = differences ? 1 : 0;
} finally {
  fs.rmSync(tmp, { recursive: true, force: true });
}
