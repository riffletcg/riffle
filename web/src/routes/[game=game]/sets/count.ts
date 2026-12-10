/**
 * Reads a set's count of cards as the catalog gives it: in its JSON file a
 * number or null, in its CSV file the number as text or nothing. A count the
 * catalog does not hold is unknown, never zero.
 */
export function count(value: unknown): number | undefined {
  return value === null || value === undefined || value === ''
    ? undefined
    : Number(value);
}
