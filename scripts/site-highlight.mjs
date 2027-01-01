// Marks the Rhai of the built pages with the classes the editor gives it, so the pages need no
// script for their colours.
//
// Mark the Rhai of the built pages with the classes the editor gives it, so a page needs no
// script to show them: the grammar is site/editor/rhai.mjs, the colours are styles/rhai.css.
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { StreamLanguage } from '@codemirror/language';
import { classHighlighter, highlightCode } from '@lezer/highlight';
import { RHAI } from '../site/editor/rhai.mjs';

const { parser } = StreamLanguage.define(RHAI);
const ENTITIES = [['&lt;', '<'], ['&gt;', '>'], ['&quot;', '"'], ['&#39;', "'"], ['&#x27;', "'"], ['&#x2F;', '/'], ['&amp;', '&']];
const BLOCK = /(<pre[^>]* data-code="rhai"[^>]*><code[^>]*>)([^<]*)(<\/code>)/g;

const plain = (html) => ENTITIES.reduce((text, [name, sign]) => text.replaceAll(name, sign), html);
const escaped = (text) => text.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;');

/** A script as HTML: each token in a span with its class. */
export function marked(script) {
  let out = '';
  highlightCode(script, parser.parse(script), classHighlighter,
    (text, classes) => { out += classes ? `<span class="${classes}">${escaped(text)}</span>` : escaped(text); },
    () => { out += '\n'; });
  return out;
}

/** A page with every block of Rhai marked. A block that is marked already stays as it is. */
export const page = (html) => html.replace(BLOCK, (_, open, text, close) => open + marked(plain(text)) + close);

/** Mark every page under a folder; answers how many changed. */
export function site(root) {
  const names = readdirSync(root, { recursive: true }).filter((n) => n.endsWith('.html'));
  return names.filter((name) => {
    const html = readFileSync(join(root, name), 'utf8');
    const done = page(html);
    if (done !== html) writeFileSync(join(root, name), done);
    return done !== html;
  }).length;
}

if (process.argv[1] === import.meta.filename) console.log(`site highlight: Rhai marked on ${site(process.argv[2])} pages`);
