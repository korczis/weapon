// scripts/cards.mjs refuses a card that is stale or described as something else.
import { deepStrictEqual, strictEqual } from 'node:assert';
import { test } from 'node:test';
import { alt, described, faults, hash, mark, marked } from '../scripts/cards.mjs';

const svg = '<svg><text x="1">weapon</text><text>small</text><g><text>Two &amp;</text><text>three.</text></g><text>foot</text></svg>';
const site = 'og_alt = { en = "weapon: Two & three.", cs = "jinak" }';
const png = Buffer.alloc(40);

test('a card is described by its name and its headline', () => {
  strictEqual(described(svg), 'weapon: Two & three.');
  strictEqual(alt(site, 'cs'), 'jinak');
  strictEqual(alt('', 'en'), undefined);
});

test('a card that is stale or described as something else is refused', () => {
  const good = marked(png, hash(svg));
  deepStrictEqual(faults({ lang: 'en', svg, png: good, site }), []);
  strictEqual(faults({ lang: 'cs', svg, png: good, site }).length, 1);
  strictEqual(faults({ lang: 'en', svg: svg.replace('foot', 'feet'), png: good, site }).length, 1);
  strictEqual(mark(Buffer.from('no mark')), undefined);
});
