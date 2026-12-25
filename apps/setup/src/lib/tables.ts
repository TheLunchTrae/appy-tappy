/** The keys of `table` in its order, with their type, which `Object.keys` leaves as `string`. */
export function keysOf<Key extends string>(table: Readonly<Record<Key, unknown>>): readonly Key[] {
  return Object.keys(table).filter((key): key is Key => key in table);
}
