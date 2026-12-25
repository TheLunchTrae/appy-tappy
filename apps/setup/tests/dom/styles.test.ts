import { afterEach, beforeEach, expect, test } from 'bun:test';

const sheet = document.createElement('style');
const page = document.createElement('div');

beforeEach(async () => {
  sheet.textContent = await Bun.file(new URL('../../src/styles.css', import.meta.url)).text();
  document.head.append(sheet);
  document.body.append(page);
});

afterEach(() => {
  sheet.remove();
  page.remove();
});

/** How the last element of `markup` shows. */
function shown(markup: string): CSSStyleDeclaration {
  page.innerHTML = markup;
  return getComputedStyle([...page.querySelectorAll('*')].at(-1) ?? page);
}

test.each([
  ['a field', 'field', 'span'],
  ['a heading of a group of rows', 'table"><div class="group', 'small'],
  ["a review's heading", 'sheet-head', 'p'],
])('a warning and a good state keep their own color in %s', (_place, around, tag) => {
  for (const kind of ['warn', 'ok']) {
    const { color } = shown(`<i class="${kind}"></i>`);
    expect(shown(`<div class="${around}"><${tag}></${tag}>`).color).not.toBe(color);
    expect(shown(`<div class="${around}"><${tag} class="${kind}"></${tag}>`).color).toBe(color);
  }
});

test('a place whose picture is on its way takes no more room than its picture will', () => {
  expect(shown('<span class="marked empty"></span>').margin).toBe('0px');
});

test('what a shared file does wraps inside the import dialog', () => {
  expect(shown('<div class="import-automations"><li class="chip"></li></div>').whiteSpace).toBe('normal');
});

test('a row keeps its buttons at their own width, with space between them and their notes', () => {
  const { display, flexDirection, gap } = shown('<div class="row"></div>');
  expect([display, flexDirection, gap]).toEqual(['flex', '', '8px']);
});

test("an imported application's fields have space between them", () => {
  const { display, flexDirection, gap } = shown('<div class="import-app"></div>');
  expect([display, flexDirection, gap]).toEqual(['flex', 'column', '10px']);
});
