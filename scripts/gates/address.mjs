// Tells every script and gate where the site is served, from its one configuration.
//
// Where the site is served, `base_url` of site/config.toml, which Zola builds with, and where the source is,
// `repository` of Cargo.toml. Every script, gate and test asks here, and a test of rules.rs refuses the
// site's address typed anywhere else.

import { join } from 'node:path';
import { sources } from './sources.mjs';

/** The address in a Zola configuration, with the slash that ends a folder. */
export function address(config) {
  const [, base] = /^base_url = "(https:\/\/[^"]+?)\/?"$/m.exec(config) ?? [];
  if (!base) throw new Error('site/config.toml names no base_url');
  return `${base}/`;
}

/** The owner and the name of the repository, `owner/name`, in a Cargo manifest. */
export function repository(manifest) {
  const [, name] = /^repository = "https:\/\/github\.com\/([\w.-]+\/[\w.-]+)"$/m.exec(manifest) ?? [];
  if (!name) throw new Error('Cargo.toml names no repository on GitHub');
  return name;
}

const { text } = sources(join(import.meta.dirname, '../..'));
export const SITE = address(text('site/config.toml'));
export const REPOSITORY = repository(text('Cargo.toml'));
