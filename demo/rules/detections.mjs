// The detections of demo/detect and the header each of them carries in its comments:
//
//   detection: <the name of the file without its ending>
//   reads: <what it reads, one or more of READS>
//   techniques: <identifiers of techniques.json, or none>
//   blind: <something it cannot see; one line for each>
//
// One without it is refused, and so is a technique that techniques.json does not list.

import { readdirSync, readFileSync } from 'node:fs';
import { join, parse } from 'node:path';
import { fileURLToPath } from 'node:url';

export const DETECT = fileURLToPath(new URL('../detect', import.meta.url));
export const TECHNIQUES = JSON.parse(readFileSync(new URL('techniques.json', import.meta.url), 'utf8')).techniques;
export const READS = ['audit-log', 'capabilities', 'file-reads', 'network', 'process-starts'];

/** The values of one field, without the marks of a comment around the line. */
const field = (text, name) => [...text.matchAll(new RegExp(`^[ \\t/*#]*${name}:[ \\t]*(.*?)[ \\t]*$`, 'gm'))]
  .map(([, value]) => value);

/** The header of one detection. Throws with everything that is wrong with it. */
export function header(file, text) {
  const { name, ext } = parse(file);
  const wrong = [];
  const one = (key) => {
    const found = field(text, key);
    if (found.length !== 1 || !found[0]) wrong.push(`it needs one line \`${key}: ...\`, and has ${found.length}`);
    return found[0] ?? '';
  };
  const list = (value) => value.split(',').map((part) => part.trim()).filter(Boolean);
  const named = one('detection');
  if (named && named !== name) wrong.push(`it is called \`${named}\`, and its file \`${name}\``);
  const reads = list(one('reads'));
  for (const source of reads.filter((r) => !READS.includes(r))) {
    wrong.push(`it reads \`${source}\`, which is none of ${READS.join(', ')}`);
  }
  const meant = list(one('techniques'));
  const techniques = meant.length === 1 && meant[0] === 'none' ? [] : meant;
  for (const id of techniques.filter((t) => !Object.hasOwn(TECHNIQUES, t))) {
    wrong.push(`the technique \`${id}\` is not in demo/rules/techniques.json`);
  }
  const blind = field(text, 'blind');
  if (!blind.length || blind.includes('')) wrong.push('it needs a line `blind: ...` for each thing it cannot see');
  if (wrong.length) throw new Error(`demo/detect/${file}: ${wrong.join('; ')}`);
  // A rule the demo can run is a function of Rhai with the name of the detection.
  const called = name.replaceAll('-', '_');
  const runs = ext === '.rhai' && new RegExp(`^fn ${called}\\(`, 'm').test(text);
  return { name, file, reads, techniques, blind, rule: runs ? called : null };
}

/** Every detection of a folder. All that is there is one, but for its README in both languages. */
export function detections(folder = DETECT) {
  return readdirSync(folder).filter((file) => !/^README(\.cs)?\.md$/.test(file)).sort()
    .map((file) => header(file, readFileSync(join(folder, file), 'utf8')));
}
