// Renders the pictures that a shared link shows from their drawings, and refuses one that is stale
// or described as something else.
//
// The share cards: site/static/assets/og.svg and og-cs.svg, rendered to the PNG that a link shows.
// A PNG carries the hash of the SVG it was made from, so a card that no longer shows its source, or
// whose description says something else, is refused.
// Usage: node scripts/cards.mjs [--check]

import { createHash } from 'node:crypto';
import { readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import zlib from 'node:zlib';

const ROOT = resolve(import.meta.dirname, '..');
const CARDS = { en: 'og', cs: 'og-cs' };
const KEY = 'svg-sha256';

const unescape = (text) => text.replaceAll('&lt;', '<').replaceAll('&gt;', '>').replaceAll('&amp;', '&');

/** What a card says at the top and in its headline, as its description has to say it. */
export function described(svg) {
  const lines = [...svg.matchAll(/<text[^>]*>([^<]*)<\/text>/g)].map((m) => unescape(m[1]));
  const [name, , ...rest] = lines;
  return `${name}: ${rest.slice(0, -1).join(' ')}`;
}

/** `og_alt` of site.toml in one language. */
export function alt(site, lang) {
  const line = site.split('\n').find((l) => l.startsWith('og_alt = ')) ?? '';
  return new RegExp(`\\b${lang} = "([^"]*)"`).exec(line)?.[1];
}

export const hash = (text) => createHash('sha256').update(text).digest('hex');

/** The PNG with a text chunk before its end. */
export function marked(png, value) {
  const body = Buffer.concat([Buffer.from('tEXt'), Buffer.from(`${KEY}\0${value}`, 'latin1')]);
  const [size, sum] = [Buffer.alloc(4), Buffer.alloc(4)];
  size.writeUInt32BE(body.length - 4);
  sum.writeUInt32BE(zlib.crc32(body));
  const end = png.length - 12;
  return Buffer.concat([png.subarray(0, end), size, body, sum, png.subarray(end)]);
}

/** The value `marked` put there. */
export function mark(png) {
  const at = png.indexOf(`tEXt${KEY}\0`, 0, 'latin1');
  return at < 0 ? undefined : png.subarray(at + KEY.length + 5, at + KEY.length + 69).toString('latin1');
}

/** The colours of a drawing that are no grey and not in the theme. */
export function foreign(svg, theme) {
  const strong = (hex) => {
    const parts = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
    return Math.max(...parts) - Math.min(...parts) > 48;
  };
  const used = new Set((svg.match(/#[0-9a-f]{6}\b/gi) ?? []).map((hex) => hex.toLowerCase()));
  return [...used].filter((hex) => strong(hex) && !theme.toLowerCase().includes(hex));
}

/** Why the card of a language is not in order. */
export function faults({ lang, svg, png, site }) {
  const found = [];
  if (alt(site, lang) !== described(svg)) found.push(`og_alt.${lang} says "${alt(site, lang)}", the card "${described(svg)}"`);
  if (mark(png) !== hash(svg)) found.push(`the PNG of ${lang} is not made from its SVG; run node scripts/cards.mjs`);
  return found;
}

async function render(svg) {
  const { chromium } = await import('playwright-core');
  const font = (family, file, weight) => {
    const path = join(ROOT, `node_modules/@fontsource/${file}/files/${file}-latin`);
    const face = (part) => `@font-face{font-family:"${family}";font-weight:${weight};${part === '-ext' ? 'unicode-range:U+100-24F;' : ''}src:url(data:font/woff2;base64,${readFileSync(`${path}${part}-${weight}-normal.woff2`, 'base64')})}`;
    return face('') + face('-ext');
  };
  const fonts = font('IBM Plex Sans', 'ibm-plex-sans', 400) + font('IBM Plex Sans', 'ibm-plex-sans', 600)
    + font('IBM Plex Mono', 'ibm-plex-mono', 400) + font('IBM Plex Sans Condensed', 'ibm-plex-sans-condensed', 700);
  const browser = await chromium.launch({ channel: 'chrome' });
  try {
    const page = await browser.newPage({ viewport: { width: 1200, height: 630 } });
    await page.setContent(`<style>${fonts}body{margin:0}svg{display:block}</style>${svg}`);
    await page.evaluate(() => document.fonts.ready);
    return await page.screenshot();
  } finally {
    await browser.close();
  }
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const site = readFileSync(join(ROOT, 'site/i18n/site.toml'), 'utf8');
  const theme = readFileSync(join(ROOT, 'styles/theme.css'), 'utf8');
  const found = [];
  for (const name of ['icon', ...Object.values(CARDS)]) {
    const own = foreign(readFileSync(join(ROOT, 'site/static/assets', `${name}.svg`), 'utf8'), theme);
    if (own.length) found.push(`${name}.svg has ${own.join(', ')}, which styles/theme.css does not`);
  }
  for (const [lang, name] of Object.entries(CARDS)) {
    const at = join(ROOT, 'site/static/assets', name);
    const svg = readFileSync(`${at}.svg`, 'utf8');
    if (!process.argv.includes('--check')) writeFileSync(`${at}.png`, marked(await render(svg), hash(svg)));
    found.push(...faults({ lang, svg, png: readFileSync(`${at}.png`), site }));
  }
  if (found.length) {
    console.error(found.join('\n'));
    process.exit(1);
  }
  console.log('the share cards show their sources and are described as they are');
}
