// The constructed example of the topic scoped-recon, calculated again and compared with the paper: what
// becomes of every slip of one sign in a target, and of an address that two programs read differently.
// Usage: node docs/experiments/topic-scoped-recon/run.mjs [--write]
import fs from 'node:fs';
import { example } from '../calculated.shared.mjs';

const { same, both, finish } = example(import.meta.url, 'topics/scoped-recon');
const grouped = (n) => n.toLocaleString('en-US');
const spaced = (t) => t.replaceAll(',', ' ');

/** A target as Ipv4Range::parse of crates/weapon-core/src/egress.rs reads it: the first and last address, or null. */
const whole = (text, most) => (/^\+?\d+$/.test(text) && Number(text) <= most ? Number(text) : null);
const address = (text) => {
  const bytes = text.trim().split('.').map((b) => whole(b, 255));
  return bytes.length === 4 && !bytes.includes(null) ? bytes.reduce((v, b) => v * 256 + b, 0) : null;
};
const halves = (text, sign) => [text.slice(0, text.indexOf(sign)), text.slice(text.indexOf(sign) + 1)];
const read = (given) => {
  const text = given.trim();
  if (text.includes('/')) {
    const [base, bits] = halves(text, '/');
    const [at, length] = [address(base), whole(bits.trim(), 32)];
    if (at === null || length === null) return null;
    const size = 2 ** (32 - length);
    const first = Math.floor(at / size) * size;
    return [first, first + size - 1];
  }
  const [low, high] = text.includes('-') ? halves(text, '-').map(address) : [address(text), address(text)];
  return low === null || high === null || high < low ? null : [low, high];
};
const inside = (a, b) => b[0] <= a[0] && a[1] <= b[1];
const size = ([first, last]) => last - first + 1;
const vectors = JSON.parse(fs.readFileSync(new URL('../../../tests/lab-vectors.json', import.meta.url), 'utf8')).scope
  .filter((v) => Object.keys(v.in).length === 2);
same('targets are read as the shared vectors say', vectors.every(({ in: i, out }) => {
  const [granted, target] = [read(i.granted), read(i.target)];
  return out === (!granted || !target ? 'invalid' : inside(target, granted) ? 'permit' : 'out_of_scope');
}), `${vectors.length} vectors`);

/** Every other text that one slip makes: a sign left out, doubled, swapped with the next, or another one typed. */
const slips = (text) => {
  const all = new Set();
  [...text].forEach((sign, i) => {
    const [before, after] = [text.slice(0, i), text.slice(i + 1)];
    all.add(before + after).add(before + sign + sign + after);
    if (after) all.add(before + after[0] + sign + after.slice(1));
    for (const other of '0123456789./') all.add(before + other + after);
  });
  all.delete(text);
  return [...all];
};

// 1. A slip in the request, by how close the engagement is to what was meant.
const judged = (meant, engagement) => {
  const count = { all: 0, unread: 0, same: 0, fewer: 0, other: 0, refused: 0 };
  const [want, granted] = [read(meant), read(engagement)];
  for (const slip of slips(meant)) {
    const got = read(slip);
    count.all += 1;
    if (!got) count.unread += 1;
    else if (!inside(got, granted)) count.refused += 1;
    else if (`${got}` === `${want}`) count.same += 1;
    else if (inside(got, want)) count.fewer += 1;
    else count.other += 1;
  }
  return count;
};
for (const [meant, engagement] of [
  ['192.0.2.0/24', '192.0.2.0/24'], ['192.0.2.64/28', '192.0.2.0/24'], ['192.0.2.77', '192.0.2.0/24'], ['192.0.2.77', '192.0.2.64/28'],
]) {
  const c = judged(meant, engagement);
  const row = `| \`${meant}\` | \`${engagement}\` | ${c.all} | ${c.unread} | ${c.refused} | ${c.same} | ${c.fewer} | ${c.other} |`;
  both(`${meant} in ${engagement}`, row, row);
}
const [wide, close] = [judged('192.0.2.77', '192.0.2.0/24').other, judged('192.0.2.77', '192.0.2.64/28').other];
both('a closer engagement', `from ${wide} to ${close}`, `z ${wide} na ${close}`);

// 2. The same slips in the engagement itself: nothing stands behind it.
const agreed = read('192.0.2.0/24');
const granted = slips('192.0.2.0/24').map((slip) => [slip, read(slip)]).filter(([, r]) => r && !inside(r, agreed));
const wider = granted.filter(([, r]) => size(r) > size(agreed)).sort((a, b) => size(b[1]) - size(a[1]));
const alike = granted.filter(([, r]) => size(r) === size(agreed));
both('slips that grant a stranger', `${granted.length} of the ${slips('192.0.2.0/24').length} slips grant addresses`, `${granted.length} ze ${slips('192.0.2.0/24').length} překlepů povolí adresy`);
both('another network of the same size', `${alike.length} of them name another network of the same size`, `${alike.length} z nich uvádí jinou síť stejné velikosti`);
both('wider ones', `${granted.length - alike.length} are wider`, `${granted.length - alike.length} je širších`);
same('each is wider or of the same size', wider.length + alike.length === granted.length, `${wider.length} + ${alike.length}`);
both('the widest', `\`${wider[0][0]}\` grants ${grouped(size(wider[0][1]))} addresses`, `\`${wider[0][0]}\` povolí ${spaced(grouped(size(wider[0][1])))} adres`);

// 3. One text, two programs: a last byte with a leading zero, decimal for weapon and octal for the loose form.
const bytes = [1, 2, 3, 4, 5, 6, 7].flatMap((a) => [0, 1, 2, 3, 4, 5, 6, 7].map((b) => `0${a}${b}`));
const differ = bytes.filter((b) => read(`192.0.2.${b}`)[0] !== read('192.0.2.0')[0] + Number.parseInt(b, 8));
both('two readings', `all ${differ.length} such endings`, `všech ${differ.length} takových zakončení`);
same('every one of them differs', differ.length === bytes.length, `${differ.length} of ${bytes.length}`);
both('the example', `address 10 for weapon and 8 for the other`, `pro weapon adresa 10 a pro druhý program 8`);
same('10 and 8', read('192.0.2.010')[0] % 256 === 10 && Number.parseInt('010', 8) === 8, 'yes');

finish();
