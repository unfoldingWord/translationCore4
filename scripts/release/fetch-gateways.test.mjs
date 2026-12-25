import assert from 'node:assert/strict';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import { test } from 'node:test';
import { discoverGateways, fetchGateways } from './fetch-gateways.mjs';

function entry({
  owner,
  name,
  language,
  subject,
  tag = 'v1',
  stage = 'prod',
  refType = 'tag',
  released = '2026-08-01T00:00:00Z',
  title = '',
  direction = 'ltr',
}) {
  return {
    owner,
    name,
    language,
    subject,
    branch_or_tag_name: tag,
    stage,
    ref_type: refType,
    released,
    language_title: title,
    language_direction: direction,
  };
}

test('discoverGateways keeps only owners with released prod tN, tW, and tA', () => {
  const items = [
    // Complete new RTL gateway without tWL.
    entry({ owner: 'NewRtl', name: 'fa-test_tn', language: 'fa-test', subject: 'TSV Translation Notes', tag: 'v1', released: '2025-01-01T00:00:00Z', title: 'فارسی تست', direction: 'rtl' }),
    entry({ owner: 'NewRtl', name: 'fa-test_tn', language: 'fa-test', subject: 'TSV Translation Notes', tag: 'v2', released: '2026-01-01T00:00:00Z', title: 'فارسی تست', direction: 'rtl' }),
    entry({ owner: 'NewRtl', name: 'fa-test_tw', language: 'fa-test', subject: 'Translation Words', tag: 'v3', title: 'فارسی تست', direction: 'rtl' }),
    entry({ owner: 'NewRtl', name: 'fa-test_ta', language: 'fa-test', subject: 'Translation Academy', tag: 'v4', title: 'فارسی تست', direction: 'rtl' }),
    // Complete gateway with tWL.
    entry({ owner: 'FullOrg', name: 'pt-br_tn', language: 'pt-br', subject: 'TSV Translation Notes', tag: 'v10', title: 'Português' }),
    entry({ owner: 'FullOrg', name: 'pt-br_tw', language: 'pt-br', subject: 'Translation Words', tag: 'v11', title: 'Português' }),
    entry({ owner: 'FullOrg', name: 'pt-br_ta', language: 'pt-br', subject: 'Translation Academy', tag: 'v12', title: 'Português' }),
    entry({ owner: 'FullOrg', name: 'pt-br_twl', language: 'pt-br', subject: 'TSV Translation Words Links', tag: 'v13', title: 'Português' }),
    // Missing tA.
    entry({ owner: 'NoTa', name: 'zz_tn', language: 'zz', subject: 'TSV Translation Notes' }),
    entry({ owner: 'NoTa', name: 'zz_tw', language: 'zz', subject: 'Translation Words' }),
    // Non-prod / branch tA does not complete a gateway.
    entry({ owner: 'PreprodTa', name: 'yy_tn', language: 'yy', subject: 'TSV Translation Notes' }),
    entry({ owner: 'PreprodTa', name: 'yy_tw', language: 'yy', subject: 'Translation Words' }),
    entry({ owner: 'PreprodTa', name: 'yy_ta', language: 'yy', subject: 'Translation Academy', stage: 'preprod' }),
    entry({ owner: 'BranchTa', name: 'ww_tn', language: 'ww', subject: 'TSV Translation Notes' }),
    entry({ owner: 'BranchTa', name: 'ww_tw', language: 'ww', subject: 'Translation Words' }),
    entry({ owner: 'BranchTa', name: 'ww_ta', language: 'ww', subject: 'Translation Academy', refType: 'branch' }),
    // OBS repos do not count as Bible tN.
    entry({ owner: 'ObsOnly', name: 'xx_obs-tn', language: 'xx', subject: 'TSV OBS Translation Notes' }),
    entry({ owner: 'ObsOnly', name: 'xx_tw', language: 'xx', subject: 'Translation Words' }),
    entry({ owner: 'ObsOnly', name: 'xx_ta', language: 'xx', subject: 'Translation Academy' }),
    // Non-canonical repo name matching by subject alone must not count.
    entry({ owner: 'AltRepo', name: 'qq_tn-alt', language: 'qq', subject: 'TSV Translation Notes' }),
    entry({ owner: 'AltRepo', name: 'qq_tw', language: 'qq', subject: 'Translation Words' }),
    entry({ owner: 'AltRepo', name: 'qq_ta', language: 'qq', subject: 'Translation Academy' }),
  ];

  const found = discoverGateways(items);
  assert.deepEqual(found, [
    {
      language: 'fa-test',
      owner: 'NewRtl',
      name: '',
      autonym: 'فارسی تست',
      direction: 'rtl',
      hasTwl: false,
      seenTn: 'v2',
      seenTw: 'v3',
      seenTa: 'v4',
    },
    {
      language: 'pt-br',
      owner: 'FullOrg',
      name: '',
      autonym: 'Português',
      direction: 'ltr',
      hasTwl: true,
      seenTn: 'v10',
      seenTw: 'v11',
      seenTa: 'v12',
    },
  ]);
});

test('fetchGateways queries local catalog and writes gateways.json atomically', async () => {
  const seen = [];
  const server = http.createServer((req, res) => {
    seen.push(req.url);
    res.writeHead(200, { 'Content-Type': 'application/json' });
    res.end(JSON.stringify({
      ok: true,
      data: [
        entry({ owner: 'BuildOrg', name: 'sw_tn', language: 'sw', subject: 'TSV Translation Notes', tag: 'v5', title: 'Kiswahili' }),
        entry({ owner: 'BuildOrg', name: 'sw_tw', language: 'sw', subject: 'Translation Words', tag: 'v6', title: 'Kiswahili' }),
        entry({ owner: 'BuildOrg', name: 'sw_ta', language: 'sw', subject: 'Translation Academy', tag: 'v7', title: 'Kiswahili' }),
        entry({ owner: 'BuildOrg', name: 'sw_twl', language: 'sw', subject: 'TSV Translation Words Links', tag: 'v8', title: 'Kiswahili' }),
      ],
    }));
  });
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'tc4-fetch-gw-'));
  const out = path.join(dir, 'gateways.json');
  try {
    const port = server.address().port;
    const gateways = await fetchGateways(out, { base: `http://127.0.0.1:${port}`, tries: 1, wait: 1, log: () => {} });
    assert.equal(gateways.length, 1);
    assert.equal(seen.length, 1);
    const parsed = new URL(seen[0], 'http://127.0.0.1');
    assert.equal(parsed.pathname, '/api/v1/catalog/search');
    assert.equal(parsed.searchParams.get('stage'), 'prod');
    assert.ok(parsed.searchParams.getAll('subject').includes('TSV Translation Notes'));
    assert.ok(parsed.searchParams.getAll('subject').includes('Translation Words'));
    assert.ok(parsed.searchParams.getAll('subject').includes('Translation Academy'));
    const disk = JSON.parse(fs.readFileSync(out, 'utf8'));
    assert.equal(disk.schemaVersion, 1);
    assert.equal(disk.gateways[0].language, 'sw');
    assert.equal(disk.gateways[0].autonym, 'Kiswahili');
    assert.equal(disk.gateways[0].hasTwl, true);
    assert.equal(fs.existsSync(`${out}.partial`), false);
  } finally {
    server.close();
    fs.rmSync(dir, { recursive: true, force: true });
  }
});
