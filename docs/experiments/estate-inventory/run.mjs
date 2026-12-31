// The constructed estate of operation-last-ledger, calculated again and compared with the paper.
// Usage: node docs/experiments/estate-inventory/run.mjs
import { example } from '../calculated.shared.mjs';

const { same, both: row, finish } = example(import.meta.url, 'operation-last-ledger');
// Thousands of CZK, and the step after which the heirs see the item.
const assets = [[2400, 1], [500, 1], [300, 2], [180, 3], [120, 3]];
const debts = [[1150, 1], [260, 1], [640, 3], [1900, 4]];
const SECURED = 1500; // Counted for the mortgage until its balance is known in step 3.
const HEIRS = 2;

const total = (list) => list.reduce((sum, [value]) => sum + value, 0);
const seen = (list, step) => total(list.filter(([, at]) => at <= step));
const A = total(assets);
const D = total(debts);
const group = (n, mark) => String(Math.abs(n)).replace(/\B(?=(\d{3})+$)/g, mark);
const signed = (n, mark) => `${n < 0 ? '−' : '+'}${group(n, mark)}`;
const both = (label, form) => row(label, form(','), form(' '));

for (const step of [1, 2, 3, 4]) {
  const have = seen(assets, step);
  const counted = seen(debts, step) + (step < 3 ? SECURED - debts[0][0] : 0);
  const part = (list, sum) => Math.round(seen(list, step) * 100 / sum);
  both(`after step ${step}`, (mark) => `| ${group(have, mark)} | ${part(assets, A)} % `
    + `| ${group(counted, mark)} | ${part(debts, D)} % | ${signed(have - counted, mark)} |`);
}
const share = A / HEIRS;
both('assets and debts', (mark) => group(A, mark));
both('debts', (mark) => group(D, mark));
both('the mortgage', (mark) => group(debts[0][0], mark));
both('the share of one heir', (mark) => group(share, mark));
both('own property without the reservation', (mark) => group(D - share, mark));
both('the loss of each heir', (mark) => `${group(D / HEIRS, mark)} − ${group(share, mark)} = ${D / HEIRS - share}`);
same('left unpaid when both reserve', D - A === 450, D - A);
both('the debt that overturns step 3', (mark) => group(A - seen(debts, 3), mark));

finish();
