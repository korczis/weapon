// The constructed example of the topic workspace-attack-surface, calculated again and compared with the paper:
// what somebody who runs code on one laptop can reach through eight invented recipes, what is left after one
// recipe asks for something that the laptop does not hold, and the smallest sets that close production.
// Usage: node docs/experiments/topic-workspace-attack-surface/run.mjs [--write]
import { example } from '../calculated.shared.mjs';

const { same, both, finish } = example(import.meta.url, 'topics/workspace-attack-surface');

/** Who stands at the first place can run the recipe and then stands at the second one too. */
const RECIPES = {
  'db-migrate': ['laptop', 'staging database'],
  'ssh-bastion': ['laptop', 'bastion'],
  'deploy-prod': ['laptop', 'production cluster'],
  'rotate-keys': ['bastion', 'key store'],
  'restore-dump': ['bastion', 'backups'],
  'render-config': ['key store', 'production cluster'],
  'nightly-copy': ['backups', 'staging database'],
  'psql-prod': ['production cluster', 'production database'],
};
const NAMES = Object.keys(RECIPES);
const PRODUCTION = ['production cluster', 'production database'];

function reached(closed = []) {
  const held = new Set(['laptop']);
  for (let before = 0; before !== held.size;) {
    before = held.size;
    for (const name of NAMES) {
      const [from, to] = RECIPES[name];
      if (!closed.includes(name) && held.has(from)) held.add(to);
    }
  }
  held.delete('laptop');
  return held;
}
const open = (closed) => PRODUCTION.filter((place) => reached(closed).has(place)).length;

const row = (en, cs, closed) => {
  const left = reached(closed);
  const [cluster, base] = PRODUCTION.map((place) => left.has(place));
  const say = (yes, no) => `${left.size} | ${cluster ? yes : no} | ${base ? yes : no}`;
  both(en, `| ${en} | ${say('yes', 'no')} |`, `| ${cs} | ${say('ano', 'ne')} |`);
};
row('none', 'žádný', []);
for (const name of ['deploy-prod', 'psql-prod', 'ssh-bastion']) row(`\`${name}\``, `\`${name}\``, [name]);
row('`deploy-prod` and `psql-prod`', '`deploy-prod` a `psql-prod`', ['deploy-prod', 'psql-prod']);
row('`deploy-prod` and `ssh-bastion`', '`deploy-prod` a `ssh-bastion`', ['deploy-prod', 'ssh-bastion']);

same('no single recipe closes production', NAMES.every((name) => open([name]) > 0), NAMES.length);
const pairs = NAMES.flatMap((a, i) => NAMES.slice(i + 1).map((b) => [a, b]));
const closing = pairs.filter((pair) => open(pair) === 0).map((pair) => pair.join(' + '));
const wanted = ['ssh-bastion + deploy-prod', 'deploy-prod + rotate-keys', 'deploy-prod + render-config'];
same('three pairs close it', closing.join() === wanted.join(), closing);
both('the pairs', `Of the ${pairs.length} pairs, three close production`, `Z ${pairs.length} dvojic zavřou produkci tři`);
finish();
