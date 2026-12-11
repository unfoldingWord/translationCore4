// Says whether a commit can be tagged as a release (#1126): one row for each check, green or red,
// with its evidence, as Markdown to paste into the release issue. It reads GitHub with the `gh`
// login of the person who runs it and writes nothing. docs/RELEASE.md "Release readiness
// (`ready.sh`)" lists the rows; scripts/tools/gates-sync.test.mjs keeps that list and ROWS the same.
//
//   scripts/release/ready.sh v<version> [<sha>]
//
// Every file is read at the commit, through the API, so the checkout it runs from does not matter.
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

export const REPO = 'unfoldingWord/translationCore4';
export const SITE = 'unfoldingWord/translationCore-Suite-website';

/** The rows, in the order they print. docs/RELEASE.md lists the same names. */
export const ROWS = ['Version', 'Translations', 'Help', 'Required checks', 'Release run', 'Repository settings', 'Critical issues'];

/** The five variables and four secrets docs/RELEASE.md "Signing (H4)" and "Secrets" name. */
const VARIABLES = ['AZURE_SIGNING_ENDPOINT', 'AZURE_SIGNING_ACCOUNT', 'AZURE_SIGNING_PROFILE', 'AZURE_TENANT_ID', 'AZURE_CLIENT_ID'];
const SECRETS = ['TC_HELP_DESK_TOKEN', 'TC_HELP_DESK_EMAIL', 'TC_BTS_KEY_STAGING', 'TC_BTS_KEY'];
const SIGNING_POLICIES = ['branch main', 'branch release/*', 'tag v*'];

/**
 * A release tag: `vX.Y.Z`, or a preview of it, `vX.Y.Z-preview` or `vX.Y.Z-previewN` with N from 2
 * (#1127). Null for anything else.
 */
export function parseTag(tag) {
  const m = /^v(\d+)\.(\d+)\.(\d+)(-preview(?:[2-9]|[1-9]\d+)?)?$/.exec(tag ?? '');
  if (!m) return null;
  return { tag, version: `${m[1]}.${m[2]}.${m[3]}`, branch: `release/${m[1]}.${m[2]}`, preview: Boolean(m[4]) };
}

/** `gh api` with the person's login. Throws gh's own message, such as `... (HTTP 403)`. */
export function ghApi(args) {
  try {
    return execFileSync('gh', ['api', ...args], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'], maxBuffer: 256 * 1024 * 1024 });
  } catch (e) {
    const said = `${e.stderr ?? ''}`.trim().split('\n').filter(Boolean).at(-1) ?? e.message;
    throw new Error(said.replace(/^gh: /, ''));
  }
}

const json = (gh, path) => JSON.parse(gh([path]));
const lines = (gh, args) => gh(args).split('\n').filter(Boolean).map((l) => JSON.parse(l));
const raw = (gh, repo, path, ref) => gh(['-H', 'Accept: application/vnd.github.raw', `repos/${repo}/contents/${path}?ref=${ref}`]);
const short = (sha) => sha.slice(0, 8);
const code = (s) => `\`${s}\``;

/** Runs `read`; a failure becomes a red row that says what could not be read and why. */
function guarded(what, read) {
  try {
    return read();
  } catch (e) {
    return { result: 'red', evidence: `could not read ${what}: ${e.message}` };
  }
}

/** The rule `release.yml` names once a preview builds from its minor's version (#1127). */
export const PREVIEW_RULE = 'INV-A-RELEASE-TAG-IS-ITS-VERSION-OR-ITS-PREVIEW';

/**
 * The version a tag needs, by the rule of the commit's `release.yml`: before #1127 a tag is `v`
 * and the version, `-preview` part and all; from #1127 the `-preview` part is not in the version.
 */
export function versionRow(tag, cargoToml, releaseYml) {
  const previewFromMinor = releaseYml.includes(PREVIEW_RULE);
  const needs = previewFromMinor ? parseTag(tag)?.version : /^v(\d+\.\d+\.\d+(?:-preview\d*)?)$/.exec(tag)?.[1];
  if (!needs) return { result: 'red', evidence: `${code(tag)} is not a release tag (\`vX.Y.Z\`, \`vX.Y.Z-preview\` or \`vX.Y.Z-previewN\`${previewFromMinor ? ', N from 2' : ''})` };
  const section = cargoToml.split(/^\[workspace\.package\]\s*$/m)[1]?.split(/^\[/m)[0] ?? '';
  const version = /^version\s*=\s*"([^"]*)"/m.exec(section)?.[1];
  if (!version) return { result: 'red', evidence: '`Cargo.toml` has no `[workspace.package] version`' };
  if (version !== needs) return { result: 'red', evidence: `\`[workspace.package] version\` is ${code(version)}; ${code(tag)} needs ${code(needs)}` };
  return { result: 'green', evidence: `\`[workspace.package] version\` is ${code(version)}` };
}

/** `pending` maps each language to the keys its `<id>.pending.json` lists. */
export function translationsRow(tag, pending) {
  const languages = Object.keys(pending).sort();
  const byKey = new Map();
  for (const lang of languages) for (const key of pending[lang]) byKey.set(key, [...(byKey.get(key) ?? []), lang]);
  const listed = [...byKey.keys()].sort().map((key) => `${code(key)} (${byKey.get(key).join(', ')})`);
  // As release.yml decides it: contains(github.ref_name, '-preview').
  if (tag.includes('-preview')) {
    return { result: 'skipped', evidence: `a preview tag ships pending keys in English, as \`release.yml\` does; ${listed.length} pending${listed.length ? `: ${listed.join('; ')}` : ''}` };
  }
  if (listed.length) return { result: 'red', evidence: `${listed.length} keys pending: ${listed.join('; ')}` };
  return { result: 'green', evidence: `no key pending in ${languages.length} languages` };
}

/**
 * The site's sources of the help: every path with `tc-help` in it under `src/` or `public/`, the
 * language list `src/i18n/config.ts`, and the site files the help loads, which `help-pages.txt`
 * lists under `site/` and the site serves from `public/`.
 */
export function helpPaths(helpPages) {
  const site = new Set(helpPages.split('\n').map((l) => /^[0-9a-f]{40} site\/(.+)$/.exec(l)?.[1]).filter(Boolean).map((p) => `public/${p}`));
  return (path) => (/^(src|public)\//.test(path) && path.includes('tc-help')) || path === 'src/i18n/config.ts' || site.has(path);
}

/**
 * `pin` and `tip` are the site's recursive trees at HELP_PIN and at its default branch;
 * `onMain` says whether HELP_PIN is on that branch; `isHelpPath` is `helpPaths(...)`.
 */
export function helpRow(pinSha, tipSha, onMain, pin, tip, isHelpPath) {
  if (pin.truncated || tip.truncated) return { result: 'red', evidence: 'the site\'s tree is too large for one read' };
  if (!onMain) return { result: 'red', evidence: `\`HELP_PIN\` ${short(pinSha)} is not on the site's default branch` };
  const blobs = (tree) => new Map(tree.tree.filter((e) => e.type === 'blob' && isHelpPath(e.path)).map((e) => [e.path, e.sha]));
  const a = blobs(pin);
  const b = blobs(tip);
  if (!b.size) return { result: 'red', evidence: 'the site\'s default branch holds no help file' };
  const changed = [...new Set([...a.keys(), ...b.keys()])].filter((p) => a.get(p) !== b.get(p)).sort();
  if (changed.length) {
    const some = changed.slice(0, 10).map(code).join(', ');
    return { result: 'red', evidence: `the help changed after \`HELP_PIN\` ${short(pinSha)}, at ${short(tipSha)}: ${changed.length} files, ${some}${changed.length > 10 ? ', …' : ''}` };
  }
  return { result: 'green', evidence: `\`HELP_PIN\` ${short(pinSha)}; the site's ${short(tipSha)} has the same ${b.size} help files` };
}

/** The check names `AGENTS.md` "How work lands" lists after "required checks:". */
export function requiredChecks(agents) {
  const section = agents.split(/^## How work lands\s*$/m)[1]?.split(/^## /m)[0] ?? '';
  const list = section.split(/required checks:/)[1]?.split(/\.(\s|$)/)[0] ?? '';
  return [...list.matchAll(/`([^`]+)`/g)].map((m) => m[1]);
}

/**
 * For each name, the newest completed run of that exact name, skipped runs left out, must have
 * passed. A skipped run is not a pass: on `main` the push run skips what the merge queue ran on
 * the same commit, so the queue's run is the one that counts.
 */
export function checksRow(names, runs) {
  if (!names.length) return { result: 'red', evidence: '`AGENTS.md` "How work lands" names no required check' };
  const problems = [];
  for (const name of names) {
    const done = runs
      .filter((r) => r.name === name && r.status === 'completed' && r.conclusion !== 'skipped')
      .sort((x, y) => (y.completed_at ?? '').localeCompare(x.completed_at ?? ''));
    if (!done.length) problems.push(`${code(name)} has no completed run that was not skipped`);
    else if (done[0].conclusion !== 'success') problems.push(`${code(name)} ${done[0].conclusion} (${done[0].html_url})`);
  }
  if (problems.length) return { result: 'red', evidence: problems.join('; ') };
  return { result: 'green', evidence: `${names.length} passed: ${names.map(code).join(', ')}` };
}

/** `runs` are the `release` workflow's runs on the commit, newest first. */
export function releaseRunRow(runs) {
  const run = runs[0];
  if (!run) return { result: 'red', evidence: 'no `release` run on this commit' };
  const which = `${run.event} run ${run.html_url}`;
  if (run.status !== 'completed') return { result: 'red', evidence: `the newest, a ${which}, is ${run.status}` };
  if (run.conclusion !== 'success') return { result: 'red', evidence: `the newest, a ${which}, ended ${run.conclusion}` };
  return { result: 'green', evidence: `${which} passed` };
}

/**
 * Each part is either the value read or an Error. `policies` are the `windows-signing`
 * environment's deployment policies, `rulesets` each ruleset with its conditions, `variables`
 * and `secrets` the names only.
 */
export function settingsRow({ policies, rulesets, variables, secrets }) {
  const problems = [];
  const good = [];
  if (policies instanceof Error) problems.push(`the \`windows-signing\` environment could not be read: ${policies.message}`);
  else {
    const have = policies.map((p) => `${p.type} ${p.name}`).sort();
    if (have.join() !== [...SIGNING_POLICIES].sort().join()) problems.push(`\`windows-signing\` allows ${have.length ? have.join(', ') : 'nothing'}, not ${SIGNING_POLICIES.join(', ')}`);
    else good.push('`windows-signing` allows main, release/*, v*');
  }
  if (rulesets instanceof Error) problems.push(`the rulesets could not be read: ${rulesets.message}`);
  else {
    const active = rulesets.filter((r) => r.enforcement === 'active');
    const on = (target, ref) => active.filter((r) => r.target === target && (r.conditions?.ref_name?.include ?? []).includes(ref));
    const tags = on('tag', 'refs/tags/v*');
    const branches = on('branch', 'refs/heads/release/*');
    if (!tags.length) problems.push('no active tag ruleset for `v*`');
    if (branches.length < 2) problems.push(`${branches.length} active branch rulesets for \`release/*\`, not 2`);
    if (tags.length && branches.length >= 2) good.push(`rulesets ${[...tags, ...branches].map((r) => `"${r.name}"`).join(', ')}`);
  }
  for (const [what, names, want] of [['variables', variables, VARIABLES], ['secrets', secrets, SECRETS]]) {
    if (names instanceof Error) problems.push(`the ${what} could not be read: ${names.message}${what === 'secrets' ? ' (listing secrets needs a collaborator\'s login)' : ''}`);
    else {
      const missing = want.filter((n) => !names.includes(n));
      if (missing.length) problems.push(`${what} missing: ${missing.map(code).join(', ')}`);
      else good.push(`${want.length} ${what}`);
    }
  }
  if (problems.length) return { result: 'red', evidence: problems.join('; ') };
  return { result: 'green', evidence: good.join('; ') };
}

/** Information, never red: a person decides which are known limits. */
export function criticalRow(issues) {
  const open = issues.filter((i) => !i.pull_request);
  if (!open.length) return { result: 'info', evidence: 'no open issue is labelled `Priority/Critical`' };
  return { result: 'info', evidence: open.map((i) => `#${i.number} ${i.title} (${i.milestone?.title ?? 'no milestone'})`).join('; ') };
}

/** The commit `sha` names, or the tip of the tag's release branch, or of `main` when there is none. */
export function resolveCommit(gh, tag, sha) {
  if (sha) return { sha: json(gh, `repos/${REPO}/commits/${sha}`).sha, where: 'given' };
  const branch = parseTag(tag)?.branch;
  if (branch) {
    try {
      return { sha: json(gh, `repos/${REPO}/branches/${branch}`).commit.sha, where: branch };
    } catch (e) {
      if (!/\(HTTP 404\)/.test(e.message)) throw e;
    }
  }
  return { sha: json(gh, `repos/${REPO}/branches/main`).commit.sha, where: 'main' };
}

/** Every row, each `{ name, result, evidence }`, for `tag` at the full commit `sha`. */
export function readRows(gh, tag, sha) {
  const settled = (read) => {
    try {
      return read();
    } catch (e) {
      return e;
    }
  };
  const rows = {
    'Version': guarded('`Cargo.toml`', () => versionRow(tag, raw(gh, REPO, 'Cargo.toml', sha), raw(gh, REPO, '.github/workflows/release.yml', sha))),
    'Translations': guarded('the pending translations', () => {
      const dir = 'crates/tc-ui/assets/i18n-rebuild';
      const files = json(gh, `repos/${REPO}/contents/${dir}?ref=${sha}`).map((e) => e.name);
      if (!files.includes('en.json')) throw new Error(`${dir} holds no en.json`);
      const pending = {};
      for (const f of files.filter((n) => n.endsWith('.pending.json'))) pending[f.replace(/\.pending\.json$/, '')] = JSON.parse(raw(gh, REPO, `${dir}/${f}`, sha));
      return translationsRow(tag, pending);
    }),
    'Help': guarded('the help pin', () => {
      const source = raw(gh, REPO, 'crates/tc-ui/tests/help_pages.rs', sha);
      const pin = /const HELP_PIN: &str = "([0-9a-f]{40})";/.exec(source)?.[1];
      if (!pin) throw new Error('`crates/tc-ui/tests/help_pages.rs` has no `HELP_PIN`');
      const main = json(gh, `repos/${SITE}`).default_branch;
      const tip = json(gh, `repos/${SITE}/branches/${main}`).commit.sha;
      const status = json(gh, `repos/${SITE}/compare/${pin}...${tip}`).status;
      const tree = (s) => json(gh, `repos/${SITE}/git/trees/${s}?recursive=1`);
      const isHelpPath = helpPaths(raw(gh, REPO, 'crates/tc-ui/help-pages.txt', sha));
      return helpRow(pin, tip, status === 'ahead' || status === 'identical', tree(pin), tree(tip), isHelpPath);
    }),
    'Required checks': guarded('the checks', () => {
      const names = requiredChecks(raw(gh, REPO, 'AGENTS.md', sha));
      const runs = lines(gh, ['--paginate', `repos/${REPO}/commits/${sha}/check-runs?filter=all&per_page=100`, '--jq', '.check_runs[] | {name, status, conclusion, completed_at, html_url}']);
      return checksRow(names, runs);
    }),
    'Release run': guarded('the `release` runs', () => releaseRunRow(json(gh, `repos/${REPO}/actions/workflows/release.yml/runs?head_sha=${sha}&per_page=100`).workflow_runs)),
    'Repository settings': settingsRow({
      policies: settled(() => json(gh, `repos/${REPO}/environments/windows-signing/deployment-branch-policies`).branch_policies),
      rulesets: settled(() => json(gh, `repos/${REPO}/rulesets`).map((r) => json(gh, `repos/${REPO}/rulesets/${r.id}`))),
      variables: settled(() => lines(gh, ['--paginate', `repos/${REPO}/actions/variables?per_page=30`, '--jq', '.variables[].name | tojson'])),
      secrets: settled(() => lines(gh, ['--paginate', `repos/${REPO}/actions/secrets?per_page=30`, '--jq', '.secrets[].name | tojson'])),
    }),
    'Critical issues': guarded('the open `Priority/Critical` issues', () => criticalRow(json(gh, `repos/${REPO}/issues?labels=Priority/Critical&state=open&per_page=100`))),
  };
  // A read that failed leaves a red row even where the row is information only.
  return ROWS.map((name) => ({ name, ...rows[name] }));
}

/** The Markdown to paste into the release issue. */
export function render(tag, commit, rows, at) {
  const cell = (s) => s.replaceAll('|', '\\|').replaceAll('\n', ' ');
  const where = commit.where === 'given' ? '' : `, the tip of \`${commit.where}\``;
  return [
    `#### \`ready.sh ${tag}\``,
    '',
    `Commit ${commit.sha}${where}, read ${at}.`,
    '',
    '| Row | Result | Evidence |',
    '|---|---|---|',
    ...rows.map((r) => `| ${r.name} | ${r.result === 'red' ? '**red**' : r.result} | ${cell(r.evidence)} |`),
    '',
  ].join('\n');
}

export function main(argv, gh = ghApi, out = process.stdout, at = new Date().toISOString()) {
  const [tag, sha] = argv;
  if (!tag || argv.length > 2) {
    process.stderr.write('usage: scripts/release/ready.sh v<version> [<sha>]\n');
    return 2;
  }
  let commit;
  try {
    commit = resolveCommit(gh, tag, sha);
  } catch (e) {
    process.stderr.write(`could not find the commit to check: ${e.message}\n`);
    return 2;
  }
  const rows = readRows(gh, tag, commit.sha);
  out.write(render(tag, commit, rows, at));
  return rows.some((r) => r.result === 'red') ? 1 : 0;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) process.exitCode = main(process.argv.slice(2));
