// The grammar and the step that marks the built pages. The browser suite asks that the editor
// gives every file of examples/ the same classes.
import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { EditorState } from '@codemirror/state';
import { StreamLanguage, getIndentation, indentUnit } from '@codemirror/language';
import { marked, page, site } from '../scripts/site-highlight.mjs';
import { RHAI } from '../site/editor/rhai.mjs';

const spans = (script) => [...marked(script).matchAll(/<span class="tok-([^"]+)">([^<]*)<\/span>/g)].map((m) => [m[1], m[2]]);

test('every kind of token has its class, over nested comments, texts and lines', () => {
  const script = '/* a /* b */ c */ let x = 0x1f; // end\nif true { f(`n ${#{a: {1}}} m`, "s\\"", \'c\') }\n`two\nlines`\n/* open\nstill */ y';
  const seen = spans(script).map(String);
  for (const wanted of [['comment', '/* a /* b */ c */'], ['keyword', 'let'], ['variableName', 'x'], ['operator', '='],
    ['number', '0x1f'], ['punctuation', ';'], ['comment', '// end'], ['atom', 'true'], ['macroName', 'f'], ['string', '`n ${'],
    ['number', '1'], ['string', ' m`'], ['string', '"s\\""'], ['string', "'c'"], ['string', 'lines`'], ['comment', 'still */'], ['variableName', 'y']]) {
    assert.ok(seen.includes(String(wanted)), `no ${wanted} in ${seen.join(' ')}`);
  }
});

test('a page keeps its text, gets its classes once and leaves other languages alone', () => {
  const block = (lang, text) => `<pre data-code="${lang}" translate="no"><code class="x">${text}</code></pre>`;
  const html = block('rhai', 'a &lt; &quot;&amp;lt;&quot;') + block('sh', 'if true');
  const done = page(html);
  assert.ok(done.includes('<span class="tok-operator">&lt;</span> <span class="tok-string">"&amp;lt;"</span>'), done);
  assert.ok(done.endsWith(block('sh', 'if true')));
  assert.equal(page(done), done);
});

test('every page under the folder is marked, once', () => {
  const root = mkdtempSync(join(tmpdir(), 'weapon-highlight-'));
  mkdirSync(join(root, 'cs'));
  writeFileSync(join(root, 'cs/index.html'), '<pre data-code="rhai"><code>1</code></pre>');
  writeFileSync(join(root, 'index.html'), '<p>1</p>');
  assert.equal(site(root), 1);
  assert.equal(site(root), 0);
  assert.equal(readFileSync(join(root, 'cs/index.html'), 'utf8'), '<pre data-code="rhai"><code><span class="tok-number">1</span></code></pre>');
  rmSync(root, { recursive: true });
});

test('a line after an opening brace is one step deeper, a closing one is not', () => {
  const indent = (doc) => getIndentation(EditorState.create({ doc, extensions: [StreamLanguage.define(RHAI), indentUnit.of('    ')] }), doc.lastIndexOf('\n') + 1);
  assert.equal(indent('if x {\ny'), 4);
  assert.equal(indent('  y\n}'), 0);
});
