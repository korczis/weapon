// Reads a source for the other gates: its code without comments, the commands a script always runs,
// the tests of a Rust file.
//
// How every gate reads a source. A name in a comment, a commented command and the usage text of a
// script once passed for the thing itself, each in another gate, so the raw text of a source is not to
// be had: `text` refuses a program's file and names the readings below. tests/gates.test.mjs refuses a
// gate that opens a file by itself.
//
//   text      a document, a record or a setting, as it stands
//   head      the first lines of any file, comments included: where a file says that it is generated
//   code      a source without its comments
//   bare      a source without its comments and without what stands in its strings
//   commands  what a shell script always runs and stops at: whole lines outside every block and
//             function, while `set -e` holds and before the script can leave
//   tests     the tests of a Rust file: functions with a test attribute, and whether each is ignored
//
// Not seen: a test that `cfg` leaves out, and a macro that makes tests. The languages are read by
// pattern and not parsed; what they cannot tell apart is a case in the tests.

import { execFileSync } from 'node:child_process';
import { readFileSync, statSync } from 'node:fs';
import { extname, join } from 'node:path';

const STRING = String.raw`"(?:[^"\\]|\\[\s\S])*"`;
const RUST = new RegExp(String.raw`(\/\/[^\n]*|\/\*[\s\S]*?\*\/)|b?r(#*)"[\s\S]*?"\2|${STRING}|'(?:[^'\\\n]|\\(?:u\{[^}]*\}|x..|.))'`, 'g');
// A slash after a value divides; anywhere else a pattern begins, and quotes in it open no text.
const JS = new RegExp(String.raw`(\/\/[^\n]*|\/\*[\s\S]*?\*\/)|${STRING}|'(?:[^'\\\n]|\\[\s\S])*'|(?<=(?:^|[=(,:;!&|?{}[\n>+]|return)\s*)\/(?:[^/\\\n[]|\\.|\[(?:[^\]\\\n]|\\.)*\])+\/[a-z]*`, 'g');
const SHELL = new RegExp(String.raw`((?<=^|[\s;(&|])#[^\n]*)|<<-?\s*(['"]?)(\w+)\2[^\n]*\n[\s\S]*?\n\s*\3(?=\n|$)|'[^']*'|${STRING}|\\.`, 'gm');
const LEAN = new RegExp(String.raw`(\/-[\s\S]*?-\/|--[^\n]*)|${STRING}`, 'g');
const LANGUAGES = { '.rs': RUST, '.mjs': JS, '.js': JS, '.cjs': JS, '.sh': SHELL, '.lean': LEAN };

export const isSource = (file) => extname(file) in LANGUAGES;

const lines = (text) => text.replace(/[^\n]/g, '');

/** Where the template that opens at `at` ends: another one may stand in its `${…}`. */
function template(text, at) {
  let depth = 0;
  for (let i = at + 1; i < text.length; i += 1) {
    if (text[i] === '\\') i += 1;
    else if (depth && `"'`.includes(text[i])) i = Math.max(i, text.indexOf(text[i], i + 1));
    else if (text[i] === '`' && depth) i = template(text, i);
    else if (text[i] === '`') return i;
    else if (text.startsWith('${', i)) depth += 1;
    else if (text[i] === '}' && depth) depth -= 1;
  }
  return text.length;
}

/** The templates of a script, taken out before its patterns are read and put back after. */
function held(text) {
  const kept = [];
  let out = '';
  let from = 0;
  const outside = new RegExp(`${JS.source}|(\`)`, 'g');
  for (let hit = outside.exec(text); hit; hit = outside.exec(text)) {
    if (!hit[2]) continue;
    const end = template(text, hit.index);
    out += `${text.slice(from, hit.index)}\u0001${kept.push(text.slice(hit.index, end + 1)) - 1}\u0001`;
    from = end + 1;
    outside.lastIndex = from;
  }
  return { out: out + text.slice(from), back: (whole) => whole.replace(/\u0001(\d+)\u0001/g, (_, n) => kept[n]), empty: (whole) => whole.replace(/\u0001(\d+)\u0001/g, (_, n) => `\`${lines(kept[n])}\``) };
}

function reading(file, whole, strings, here = true) {
  const pattern = LANGUAGES[extname(file)];
  if (!pattern) throw new Error(`${file} is no source this can read`);
  const js = pattern === JS && held(whole);
  const out = (js ? js.out : whole).replace(pattern, (hit, comment) => {
    if (comment !== undefined || (!here && hit.startsWith('<<'))) return lines(hit);
    return strings || hit.startsWith('\\') ? hit : `""${lines(hit)}`;
  });
  if (!js) return out;
  return strings ? js.back(out) : js.empty(out);
}

export const codeOf = (file, whole) => reading(file, whole, true);
export const bareOf = (file, whole) => reading(file, whole, false);

const OPENS = /^(?:if|for|while|until|case)\b|(?:\{|\()$/;
const CLOSES = /(?:^|[\s;])(?:fi|done|esac)\b|^[})]/;
const LEAVES = /^(?:exit|exec|return)\b/;
const STOPS = /^set -\w*e/;

/** What a shell script always runs and stops at, a command to a line, each with single spaces. */
export function commandsOf(whole) {
  const out = [];
  let depth = 0;
  // What it hands to a program as text is no command.
  for (const raw of reading('a.sh', whole, true, false).replace(/\\\n/g, ' ').split('\n')) {
    const line = raw.trim().replace(/\s+/g, ' ');
    const opens = OPENS.test(line);
    const closes = CLOSES.test(line);
    if (/^set \+/.test(line)) break;
    if (!depth && !opens && !closes && (out.length ? line : STOPS.test(line))) out.push(line);
    if (!depth && LEAVES.test(line)) break;
    depth = Math.max(0, depth + Number(opens) - Number(closes));
  }
  return out;
}

/** The tests of a Rust file. */
export function testsOf(whole) {
  const marked = /((?:#\[[^\]]*\]\s*)+)(?:pub(?:\([^)]*\))? )?(?:async )?fn (\w+)/g;
  return [...bareOf('a.rs', whole).matchAll(marked)].filter(([, marks]) => /#\[(?:\w+::)*test\s*[\](]/.test(marks))
    .map(([, marks, name]) => ({ name, ignored: /\bignore\b/.test(marks) }));
}

/** The files of a repository, each read as what it is. A file that is not there is an empty text. */
export function sources(root) {
  const has = (file) => statSync(join(root, file), { throwIfNoEntry: false })?.isFile() ?? false;
  const whole = (file) => (has(file) ? readFileSync(join(root, file), 'utf8') : '');
  return {
    has,
    text(file) {
      if (isSource(file)) throw new Error(`${file} is a source: a gate asks for its code, its commands or its tests`);
      return whole(file);
    },
    head: (file) => whole(file).slice(0, 400),
    code: (file) => codeOf(file, whole(file)),
    bare: (file) => bareOf(file, whole(file)),
    commands: (file) => commandsOf(whole(file)),
    tests: (file) => testsOf(whole(file)),
    /** What git has here, and what it would take. */
    files: () => execFileSync('git', ['ls-files', '--cached', '--others', '--exclude-standard'], { cwd: root, encoding: 'utf8', maxBuffer: 1 << 26 })
      .split('\n').filter((f) => f && has(f)),
  };
}
