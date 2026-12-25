// Fetches the released gateway-language list from Door43's catalog at release build time (#1119)
// and writes `<outPath>` (`{ schemaVersion: 1, gateways: [...] }`).
//
//   node scripts/release/fetch-gateways.mjs <outPath>
//
// Uses tC4's rule: one owner publishes released `stage=prod` tags for tN, tW, and tA in the same
// language (ignoring OBS repositories). `hasTwl` records whether `<lang>_twl` is also published.
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const DOOR43 = 'https://git.door43.org';
const SUBJECTS = [
  'TSV Translation Notes',
  'Translation Words',
  'Translation Academy',
  'TSV Translation Words Links',
];
const SCHEMA_VERSION = 1;

function isObsRepo(repoLower, subjectLower) {
  return (
    repoLower.includes('_obs-') ||
    repoLower.endsWith('_obs') ||
    subjectLower.startsWith('tsv obs') ||
    subjectLower.startsWith('obs ')
  );
}

function slotOf(entry, langLower) {
  const repoLower = String(entry.name ?? '').toLowerCase();
  const subjectLower = String(entry.subject ?? '').toLowerCase();
  if (isObsRepo(repoLower, subjectLower)) return null;
  const prefix = `${langLower}_`;
  if (!repoLower.startsWith(prefix)) return null;
  const suffix = repoLower.slice(prefix.length);
  if (suffix === 'tn') return 'tn';
  if (suffix === 'tw') return 'tw';
  if (suffix === 'ta') return 'ta';
  if (suffix === 'twl') return 'twl';
  return null;
}

function pickNewer(current, candidate) {
  if (!current) return candidate;
  if (candidate.released !== current.released) {
    return candidate.released > current.released ? candidate : current;
  }
  return candidate.tag > current.tag ? candidate : current;
}

/** Pure discovery over raw Door43 catalog search entries. */
export function discoverGateways(entries) {
  const byKey = new Map();
  for (const entry of entries ?? []) {
    if (entry?.ref_type !== 'tag' || String(entry?.stage ?? '').toLowerCase() !== 'prod') continue;
    const language = String(entry?.language ?? '').trim();
    const owner = String(entry?.owner ?? '').trim();
    const tag = String(entry?.branch_or_tag_name ?? '').trim();
    if (!language || !owner || !tag) continue;
    const langLower = language.toLowerCase();
    const slot = slotOf(entry, langLower);
    if (!slot) continue;
    const key = `${langLower}::${owner.toLowerCase()}`;
    let acc = byKey.get(key);
    if (!acc) {
      acc = { language, owner, tn: null, tw: null, ta: null, twl: null };
      byKey.set(key, acc);
    }
    const dirRaw = String(entry?.language_direction ?? '').toLowerCase();
    const candidate = {
      tag,
      released: String(entry?.released ?? ''),
      title: String(entry?.language_title ?? '').trim(),
      direction: dirRaw === 'rtl' ? 'rtl' : dirRaw === 'ltr' ? 'ltr' : null,
    };
    acc[slot] = pickNewer(acc[slot], candidate);
  }
  const gateways = [];
  for (const acc of byKey.values()) {
    if (!acc.tn || !acc.tw || !acc.ta) continue;
    const autonym = acc.tn.title || acc.tw.title || acc.ta.title || acc.language;
    const direction = acc.tn.direction || acc.tw.direction || acc.ta.direction || 'ltr';
    gateways.push({
      language: acc.language,
      owner: acc.owner,
      name: '',
      autonym,
      direction,
      hasTwl: Boolean(acc.twl),
      seenTn: acc.tn.tag,
      seenTw: acc.tw.tag,
      seenTa: acc.ta.tag,
    });
  }
  gateways.sort((a, b) => {
    const ka = `${a.language.toLowerCase()}::${a.owner.toLowerCase()}`;
    const kb = `${b.language.toLowerCase()}::${b.owner.toLowerCase()}`;
    return ka < kb ? -1 : ka > kb ? 1 : 0;
  });
  return gateways;
}

/** Fetches released gateway languages from `base` and writes `outPath` atomically. */
export async function fetchGateways(
  outPath,
  { base = DOOR43, tries = 4, wait = 5000, log = console.log } = {},
) {
  const url = new URL('/api/v1/catalog/search', base);
  for (const subject of SUBJECTS) {
    url.searchParams.append('subject', subject);
  }
  url.searchParams.set('stage', 'prod');
  let lastError = '';
  for (let attempt = 1; attempt <= tries; attempt++) {
    try {
      const response = await fetch(url);
      if (!response.ok) throw new Error(`HTTP ${response.status}`);
      const body = await response.json();
      if (!body?.ok || !Array.isArray(body?.data)) {
        throw new Error('catalog search returned an unexpected body');
      }
      const gateways = discoverGateways(body.data);
      if (gateways.length === 0) {
        throw new Error('catalog search discovered zero gateway languages');
      }
      const dir = path.dirname(outPath);
      fs.mkdirSync(dir, { recursive: true });
      const partial = `${outPath}.partial`;
      const payload = JSON.stringify({ schemaVersion: SCHEMA_VERSION, gateways }, null, 2) + '\n';
      fs.writeFileSync(partial, payload, 'utf8');
      fs.renameSync(partial, outPath);
      log(`wrote ${gateways.length} gateway languages to ${outPath}`);
      return gateways;
    } catch (error) {
      lastError = error.message;
      log(`${url}: try ${attempt} of ${tries} failed: ${lastError}`);
      if (attempt < tries) await new Promise((done) => setTimeout(done, wait * attempt));
    }
  }
  throw new Error(`fetch-gateways failed: ${lastError}`);
}

if (process.argv[1] && fs.realpathSync(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const outPath = process.argv[2];
  if (!outPath) {
    console.error('usage: node fetch-gateways.mjs <outPath>');
    process.exit(2);
  }
  await fetchGateways(outPath);
}
