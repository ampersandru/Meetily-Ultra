import { expect, test } from 'bun:test';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';

test('platform overrides retain the Cohere helper because Tauri replaces resource arrays', () => {
  for (const name of ['tauri.conf.json', 'tauri.windows.conf.json', 'tauri.macos.conf.json']) {
    const config = JSON.parse(readFileSync(resolve(import.meta.dir, '../src-tauri', name), 'utf8'));
    expect(config.bundle.resources).toContain('cohere-helper/*');
  }
});
