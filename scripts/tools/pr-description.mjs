// INV-PR-NAMES-REUSE-AND-RUN: a pull request's description names the existing code it reused (or
// what it searched for and found nothing) and what was run, with which data, and what was seen
// (CONTRIBUTING.md "The loop", steps 5 and 7; #1165). Two reviewed pull requests duplicated a job
// the repository already did (#1138) and stated behavior nobody had run (#1136); a check reviewers
// can verify is better than a rule an author may skip. This checks only that each line holds
// something: reviewers check that it is true.
//
// Run by .github/workflows/pr-description.yml with the description in PR_BODY.

/** The lines every pull request description fills, as the template writes them. */
export const REQUIRED = ['Existing code for this job', 'Ran it'];

/** What follows `- **<label>:**` up to the next bullet label or heading, comments left out. */
export function valueOf(body, label) {
  const text = body.replace(/\r\n/g, '\n').replace(/<!--[\s\S]*?-->/g, '');
  const lines = text.split('\n');
  const marker = `- **${label}:**`;
  const at = lines.findIndex((line) => line.trim().startsWith(marker));
  if (at < 0) return null;
  const parts = [lines[at].trim().slice(marker.length)];
  for (const line of lines.slice(at + 1)) {
    const t = line.trim();
    if (t.startsWith('- **') || t.startsWith('#')) break;
    parts.push(t);
  }
  return parts.join(' ').trim();
}

/** The problems of a description: one line per required label it lacks or leaves empty. */
export function problems(body) {
  const out = [];
  for (const label of REQUIRED) {
    const value = valueOf(body ?? '', label);
    if (value === null) out.push(`INV-PR-NAMES-REUSE-AND-RUN: the description has no "- **${label}:**" line (.github/pull_request_template.md)`);
    else if (value === '') out.push(`INV-PR-NAMES-REUSE-AND-RUN: "- **${label}:**" is empty; fill it (.github/pull_request_template.md says what goes there)`);
  }
  return out;
}

if (import.meta.url === `file://${process.argv[1]}`) {
  const found = problems(process.env.PR_BODY ?? '');
  for (const line of found) console.error(line);
  process.exit(found.length === 0 ? 0 : 1);
}
