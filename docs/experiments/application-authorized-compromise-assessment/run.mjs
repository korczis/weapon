// The constructed developer host of applications/authorized-compromise-assessment: what five sources could
// have shown of an intrusion, by its age, and what an empty search leaves. Compared with the paper.
// Usage: node docs/experiments/application-authorized-compromise-assessment/run.mjs [--write]
import { example } from '../calculated.shared.mjs';

const { same, both, finish } = example(import.meta.url, 'applications/authorized-compromise-assessment');
const comma = (text) => text.replaceAll('.', ',');
const one = (share) => (100 * share).toFixed(1);
const cent = (share) => `${one(share)} %`;
const whole = (share) => `${Math.round(100 * share)} %`;

// How old an intrusion a source still shows, how likely it does, and whether the examined host answers for it.
const sources = {
  process: { days: 14, chance: 0.6, host: true },
  proxy: { days: 90, chance: 0.5, host: false },
  login: { days: 365, chance: 0.2, host: false },
  files: { days: Infinity, chance: 0.3, host: true },
  recipes: { days: 90, chance: 0.1, host: true },
};
const ages = [{ days: 14, share: 0.3 }, { days: 90, share: 0.4 }, { days: 365, share: 0.3 }];

for (const [key, en, cs] of [
  ['process', 'Process log on the host', 'Log procesů na stroji'],
  ['proxy', 'Proxy and name server logs', 'Logy proxy a jmenného serveru'],
  ['login', 'Sign-ins at company services', 'Přihlášení k firemním službám'],
  ['files', 'Files and autostart on the disk', 'Soubory a automatické spouštění na disku'],
  ['recipes', 'Recipes and scripts against a kept list', 'Recepty a skripty proti uloženému soupisu'],
]) {
  const { days, chance, host } = sources[key];
  const [window, okno] = days === Infinity ? ['any age', 'jakékoli stáří'] : [`${days} days`, `${days} dní`];
  both(en, `| ${en} | ${window} | ${whole(chance)} | ${host ? 'host' : 'elsewhere'} |`,
    `| ${cs} | ${okno} | ${whole(chance)} | ${host ? 'stroj' : 'jinde'} |`);
}

/** The chance that at least one shows it: when they fail independently, and the bounds for any dependence. */
const independent = (list) => 1 - list.reduce((all, { chance }) => all * (1 - chance), 1);
const least = (list) => Math.max(0, ...list.map(({ chance }) => chance));
const most = (list) => Math.min(1, list.reduce((sum, { chance }) => sum + chance, 0));
const lies = (list) => independent(list.filter(({ host }) => !host));

const reach = (from, days) => Object.values(from).filter((s) => s.days >= days);
const search = (from, chance) => ages.reduce((sum, { days, share }) => sum + share * chance(reach(from, days)), 0);
const kinds = [independent, least, most, lies];
const row = (chances) => chances.map(cent).join(' | ');
const labels = [['up to 14 days', 'do 14 dní'], ['15 to 90 days', '15 až 90 dní'], ['91 to 365 days', '91 až 365 dní']];
ages.forEach(({ days, share }, i) => {
  const list = reach(sources, days);
  const cells = `${whole(share)} | ${list.length} | ${row(kinds.map((kind) => kind(list)))}`;
  both(labels[i][0], `| ${labels[i][0]} | ${cells} |`, `| ${labels[i][1]} | ${comma(cells)} |`);
  same('the bounds hold the independent case', least(list) <= independent(list) && independent(list) <= most(list), i);
});
const [d, low, high, off] = kinds.map((kind) => search(sources, kind));
both('whole period', `| whole period | 100 % | | ${row([d, low, high, off])} |`, `| celé období | 100 % | | ${comma(row([d, low, high, off]))} |`);
const naive = independent(Object.values(sources));

both('the period', `covers the last ${365} days`, `na posledních ${365} dní`);
both('the shares', `at most ${14} days old with probability 30 %, 15 to 90 days with 40 % and older with 30 %`,
  `nejvýš ${14} dní starý s pravděpodobností 30 %, 15 až 90 dní se 40 % a starší s 30 %`);
both('windows ignored', `without asking about windows gets ${cent(naive)}`, `na okna se nezeptá, dostane ${comma(cent(naive))}`);
both('the oldest class', `the chance falls to ${cent(independent(reach(sources, 365)))}`, `klesne na ${comma(cent(independent(reach(sources, 365))))}`);
both('the whole search', `the whole search finds ${cent(d)}`, `najde celé hledání ${comma(cent(d))} průniků`);
both('any dependence', `between ${one(low)} and ${cent(high)}`, `${comma(one(low))} až ${comma(cent(high))}`);
both('a host that lies', `two remain, and the search finds ${cent(off)}`, `zbývají dva a hledání najde ${comma(cent(off))}`);
both('in the abstract', `looks ${cent(naive)} sure on paper finds ${cent(d)} of the intrusions`, `vypadá na ${comma(cent(naive))}, najde ${comma(cent(d))} průniků`);

// Two improvements: a longer window elsewhere, or a better look at the disk.
const kept = { ...sources, process: { days: 365, chance: 0.6, host: false } };
const better = { ...sources, files: { ...sources.files, chance: 0.6 } };
both('the log kept for a year elsewhere', `The search would find ${cent(search(kept, independent))}`, `Hledání by našlo ${comma(cent(search(kept, independent)))}`);
both('a better look at the disk', `from 30 to 60 %, gives ${cent(search(better, independent))}`, `ze 30 na 60 % dá ${comma(cent(search(better, independent)))}`);
same('no gain is left when the host lies', search(better, lies) === off && search(kept, lies) > off, cent(search(kept, lies)));

// What is left after nothing was found, and after one sign that nobody has checked.
const empty = (before, chance) => (before * (1 - chance)) / (1 - before * chance);
const falseSign = 1 / 20;
const sign = (before) => (before * d) / (before * d + (1 - before) * falseSign);
for (const before of [0.01, 0.1, 0.3, 0.5]) {
  const cells = [...[naive, d, low, off, 0].map((chance) => empty(before, chance)), sign(before)].map(one).join(' | ');
  both(`starting from ${whole(before)}`, `| ${Math.round(100 * before)} | ${cells} |`, `| ${Math.round(100 * before)} | ${comma(cells)} |`);
}
const left = (chance) => empty(0.3, chance);
both('the naive answer', `The naive calculation leaves ${cent(left(naive))}`, `Naivní výpočet nechá ${comma(cent(left(naive)))}`);
both('with windows', `With windows it is ${cent(left(d))}`, `S okny vyjde ${comma(cent(left(d)))}`);
both('failing together', `If the sources fail together, ${cent(left(low))}`, `Selžou-li zdroje společně, ${comma(cent(left(low)))}`);
both('in the abstract, what is left', `leaves between ${one(left(d))} and ${cent(left(low))}`, `zbývá ${comma(one(left(d)))} až ${comma(cent(left(low)))}`);
both('a rare case and its sign', `Starting from 1 %, such an unverified sign raises the probability to ${cent(sign(0.01))}`,
  `Z výchozího 1 % zvedne taková neověřená stopa pravděpodobnost na ${comma(cent(sign(0.01)))}`);
both('a likely case and its sign', `Starting from 30 % it is ${cent(sign(0.3))}`, `Z výchozích 30 % je to ${comma(cent(sign(0.3)))}`);
same('without a source nothing changes', [0.01, 0.3].every((before) => empty(before, 0) === before), 'equal');

// A segment: some hosts are picked at random and examined.
const hosts = 12;
const bad = 2;
const choose = (n, k) => (k > n || k < 0 ? 0 : Array.from({ length: k }, (_, i) => (n - i) / (i + 1)).reduce((a, b) => a * b, 1));
const found = (examined, chance) => Array.from({ length: bad + 1 }, (_, k) => (choose(bad, k) * choose(hosts - bad, examined - k)) / choose(hosts, examined)
  * (1 - (1 - chance) ** k)).reduce((a, b) => a + b, 0);
for (const examined of [1, 4, 8, hosts]) {
  const cells = `${examined} | ${cent(found(examined, 1))} | ${cent(found(examined, d))}`;
  both(`${examined} of ${hosts} hosts`, `| ${cells} |`, `| ${comma(cells)} |`);
}
both('the segment', `Let it have ${hosts} hosts`, `Ať má ${hosts} strojů`);
both('one host', `shows a compromised host in ${cent(d)} of cases`, `kompromitovaný stroj ukáže v ${comma(cent(d))} případů`);
same('four clean hosts, two cases of five', 1 - found(4, 1) > 2 / 5, cent(1 - found(4, 1)));
both('all examined and nothing found', `still leaves ${cent(1 - found(hosts, d))}`, `pořád se v ${comma(cent(1 - found(hosts, d)))} případů`);

finish();
