// The constructed example of the application detection-engineering-lab, calculated again and compared with
// the paper: a lab result carried over to another mixture of work, a silent rule, and three ways to be misled.
// Usage: node docs/experiments/application-detection-engineering-lab/run.mjs [--write]
import { example } from '../calculated.shared.mjs';

const { same, both, finish } = example(import.meta.url, 'applications/detection-engineering-lab');
const cs = (t) => String(t).replace(/(\d),(?=\d{3})/g, '$1 ').replace(/(\d)\.(?=\d)/g, '$1,');
const count = (n) => String(n).replace(/\B(?=(\d{3})+$)/g, ',');
const percent = (v, digits = 1) => `${(v * 100).toFixed(digits)} %`;
/** The same phrase in both languages, with numbers written as each language writes them. */
const told = (label, en, own) => both(label, en, cs(own));

/** The share of alerts that are real. */
const real = (p, h, f) => (p * h) / (p * h + (1 - p) * f);
/** The largest rate that `n` silent independent steps leave possible, and the steps that exclude a rate. */
const ALPHA = 0.05;
const limit = (n) => 1 - ALPHA ** (1 / n);
const needed = (f) => Math.ceil(Math.log(ALPHA) / Math.log(1 - f));
const RARE = 1 / 10_000;

// 1. The broad rule in the lab and on the network.
const classes = [
  ['Typed by a developer', 'Napsal vývojář', 400, 0, 30],
  ['Started by the build system', 'Spustil sestavovací systém', 200, 10, 50],
  ['Started by a hook', 'Spustil háček', 100, 5, 15],
  ['Scheduled job', 'Naplánovaná úloha', 100, 1, 4],
];
const UNPLAYED = 1;
const hostile = 200;
const broad = { hits: 180, alarms: classes.reduce((sum, c) => sum + c[3], 0) };
const ordinary = classes.reduce((sum, c) => sum + c[2], 0);
const h = broad.hits / hostile;
for (const [en, own, steps, alarms, share] of classes) {
  const cells = `${steps} | ${alarms} | ${Math.round((alarms / steps) * 100)} % | ${share} %`;
  told(en, `| ${en} | ${cells} |`, `| ${own} | ${cells} |`);
}
told('the class nobody played', `unknown | ${UNPLAYED} % |`, `neznámá | ${UNPLAYED} % |`);
same('the shares make a whole', classes.reduce((sum, c) => sum + c[4], UNPLAYED) === 100, '100 %');
told('the lab', `recorded ${count(hostile + ordinary)} steps, ${hostile} hostile and ${ordinary} ordinary`,
  `zaznamenala ${count(hostile + ordinary)} kroků, ${hostile} nepřátelských a ${ordinary} běžných`);
told('the broad rule', `reports ${broad.hits} of the hostile ones and ${broad.alarms} of the ordinary ones, so *h* is ${h}`,
  `ohlásí ${broad.hits} nepřátelských a ${broad.alarms} běžných, takže *h* je ${h}`);
const inside = percent(broad.hits / (broad.hits + broad.alarms));
told('real alerts in the lab', `${inside} of its alerts are real`, `skutečných je ${inside} jeho poplachů`);
told('  the same in the abstract', `${inside} of the alerts of one rule`, `skutečných ${inside} poplachů jednoho pravidla`);
const pooled = broad.alarms / ordinary;
const low = classes.reduce((sum, [, , steps, alarms, share]) => sum + (alarms / steps) * (share / 100), 0);
const high = low + UNPLAYED / 100;
told('the weighted rate', `is ${percent(low, 2)} and not the ${percent(pooled, 0)}`, `poplachů ${percent(low, 2)}, ne ${percent(pooled, 0)}`);
told('with the class nobody played', `the rate is ${percent(high, 2)}.`, `je četnost ${percent(high, 2)}.`);
const outside = [high, low].map((f) => percent(real(RARE, h, f), 2));
told('real alerts on the network', `between ${outside[0]} and ${outside[1]} of the alerts`, `mezi ${outside[0]} a ${outside[1]} poplachů`);
told('  the same at the end', `at most ${outside[1]} outside`, `nejvýš u ${outside[1]}`);
told('  the same in the abstract', `network, at most ${outside[1]} are`, `síti nejvýš ${outside[1]}`);
told('false alerts of a day', `at least ${Math.round((1 - RARE) * low * 10_000)} false alerts for one`, `nejméně ${Math.round((1 - RARE) * low * 10_000)} planých poplachů na jedno`);
told('starts of a day', `${count(10_000)} starts brings`, `${count(10_000)} spuštěními`);
const everything = percent(hostile / (hostile + ordinary), 0);
told('a rule that reports everything', `right in ${everything} of its alerts`, `má u ${everything} poplachů`);

// 2. The narrow rule, which raised no false alarm.
const narrow = 100;
const own = narrow / hostile;
told('the narrow rule', `reports ${narrow} of the ${hostile} hostile steps and none of the ${ordinary}`, `ohlásí ${narrow} z ${hostile} nepřátelských kroků a žádný z ${ordinary}`);
told('its largest rate', `false alarm rate is ${percent(limit(ordinary), 2)}`, `poplachů je ${percent(limit(ordinary), 2)}`);
const assured = percent(real(RARE, own, limit(ordinary)));
told('what is guaranteed', `supports, at the level of 0.05, that at least ${assured} of the alerts are real`, `na hladině 0.05 dokládá, že skutečných je aspoň ${assured} poplachů`);
told('  the same in the abstract', `guarantees only that at least ${assured}`, `zaručuje jen to, že skutečných je aspoň ${assured}`);
const worst = percent(real(RARE, own, limit(ordinary) + UNPLAYED / 100));
told('  with the class nobody played', `the guarantee would fall to ${worst}`, `klesla by záruka na ${worst}`);
const steps = [1_000, 10_000, 100_000].map((one) => {
  const p = 1 / one;
  const most = (p * own) / (1 - p); // every second alert real
  const n = needed(most);
  const shown = `${Number((most * 100).toPrecision(1))} %`;
  const cells = `${shown} | ${count(n)} | ${percent(real(p, own, limit(ordinary)))}`;
  told(`one start in ${one}`, `| 1 in ${count(one)} | ${cells} |`, `| 1 z ${count(one)} | ${cells} |`);
  same('  that many exclude it, one fewer does not', limit(n) <= most && limit(n - 1) > most, count(n));
  return n;
});
told('quiet steps in the text', `needs ${count(steps[0])} quiet steps when one start in 1,000 is hostile and ${count(steps[1])} when`,
  `potřebuje úzké pravidlo ${count(steps[0])} tichých kroků, je-li nepřátelské jedno spuštění z 1,000, a ${count(steps[1])}, je-li`);
const still = count(Math.floor((steps[1] - ordinary) / 1000) * 1000);
told('what is still owed', `some ${still} further steps`, `zhruba ${still} krocích`);
const [scripts, times] = [40, 20];
same('  the repeated scripts are the ordinary steps', scripts * times === ordinary, ordinary);
told('repeated scripts', `${scripts} scripts that ran ${times} times each`, `${scripts} skriptů, z nichž každý běžel ${times}krát`);
told('independent observations', `there are ${scripts} independent observations and the limit rises to ${percent(limit(scripts))}`,
  `máme ${scripts} nezávislých pozorování a mez stoupne na ${percent(limit(scripts))}`);

// 3. Where the lab misleads or stays silent.
const pairs = { all: 40, reported: 36 };
told('the pairs', `reports ${pairs.reported} of ${pairs.all} hostile steps and ${pairs.reported} of ${pairs.all} ordinary`,
  `ohlásí ${pairs.reported} ze ${pairs.all} nepřátelských a ${pairs.reported} ze ${pairs.all} běžných`);
told('  how many of them', `Add ${pairs.all} pairs`, `Přidejme ${pairs.all} dvojic`);
same('the pairs are reported as often as the lab said', pairs.reported / pairs.all === h, h);
told('times as likely in the lab', `was ${Math.round(h / pooled)} times as likely`, `s ${Math.round(h / pooled)}krát větší`);
const [each, tried, rules] = [0.01, 100, 20];
const quiet = (1 - each) ** tried;
told('one rule stays silent', `each report ${percent(each, 0)} of ordinary steps, and each is tried on ${tried} independent`, `hlásí každé ${percent(each, 0)} běžných kroků a každé se zkouší na ${tried} nezávislých`);
told('  its chance', `with a chance of ${percent(quiet)}`, `s pravděpodobností ${percent(quiet)}`);
told('one of twenty stays silent', `almost certain: ${percent(1 - (1 - quiet) ** rules, 2)}`, `téměř jisté: ${percent(1 - (1 - quiet) ** rules, 2)}`);
const unseen = 50;
told('steps without an event', `Another ${unseen} hostile steps`, `Dalších ${unseen} nepřátelských kroků`);
told('  recall with and without them', `finds ${percent(h, 0)}, among all ${hostile + unseen} played ones ${percent(broad.hits / (hostile + unseen), 0)}`,
  `pravidlo ${percent(h, 0)}, mezi všemi ${hostile + unseen} zahranými ${percent(broad.hits / (hostile + unseen), 0)}`);

finish();
