/** Return what went wrong, as text, from anything a failure threw. */
export function why(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}
