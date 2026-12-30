// Two recorded runs of a synthetic lab, two detection rules over them, and what each saw, missed and reported without need.
// Exits 1 when a verdict, a count or the parent of a start differs from the published one.
// Usage: node docs/experiments/detection-rules/run.mjs <path to the weapon binary>
import { deepStrictEqual } from 'node:assert';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { results, told } from '../../../demo/rules/run.mjs';

if (!process.argv[2]) throw new Error('usage: node run.mjs <weapon binary>');
const PUBLISHED = JSON.parse(readFileSync(new URL('published.json', import.meta.url), 'utf8'));
const measured = results(resolve(process.argv[2]));
console.log(told(measured));
deepStrictEqual(measured, PUBLISHED);
console.log('equal to the published result');
