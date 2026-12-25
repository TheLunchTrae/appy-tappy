/** `count` with its noun, such as `1 box` or `3 boxes`. */
export function plural(count: number, one: string, many = `${one}s`): string {
  return `${count} ${count === 1 ? one : many}`;
}

/** The number the strip shows for the screenshot `index`, which it keeps when another is removed. */
export function shotNumber(index: number): number {
  return index + 1;
}
