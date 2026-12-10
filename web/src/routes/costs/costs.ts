/**
 * What Riffle has cost each month, as its bills give it, and the donations it
 * received. A month is added here once its bills are in, newest first; the
 * costs page reads nothing else.
 */

/** One month: each thing paid for and what it cost, and the donations received, in US dollars. */
export interface Month {
  /** The month, as `YYYY-MM`. */
  month: string;
  costs: Array<{item: string; amount: number}>;
  donations: number;
}

/** The currency every amount here is in. */
export const currency = 'USD';

export const months: Month[] = [];

/** What a month cost in all. */
export const costOf = ({costs}: Month) =>
  costs.reduce((sum, {amount}) => sum + amount, 0);
