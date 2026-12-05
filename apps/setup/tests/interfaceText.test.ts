import { describe, expect, test } from 'bun:test';

// The setup app's interface text follows Windows: labels, headings, and tooltips use sentence case, a control keeps
// its label while its work is pending, and the product is AppyTappy. These checks read the literal text in the
// components' source, so text the page builds at run time is not checked.

/** Words a label capitalizes inside a sentence: proper names, key names, and file types. */
const CAPITALIZED = new Set([
  'AppyTappy',
  'Windows',
  'Setup',
  'Escape',
  'Enter',
  'Tab',
  'Ctrl',
  'Alt',
  'Shift',
  'Space',
  'Delete',
  'Backspace',
  'Home',
  'End',
]);

/** Elements whose literal text is a label, heading, or column header. */
const LABEL_ELEMENTS = 'button|h[1-6]|th|label|legend|summary|caption|option';

/** Attributes whose value is a label or a tooltip. */
const LABEL_ATTRIBUTES = 'title|aria-label|label|placeholder|heading';

const STRING = /'([^'\n]*)'|"([^"\n]*)"/gu;

/** The string literals in `code`. */
function strings(code: string): string[] {
  return [...code.matchAll(STRING)].map((match) => match[1] ?? match[2] ?? '');
}

/** The literal labels in a component's `source`: label elements' text, and label attributes' strings. */
function labelsIn(source: string): string[] {
  const elements = new RegExp(`<(${LABEL_ELEMENTS})\\b[^>]*>([^<{}]+)<`, 'gu');
  const attributes = new RegExp(`\\b(?:${LABEL_ATTRIBUTES})=(?:"([^"]*)"|'([^']*)'|\\{([^{}\\n]*)\\})`, 'gu');
  const labels = [...source.matchAll(elements)].map((match) => match[2] ?? '');
  for (const match of source.matchAll(attributes)) {
    labels.push(...(match[3] === undefined ? [match[1] ?? match[2] ?? ''] : strings(match[3])));
  }
  return labels.map((label) => label.replaceAll(/\s+/gu, ' ').trim()).filter((label) => /[A-Za-z]/u.test(label));
}

/**
 * The texts each `<button>` in `source` switches between: the strings and JSX text in the expressions of its body that
 * choose with `?`, `&&`, or `||`.
 */
function switchedButtonTexts(source: string): string[] {
  const buttons = /<button\b(?:[^>"'{}]|"[^"]*"|'[^']*'|\{[^{}]*(?:\{[^{}]*\}[^{}]*)*\})*>([\s\S]*?)<\/button>/gu;
  const texts: string[] = [];
  for (const [, body = ''] of source.matchAll(buttons)) {
    for (const [, expression = ''] of body.matchAll(/\{([^{}]*)\}/gu)) {
      if (/(?<!\?)\?(?![.?])|&&|\|\|/u.test(expression)) {
        texts.push(
          ...strings(expression),
          ...[...expression.matchAll(/>([^<>{}]+)</gu)].map((match) => match[1] ?? ''),
        );
      }
    }
  }
  return texts.map((text) => text.trim()).filter((text) => /[A-Za-z]/u.test(text));
}

/** The first word after the first that a sentence-case label would not capitalize, or null. */
function titleCasedWord(label: string): string | null {
  const sentences = label.split(/[.!?:]\s+/u);
  for (const sentence of sentences) {
    const words = sentence.match(/[A-Za-z][A-Za-z']*/gu) ?? [];
    const stray = words
      .slice(1)
      .find((word) => /^[A-Z][a-z]/u.test(word) && !CAPITALIZED.has(word) && !/^F\d+$/u.test(word));
    if (stray !== undefined) {
      return stray;
    }
  }
  return null;
}

/**
 * Whether `text`, swapped into a button, says its work is under way, as **Saving…** does. A fixed label that ends in
 * an ellipsis, such as **Browse…**, is the Windows convention for a command that asks for more, so only switched text
 * is read.
 */
function pending(text: string): boolean {
  return /(…|\.\.\.)$/u.test(text);
}

/** A misspelling of the product's name in `source`, or null. */
function misnamedProduct(source: string): string | null {
  return /\b(?:Appy[ -]Tappy|Appytappy|APPYTAPPY|AppyTappy setup)\b/u.exec(source)?.[0] ?? null;
}

describe('the checks read labels as the source writes them', () => {
  test('a title-cased word inside a label is found, and proper names and key names are not', () => {
    expect(titleCasedWord('New Automation')).toBe('Automation');
    expect(titleCasedWord('Find more like it')).toBeNull();
    expect(titleCasedWord('Press Escape to close AppyTappy Setup')).toBeNull();
    expect(titleCasedWord('Saved. Turn it on in the tray')).toBeNull();
  });

  test('labels come from label elements and from label attributes, also inside an expression', () => {
    const source = `<h2>Active Automations</h2>
      <button type="button" title="Save File">Go</button>
      <input aria-label={busy ? 'Search' : 'Search Values'} />
      <p>Some Prose Text</p>`;
    expect(labelsIn(source).map(titleCasedWord)).toEqual(['Automations', null, 'File', null, 'Values']);
  });

  test('a button that says it is pending is found, as it was before its label stayed fixed', () => {
    const source = `<button type="button" disabled={busy} aria-busy={busy} onClick={() => save()}>
          {busy ? 'Saving…' : 'Save file'}
        </button>
        <p className="note">{reading ? 'Reading…' : ''}</p>
        <button type="button" onClick={() => pick()}>Browse…</button>
        <button type="button" onClick={() => record()}>Recording settings…</button>
        <button type="button" onClick={() => toggle()}>{shown ? 'Hide' : 'Show'} {item?.name ?? 'all'}</button>
        <button type="button" aria-busy={busy}>{busy && 'Sending…'}{!busy && 'Send'}</button>
        <button type="button" aria-busy={busy}>{busy ? <span>Loading…</span> : 'Load'}</button>`;
    expect(switchedButtonTexts(source)).toEqual([
      'Saving…',
      'Save file',
      'Hide',
      'Show',
      'Sending…',
      'Send',
      'Load',
      'Loading…',
    ]);
    expect(switchedButtonTexts(source).filter(pending)).toEqual(['Saving…', 'Sending…', 'Loading…']);
  });

  test('a misspelled product name is found, and file names stay lowercase', () => {
    expect(misnamedProduct('Open AppyTappy setup to change it')).toBe('AppyTappy setup');
    expect(misnamedProduct('Saved as appytappy-debug.zip by AppyTappy Setup')).toBeNull();
  });
});

test('the setup app labels its controls in sentence case and keeps their labels while work is pending', async () => {
  const problems: string[] = [];
  for await (const path of new Bun.Glob('src/**/*.{ts,tsx}').scan({ cwd: `${import.meta.dir}/..` })) {
    const source = await Bun.file(`${import.meta.dir}/../${path}`).text();
    const misnamed = misnamedProduct(source);
    if (misnamed !== null) {
      problems.push(`${path}: "${misnamed}" misspells the product's name, AppyTappy or AppyTappy Setup`);
    }
    if (!path.endsWith('.tsx')) {
      continue;
    }
    for (const label of labelsIn(source)) {
      const word = titleCasedWord(label);
      if (word !== null) {
        problems.push(`${path}: "${label}" capitalizes "${word}"; labels use sentence case`);
      }
    }
    for (const text of switchedButtonTexts(source).filter(pending)) {
      problems.push(`${path}: a button says "${text}"; keep its label and show the work with aria-busy`);
    }
  }
  expect(problems).toEqual([]);
});
