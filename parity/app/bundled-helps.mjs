// The bundled English releases a scenario lacks, sideloaded as Titus slices (#1103).
//
// A project made or imported in the app is pinned to the releases the installer ships
// (`tc_resources::suite`, `bundle/en/`), which an installed app holds from its first launch. The
// parity scenarios hold tC4's copies under the v91 identities, which were the bundled pins until
// v92 (#1105). A journey that makes or imports a project and then reads its sources or helps
// passes `editState: sideloadBundledHelps`: each bundled release the v91 scenario stood in for
// (ULT, UST, tN, TWL, tW, tA) is added as a sideloaded burrito under its bundled pin, as the
// scenario's own sideloads are, with the real v92 bytes: the export's own `metadata.json`
// unedited, the Titus files, the tW articles the Titus links name and the tA articles the Titus
// notes cite. An install covers the books whose files it holds, so each covers Titus alone, as
// the v91 sideloads did. The scenario's own files are left as they are.
import fs from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { REPO } from './env-rust.mjs';

const BOOK = 'TIT';
const REPOS = ['en_ult', 'en_ust', 'en_tn', 'en_twl', 'en_tw', 'en_ta'];
const SIDELOADED = ['repos', '_local_', '_sideloaded_'];
const RECORDS = ['client_settings', 'uw-tc4.json'];

/** fflate, resolved when called: CI's node job installs nothing, and the files must still load
 * there. It sits beside Playwright: in this checkout's tc4-baseline, or next to
 * PLAYWRIGHT_MODULE. */
function fflate() {
  const modules = process.env.PLAYWRIGHT_MODULE
    ? path.dirname(process.env.PLAYWRIGHT_MODULE)
    : path.join(REPO, 'parity', 'tc4-baseline', 'node_modules');
  return createRequire(import.meta.url)(path.join(modules, 'fflate'));
}

/** The one export of `repo` in bundle/en (`<repo>_<version>.sb.zip`), unpacked, with its
 * version. */
function bundled(repo, unzip) {
  const dir = path.join(REPO, 'bundle', 'en');
  const names = fs.readdirSync(dir).filter((name) => name.startsWith(`${repo}_`) && name.endsWith('.sb.zip'));
  if (names.length !== 1) throw new Error(`bundle/en holds ${names.length} exports of ${repo}: ${names.join(', ')}`);
  const version = names[0].slice(repo.length + 1, -'.sb.zip'.length);
  const entries = unzip(fs.readFileSync(path.join(dir, names[0])));
  const files = {};
  for (const [name, bytes] of Object.entries(entries)) {
    if (name.startsWith(`${repo}/`) && !name.endsWith('/')) files[name.slice(repo.length + 1)] = bytes;
  }
  return { version, files };
}

/** The rows of a TSV after its header, as arrays of cells. */
function rows(bytes, strFromU8) {
  return strFromU8(bytes).split('\n').slice(1).filter((line) => line.trim()).map((line) => line.split('\t'));
}

/** The pin the export declares: its DCS repository and revision, the version of its file name
 * and its flavor, as `tc_resources::suite` pins it. */
function pinOf(metadata, version) {
  const [[ownerRepo, dcs]] = Object.entries(metadata.identification.primary.dcs);
  const flavor = metadata.type.flavorType;
  return {
    repoPath: `git.door43.org/${ownerRepo}`,
    version,
    sha: dcs.revision,
    flavor: `${flavor.name}/${flavor.flavor.name}`,
  };
}

/** Adds the Titus slice of each bundled release to the scenario state at `state`. */
export function sideloadBundledHelps(state) {
  const { unzipSync, strFromU8 } = fflate();
  const releases = Object.fromEntries(REPOS.map((repo) => [repo, bundled(repo, unzipSync)]));
  const twl = releases.en_twl.files[`ingredients/${BOOK}.tsv`];
  const tn = releases.en_tn.files[`ingredients/${BOOK}.tsv`];
  // TWLink is `./payload/<category>/<slug>.md` in the export, `rc://*/tw/dict/bible/…` in a repository.
  const articles = new Set(rows(twl, strFromU8).map((cells) => {
    const link = cells[5] ?? '';
    const rc = link.match(/^rc:\/\/\*\/tw\/dict\/bible\/(.+)$/);
    return rc ? `ingredients/payload/${rc[1]}.md` : `ingredients/${link.replace(/^\.\//, '')}`;
  }));
  const academy = new Set(rows(tn, strFromU8).map((cells) => cells[3] ?? '')
    .map((ref) => ref.match(/^rc:\/\/\*\/ta\/man\/translate\/([^/\s]+)$/)?.[1])
    .filter(Boolean));
  const wanted = {
    en_ult: (file) => file === `ingredients/${BOOK}.usfm`,
    en_ust: (file) => file === `ingredients/${BOOK}.usfm`,
    en_tn: (file) => file === `ingredients/${BOOK}.tsv`,
    en_twl: (file) => file === `ingredients/${BOOK}.tsv`,
    en_tw: (file) => file === `ingredients/${BOOK}.tsv` || articles.has(file),
    en_ta: (file) => file === 'ingredients/translate/toc.yaml'
      || [...academy].some((slug) => file.startsWith(`ingredients/translate/${slug}/`)),
  };
  const recordsFile = path.join(state, ...RECORDS);
  const records = JSON.parse(fs.readFileSync(recordsFile, 'utf8'));
  for (const [repo, { version, files }] of Object.entries(releases)) {
    const dir = `bundled-${repo}`;
    const to = path.join(state, ...SIDELOADED, dir);
    fs.mkdirSync(to, { recursive: true });
    fs.writeFileSync(path.join(to, 'metadata.json'), files['metadata.json']);
    const kept = Object.keys(files).filter((file) => wanted[repo](file));
    if (!kept.length) throw new Error(`${repo} ${version}: no file of ${BOOK}`);
    for (const file of kept) {
      fs.mkdirSync(path.dirname(path.join(to, file)), { recursive: true });
      fs.writeFileSync(path.join(to, file), files[file]);
    }
    records.installedResources[`_local_/_sideloaded_/${dir}`] = pinOf(JSON.parse(strFromU8(files['metadata.json']).replace(/^\uFEFF/, '')), version);
  }
  fs.writeFileSync(recordsFile, `${JSON.stringify(records, null, 2)}\n`);
}
