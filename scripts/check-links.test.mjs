import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { test } from 'node:test';

import { anchors, checkFile, slug, targets } from './check-links.mjs';

test('anchors follow GitHub, repeated headings numbered, explicit ids kept', () => {
  assert.equal(slug('Quick start: two commands'), 'quick-start-two-commands');
  assert.equal(slug('Démarrage rapide'), 'démarrage-rapide');
  const found = anchors(
    '# Donka\n## Install\n## Install\n### `donka pull`\n<a id="top"></a>\n```\n# not a heading\n```\n',
  );
  assert.deepEqual([...found].sort(), ['donka', 'donka-pull', 'install', 'install-1', 'top']);
});

test('links come from inline links, references and HTML, not from code', () => {
  const text =
    '[a](docs/a.md) ![b](img.png "t") [c][r]\n[r]: <docs/c.md>\n<a href="x.md">x</a>\n`[no](no.md)`\n```\n[no](no.md)\n```\n';
  assert.deepEqual(targets(text), ['docs/a.md', 'img.png', 'docs/c.md', 'x.md']);
});

test('relative links must reach a file and a heading; outside links are left to the weekly run', () => {
  const root = mkdtempSync(path.join(tmpdir(), 'links-'));
  mkdirSync(path.join(root, 'docs'));
  writeFileSync(path.join(root, 'docs', 'guide.md'), '# Guide\n## Run it\n');
  writeFileSync(
    path.join(root, 'README.md'),
    [
      '[ok](docs/guide.md#run-it)',
      '[root](/docs/guide.md)',
      '[self](#readme)',
      '[gone](docs/missing.md)',
      '[bad anchor](docs/guide.md#nowhere)',
      '[web](https://example.com/x)',
      '# Readme',
    ].join('\n'),
  );
  assert.deepEqual(checkFile(root, 'README.md'), [
    'README.md: docs/missing.md does not exist',
    'README.md: docs/guide.md#nowhere has no such heading',
  ]);
});
