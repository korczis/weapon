// Asks from outside whether the domain leads to GitHub Pages, its certificate is valid, every plain
// page leads to https and a real browser never asks without encryption.
//
// The domain of the site, asked from outside: where DNS leads, who holds the certificate, and that nobody
// reads the site unencrypted. The check of production runs it on every deploy, before the browser suite,
// and .github/workflows/domain.yml every day.
//
//   node scripts/gates/domain.mjs     exit 0 all of it holds, 1 refused
//
// Refused:
//   - an address of the domain that is not one GitHub Pages answers at, and one of Pages that is missing.
//     The list is what the owner's own `github.io` name resolves to, so nothing is typed here. A proxy
//     before Pages is refused by the same line: GitHub could not renew the certificate through it;
//   - a `www` that does not lead to Pages, or whose page does not lead to the domain;
//   - a page over http:// that does not lead to the same page over https://;
//   - a certificate that is not trusted, names another host or ends within DAYS;
//   - a browser that would ask over http:// first. Pages lets nobody set a header, so HSTS rests on the list
//     inside the browsers, which holds the whole of `.dev`. Google Chrome is asked whether it does: the
//     Chromium of the browser suite is built without the list and would say no for every domain.

import { Resolver } from 'node:dns/promises';
import { connect } from 'node:tls';
import { REPOSITORY, SITE } from './address.mjs';

/** Let's Encrypt gives 90 days and GitHub renews in the last month, so fewer means that a renewal failed. */
const DAYS = 14;
const DAY = 86400000;

const words = (all) => all.join(', ') || 'nothing';

/** The answers of the network. A test puts others in. */
export const world = {
  /** Every address of a name in one family; none when it has none. */
  names: async (host, family, resolver = new Resolver({ timeout: 5000, tries: 3 })) => {
    try {
      return (await resolver[family === 'CNAME' ? 'resolveCname' : `resolve${family}`](host)).sort();
    } catch (e) {
      if (['ENODATA', 'ENOTFOUND'].includes(e.code)) return [];
      throw e;
    }
  },
  /** Where a page sends the reader, without going there. */
  leads: async (url) => {
    const { status, headers } = await fetch(url, { redirect: 'manual', signal: AbortSignal.timeout(20000) });
    return `${status} ${headers.get('location') ?? ''}`.trim();
  },
  /** The last day of the certificate; an error when it is not trusted or names another host. */
  ends: (host, options = {}) => new Promise((done, failed) => {
    const socket = connect({ host, port: 443, servername: host, timeout: 20000, ...options }, () => {
      done(new Date(socket.getPeerCertificate().valid_to));
      socket.end();
    });
    socket.on('error', failed);
    socket.on('timeout', () => socket.destroy(new Error('no answer')));
  }),
  /** Why a browser went to https:// by itself: `HSTS`, another reason, or `asked over http`. */
  upgraded: async (url, start) => {
    const browser = await start();
    try {
      const page = await browser.newPage();
      const first = page.waitForResponse((r) => r.url() === url);
      // The page itself is judged by the suite.
      page.goto(url).catch(() => {});
      return (await (await first).headerValue('non-authoritative-reason')) ?? 'asked over http';
    } finally {
      await browser.close();
    }
  },
};

/** What is wrong with the domain, each with what was found. */
export async function faults(ask, start, { site = SITE, repository = REPOSITORY, now = Date.now() } = {}) {
  const { host } = new URL(site);
  const pages = `${repository.split('/')[0]}.github.io`;
  const out = [];
  const hold = async (what, work) => {
    try {
      const why = await work();
      if (why) out.push(`${what}: ${why}`);
    } catch (e) {
      out.push(`${what}: ${e.cause?.code ?? e.code ?? e.message}`);
    }
  };
  const same = (found, wanted) => (`${found}` === `${wanted}` ? '' : `found ${words([found].flat())}, wanted ${words([wanted].flat())}`);
  for (const [family, record] of [['4', 'A'], ['6', 'AAAA']]) {
    await hold(`${record} of ${host}`, async () => {
      const wanted = await ask.names(pages, family);
      return wanted.length ? same(await ask.names(host, family), wanted) : `${pages} has no address to compare with`;
    });
  }
  await hold(`CNAME of www.${host}`, async () => same(await ask.names(`www.${host}`, 'CNAME'), [pages]));
  // A path and a query show that the page is kept, not only the host.
  const path = 'cs/?q=1';
  for (const from of [`http://${host}/`, `http://www.${host}/`, `https://www.${host}/`]) {
    await hold(from, async () => {
      const told = await ask.leads(from + path);
      // From http://www. Pages may lead over https://www., which leads on.
      const ways = [`301 https://${host}/${path}`, ...(from === `http://www.${host}/` ? [`301 https://www.${host}/${path}`] : [])];
      return ways.includes(told) ? '' : `answers ${told}, wanted ${ways[0]}`;
    });
  }
  for (const name of [host, `www.${host}`]) {
    await hold(`certificate of ${name}`, async () => {
      const days = Math.floor((await ask.ends(name) - now) / DAY);
      return days < DAYS ? `ends in ${days} days, and it should have been renewed` : '';
    });
  }
  await hold(`HSTS of ${host}`, async () => same(await ask.upgraded(`http://${host}/`, start), 'HSTS'));
  return out;
}

export async function main(ask = world, start = undefined, { looks = 5, pause = 15, ...facts } = {}) {
  for (let look = 1; ; look += 1) {
    const all = await faults(ask, start, facts);
    if (!all.length) {
      console.log('domain: OK, DNS, the certificate, the redirects and HSTS hold');
      return 0;
    }
    // A name server and a page may answer late once; what is wrong stays wrong.
    if (look >= looks) {
      for (const one of all) console.error(`domain: refused, ${one}`);
      return 1;
    }
    await new Promise((done) => { setTimeout(done, pause * 1000); });
  }
}

/** Google Chrome of the machine; without one the gate refuses. It is loaded here, because no other gate needs it. */
export async function browser(load = (name) => import(name)) {
  return (await load('playwright-core')).chromium.launch({ channel: 'chrome' });
}

if (process.argv[1]?.endsWith('/domain.mjs')) process.exitCode = await main(world, browser);
