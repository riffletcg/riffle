/** Trades between members of a group, as the pages show them. */

/** One thing a side of a trade gives: copies of a printing, or an amount of money. */
export interface TradeLine {
  side: 'proposer' | 'counterparty';
  product_id?: string | null;
  qty?: number | null;
  cash_amount?: string | null;
  currency?: string | null;
}

/** A trade, as either side sees it. */
export interface TradeView {
  trade_id: string;
  proposer_id: string;
  counterparty_id: string;
  state: 'offered' | 'accepted' | 'declined' | 'withdrawn';
  note: string;
  moderation: string;
  offered_at: string;
  answered_at?: string | null;
  lines: TradeLine[];
}
