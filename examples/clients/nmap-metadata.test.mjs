import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

test('the example starts only the standalone metadata reader with no arguments', () => {
  const example = new URL('./nmap-metadata.json', import.meta.url);
  const config = JSON.parse(readFileSync(example, 'utf8'));
  assert.deepEqual(config, {
    mcpServers: {
      'nmap-metadata': {
        command: '../nmap/mcp/target/release/nmap-metadata',
        args: []
      }
    }
  });
});
