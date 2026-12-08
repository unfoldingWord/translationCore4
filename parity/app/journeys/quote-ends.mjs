// Where a quoted phrase's two quotation marks are drawn (#1075), for the journeys that check
// them: `quotation-marks.test.mjs` and `arabic-gateway-package.test.mjs` (#1139).
import assert from 'node:assert/strict';

/**
 * Where the first and the last character of `el`'s text are drawn: the line (1 is the top one)
 * and the end of that line (`left` or `right`; `inside` when other text is on both sides,
 * `alone` when the line holds nothing else). Also the direction of the run that holds the marks,
 * the lines the text takes, and the side of its box that its last line sits on.
 */
export function drawn(el) {
  const chars = [];
  const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
  for (let node = walker.nextNode(); node; node = walker.nextNode()) {
    for (let i = 0; i < node.data.length; i += 1) {
      const range = document.createRange();
      range.setStart(node, i);
      range.setEnd(node, i + 1);
      const r = range.getClientRects()[0];
      if (r && r.width > 0 && node.data[i].trim() !== '') chars.push({ ch: node.data[i], left: r.left, right: r.right, top: r.top, height: r.height });
    }
  }
  if (chars.length === 0) return { text: el.textContent, lines: 0 };
  const sameLine = (a, b) => Math.abs(a.top - b.top) < a.height / 2;
  const tops = [];
  for (const c of chars) if (!tops.some((t) => sameLine(c, t))) tops.push(c);
  tops.sort((a, b) => a.top - b.top);
  const at = (c) => {
    const line = chars.filter((o) => o !== c && sameLine(o, c));
    const end = line.length === 0 ? 'alone'
      : c.right <= Math.min(...line.map((o) => o.left)) + 0.5 ? 'left'
        : c.left >= Math.max(...line.map((o) => o.right)) - 0.5 ? 'right' : 'inside';
    return { char: c.ch, line: tops.findIndex((t) => sameLine(t, c)) + 1, end };
  };
  // The last line is the one with room to spare, so it shows the side.
  const box = el.getBoundingClientRect();
  const lastLine = chars.filter((c) => sameLine(c, tops.at(-1)));
  const gapLeft = Math.min(...lastLine.map((c) => c.left)) - box.left;
  const gapRight = box.right - Math.max(...lastLine.map((c) => c.right));
  return {
    text: el.textContent,
    dir: (el.querySelector('bdi') ?? el).getAttribute('dir'),
    lines: tops.length,
    first: at(chars[0]),
    last: at(chars.at(-1)),
    side: Math.abs(gapLeft - gapRight) <= 2 ? 'fills the box' : gapLeft < gapRight ? 'left' : 'right',
    cutShort: el.scrollWidth > el.clientWidth,
  };
}

/** The two marks are `open` and `close`, each at its end of the phrase: `ends` is the end of the
 * first line the opening mark is at and the end of the last line the closing mark is at. */
export function assertEnds(found, { open, close, ends: [first, last], where }) {
  assert.deepEqual([found.first.char, found.last.char], [open, close], `INV-QUOTE-MARKS-FOLLOW-INTERFACE: ${where}: ${found.text}`);
  assert.deepEqual([found.first.line, found.first.end], [1, first], `INV-QUOTE-MARKS-AT-PHRASE-ENDS: ${where}: the opening mark is before the first word: ${JSON.stringify(found)}`);
  assert.deepEqual([found.last.line, found.last.end], [found.lines, last], `INV-QUOTE-MARKS-AT-PHRASE-ENDS: ${where}: the closing mark is after the last word: ${JSON.stringify(found)}`);
}
