// The constructed organisation and the constructed pair of scans of services/external-attack-surface,
// calculated again and compared with the paper.
// Usage: node docs/experiments/service-external-attack-surface/run.mjs [--write]
import { example } from '../calculated.shared.mjs';

const { same, both, finish, text } = example(import.meta.url, 'services/external-attack-surface');
const cs = (text) => text.replace('.', ',');

// The truth, by kind of machine: how many there are, and how many of them each list holds.
const web = { all: 40, records: 30, scan: 36, both: 27 };
const other = { all: 20, records: 4, scan: 10, both: 2 };
const whole = Object.fromEntries(Object.keys(web).map((k) => [k, web[k] + other[k]]));

const joined = ([a, b, m]) => a + b - m;
/** The total for an assumed odds ratio; nothing without a match. */
const total = ([a, b, m], ratio = 1) => (m ? joined([a, b, m]) + (ratio * (a - m) * (b - m)) / m : null);
const lists = ({ records, scan, both: m }) => [records, scan, m];

const counts = lists(whole);
const [a, b, m] = counts;
const missed = whole.all - joined(counts);
const trueRatio = (m * missed) / ((a - m) * (b - m));
// An archive that was filled from the records, and six addresses that no scan of the ranges can meet.
const archive = [a, 30, 29];
const stray = 6;
const outside = [a + stray, b, m];

const row = (en, czech, three, ratio, truth) => {
  const got = total(three, ratio);
  const cell = got === null ? ['none', 'žádný'] : [got.toFixed(1), cs(got.toFixed(1))];
  both(en, `| ${en} | ${three.join(' | ')} | ${cell[0]} | ${truth} |`,
    `| ${czech} | ${three.join(' | ')} | ${cell[1]} | ${truth} |`);
};
row('Records and scan, independent', 'Záznamy a sken, nezávislé', counts, 1, whole.all);
row('The same, odds ratio 0.5', 'Tytéž, poměr šancí 0,5', counts, 0.5, whole.all);
row('The same, odds ratio 2', 'Tytéž, poměr šancí 2', counts, 2, whole.all);
row(`The same, true odds ratio ${trueRatio.toFixed(2)}`, `Tytéž, skutečný poměr šancí ${cs(trueRatio.toFixed(2))}`,
  counts, trueRatio, whole.all);
row('Web servers alone, independent', 'Jen webové servery, nezávislé', lists(web), 1, web.all);
row('Other machines alone, independent', 'Jen ostatní stroje, nezávislé', lists(other), 1, other.all);
row('Records and an archive made from them', 'Záznamy a archiv, který z nich vznikl', archive, 1, whole.all);
row('Records with six addresses outside the ranges, and scan', 'Záznamy s šesti adresami mimo rozsahy a sken',
  outside, 1, whole.all + stray);
row('Two short lists of other machines', 'Dva krátké seznamy ostatních strojů', [4, 5, 0], 1, other.all);

both('the organisation', `It has ${whole.all} addresses with a service: ${web.all} web servers and ${other.all} other`,
  `Má ${whole.all} adres, na kterých běží nějaká služba: ${web.all} webových serverů a ${other.all} jiných`);
both('the joined list', `the lists hold ${joined(counts)} addresses`, `Spojené seznamy mají ${joined(counts)} adres`);
same('about three are said to be missing', Math.round(total(counts) - joined(counts)) === 3, total(counts) - joined(counts));
same('nine are missing, eight of them no web server', missed === 9 && other.all - joined(lists(other)) === 8, missed);
same('a higher odds ratio only raises the total', total(counts, 0.5) < total(counts) && total(counts) < total(counts, 2)
  && total(counts, 2) < whole.all, 'ordered');
const share = (part, of) => `${Math.round((100 * part) / of)} %`;
const pair = joined(archive);
both('the archive looks complete', `the joined list of ${pair} looks complete`, `spojený seznam s ${pair} adresami vypadá úplný`);
same('nothing seems to be missing there', Math.round(total(archive) - pair) === 0, (total(archive) - pair).toFixed(2));
both('and is not', `It holds ${share(pair, whole.all)} of the truth`, `obsahuje ${share(pair, whole.all)} adres`);
both('in the conclusion', `a list with ${share(pair, whole.all)} of the addresses`, `který má ${share(pair, whole.all)} adres`);
same('the wrong set comes nearer to the truth', Math.abs(total(outside) - whole.all) < Math.abs(total(counts) - whole.all),
  total(outside).toFixed(1));

// Two scans of the same ports. A port is what each scan saw of it, and each pair stands so many times.
const seen = [
  ['open', 'open', 21, '| open | open | nothing |', '| otevřený | otevřený | nic |'],
  ['open', 'closed', 2, '| open | replied, not open | closed |', '| otevřený | odpověděl, není otevřený | zavřel se |'],
  ['open', 'silent', 5, '| open | no answer | unanswered |', '| otevřený | bez odpovědi | bez odpovědi |'],
  ['closed', 'open', 1, '| replied, not open | open | opened |', '| odpověděl, nebyl otevřený | otevřený | otevřel se |'],
  ['silent', 'open', 3, '| no answer | open | unanswered |', '| bez odpovědi | otevřený | bez odpovědi |'],
];
const ports = seen.flatMap(([before, after, times]) => Array.from({ length: times }, () => ({ before, after })));
const opened = ports.filter((p) => p.before !== 'open' && p.after === 'open');
const closed = ports.filter((p) => p.before === 'open' && p.after !== 'open');
const unanswered = [...opened, ...closed].filter((p) => p.before === 'silent' || p.after === 'silent');
const told = (list) => list.filter((p) => !unanswered.includes(p));
for (const [before, after, times, en, czech] of seen) {
  const verdict = en.split(' | ').at(-1).replace(' |', '');
  const one = { before, after };
  const rule = before === after ? 'nothing' : Object.values(one).includes('silent') ? 'unanswered' : after === 'open' ? 'opened' : 'closed';
  same(`${before}, then ${after}`, rule === verdict, rule);
  // The row holds the words of the report in between; the count stands at its end.
  const line = (start) => new RegExp(`^${start.replace(/[|]/g, '\\|')} [^|]+ \\| ${times} \\|$`, 'm');
  same(`its row, ${times}`, line(en).test(text) && line(czech).test(text), times);
}
const open = (scan) => ports.filter((p) => p[scan] === 'open').length;
both('open in each scan', `${open('before')} ports were open the first time and ${open('after')} the second`,
  `napoprvé otevřených ${open('before')} portů a podruhé ${open('after')}`);
same('a plain difference: seven closed, four opened', closed.length === 7 && opened.length === 4, [closed.length, opened.length]);
same('two closed, one opened, eight unanswered', told(closed).length === 2 && told(opened).length === 1
  && unanswered.length === 8, [told(closed).length, told(opened).length, unanswered.length]);
same('five repairs that nobody saw', closed.length - told(closed).length === 5, 5);
same('none lost: eleven', told(closed).length + told(opened).length + unanswered.length === 11, 11);

finish();
