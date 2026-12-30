// Where the site is served: `base_url` of site/config.toml, which Zola builds with. Every script, gate
// and test of the site asks here, and a test of rules.rs refuses the address typed anywhere else.

import { join } from 'node:path';
import { sources } from './sources.mjs';

/** The address in a Zola configuration, with the slash that ends a folder. */
export function address(config) {
  const [, base] = /^base_url = "(https:\/\/[^"]+?)\/?"$/m.exec(config) ?? [];
  if (!base) throw new Error('site/config.toml names no base_url');
  return `${base}/`;
}

export const SITE = address(sources(join(import.meta.dirname, '../..')).text('site/config.toml'));
