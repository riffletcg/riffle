/** Orders text as people read the numbers in it: 2 before 10, as in collector numbers, rule sections, and versions. */
export const byNumber = (a: string, b: string) =>
  a.localeCompare(b, 'en', {numeric: true});
