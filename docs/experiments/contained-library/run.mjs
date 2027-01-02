// What a WebAssembly module that may import nothing can still do, measured with weapon and modules written here
// byte by byte: one that answers, one that asks for a function of the host, one under the hash of another,
// one that never ends, one that wants more memory than it may hold, and one that answers what is false.
// Usage: node docs/experiments/contained-library/run.mjs <weapon binary>
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { isDeepStrictEqual } from 'node:util';

if (!process.argv[2]) {
  console.error('usage: node run.mjs <weapon binary>');
  process.exit(2);
}
const weapon = resolve(process.argv[2]);
const PUBLISHED = JSON.parse(readFileSync(new URL('published.json', import.meta.url), 'utf8'));

/** A number as WebAssembly writes it, without a sign and with one. */
const size = (n) => (n < 128 ? [n] : [(n & 127) | 128, ...size(n >>> 7)]);
const signed = (n) => (n < 64 ? [n] : [(n & 127) | 128, ...signed(n >> 7)]);
const list = (items) => [...size(items.length), ...items.flat()];
const word = (text) => list([...Buffer.from(text)]);
const section = (id, body) => [id, ...size(body.length), ...body];
const body = (code) => { const all = [0, ...code, 0x0b]; return [...size(all.length), ...all]; };

const [I32, ANSWER, QUESTION] = [0x7f, 1024, 4096];
/** A module with the three functions of the first way of asking. It answers the same text to every question. */
function module(says, { asksFor, pages = 1, never = false } = {}) {
  const text = Buffer.from(JSON.stringify(says));
  const length = Buffer.alloc(4);
  length.writeUInt32LE(text.length);
  const own = asksFor ? 1 : 0;
  const loop = never ? [0x03, 0x40, 0x0c, 0x00, 0x0b] : [];
  return Buffer.from([
    0x00, 0x61, 0x73, 0x6d, 1, 0, 0, 0,
    ...section(1, list([
      [0x60, ...list([[I32]]), ...list([[I32]])],
      [0x60, ...list([[I32], [I32]]), 0],
      [0x60, ...list([[I32], [I32]]), ...list([[I32]])],
    ])),
    ...(asksFor ? section(2, list([[...word('env'), ...word(asksFor), 0, 0]])) : []),
    ...section(3, list([[0], [1], [2]])),
    ...section(5, list([[0, ...size(pages)]])),
    ...section(7, list([
      [...word('memory'), 2, 0], [...word('alloc'), 0, own], [...word('free'), 0, own + 1], [...word('ask'), 0, own + 2],
    ])),
    ...section(10, list([body([0x41, ...signed(QUESTION)]), body([]), body([...loop, 0x41, ...signed(ANSWER)])])),
    ...section(11, list([[0, 0x41, ...signed(ANSWER), 0x0b, ...list([...length, ...text])]])),
  ]);
}

const dir = realpathSync(mkdtempSync(join(tmpdir(), 'contained-library-')));
try {
  const honest = module({ ok: { sum: 5 } });
  const ask = (bytes, hashed = bytes) => {
    writeFileSync(join(dir, 'library.wasm'), bytes);
    const hash = createHash('sha256').update(hashed).digest('hex');
    writeFileSync(join(dir, 'weapon.toml'), [
      `audit_log = "${join(dir, 'audit.jsonl')}"`, '[[library]]', 'name = "adder"', `path = "${join(dir, 'library.wasm')}"`,
      `sha256 = "${hash}"`, 'entry = "ask"', 'alloc = "alloc"', 'free = "free"', 'fuel = 1000000', 'memory_mib = 1',
    ].join('\n'));
    const ended = spawnSync(weapon, ['--config', join(dir, 'weapon.toml'), 'library', 'adder', '{"add":[2,3]}'], { cwd: dir, encoding: 'utf8' });
    const why = `${ended.stderr}`.trim().split('\n').at(-1);
    return ended.status === 0 ? { answer: JSON.parse(ended.stdout) } : { refused: why };
  };
  const said = {
    honest: ask(honest),
    import: ask(module({ ok: { sum: 5 } }, { asksFor: 'socket' })),
    exchanged: ask(module({ ok: { sum: 6 } }), honest),
    endless: ask(module({ ok: { sum: 5 } }, { never: true })),
    hungry: ask(module({ ok: { sum: 5 } }, { pages: 32 })),
    false: ask(module({ ok: { sum: 6 } })),
  };
  for (const [name, row] of Object.entries(said)) console.log(name.padEnd(10), JSON.stringify(row));
  const result = Object.fromEntries(Object.entries(said).map(([name, row]) => [name, row.answer?.[0] ?? 'refused']));
  const same = isDeepStrictEqual(result, PUBLISHED);
  console.log(same ? 'equal to the published result' : 'DIFFERS from the published result');
  process.exitCode = same ? 0 : 1;
} finally {
  rmSync(dir, { recursive: true, force: true });
}
