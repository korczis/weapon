// A gate small enough for a class: sixteen addresses, one excluded, one rate. Eight faults are planted in
// it one at a time, and four sets of tests are asked which of them they notice.

const [FIRST, LAST, EXCLUDED, RATE] = [4, 11, 7, 100];
const lower = (r) => r.from >= FIRST;
const upper = (r) => r.to <= LAST;
const apart = (r) => EXCLUDED < r.from || EXCLUDED > r.to;
const slow = (r) => r.rate <= RATE;
// Every condition is asked for every request, so a single request runs every line of the gate.
const gate = (...conditions) => (r) => conditions.map((c) => c(r)).every(Boolean);

export const correct = gate(lower, upper, apart, slow);
export const faults = {
  'lower end not asked': gate(upper, apart, slow),
  'upper end not asked': gate(lower, apart, slow),
  'upper end one too far': gate(lower, (r) => r.to <= LAST + 1, apart, slow),
  'exclusion not asked': gate(lower, upper, slow),
  'exclusion asked at the ends only': gate(lower, upper, (r) => r.from !== EXCLUDED && r.to !== EXCLUDED, slow),
  'rate not asked': gate(lower, upper, apart),
  'rate below the limit only': gate(lower, upper, apart, (r) => r.rate < RATE),
  'exclusion asked before the ends': gate(apart, lower, upper, slow),
};

/** Every request over the sixteen addresses at three rates, with the answer that the rule gives. */
export const all = [];
for (let from = 0; from < 16; from += 1) {
  for (let to = from; to < 16; to += 1) {
    for (const rate of [RATE - 1, RATE, RATE + 1]) {
      const inside = Array.from({ length: to - from + 1 }, (_, i) => from + i)
        .every((a) => a >= FIRST && a <= LAST && a !== EXCLUDED);
      all.push([{ from, to, rate }, inside && rate <= RATE]);
    }
  }
}

const ask = (from, to, rate, answer) => [{ from, to, rate }, answer];
export const sets = {
  far: [ask(0, 1, 50, false), ask(13, 14, 50, false), ask(0, 15, 50, false)],
  refuse: all.filter(([r]) => r.rate === RATE).map(([r]) => [r, false]),
  edges: [ask(4, 6, 100, true), ask(8, 11, 100, true), ask(3, 6, 50, false), ask(8, 12, 50, false),
    ask(6, 8, 50, false), ask(8, 11, 101, false)],
  all,
};

export const passes = (own, tests) => tests.every(([r, answer]) => own(r) === answer);
export const noticed = (tests) => Object.values(faults).filter((own) => !passes(own, tests)).length;
