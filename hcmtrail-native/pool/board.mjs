// The public withdrawal board: one open batch per exact amount, 3..30 seats, every
// seat pays the same net amount and the payout loop spends the same gas cap on each
// recipient. This module only reads public state and builds terms — no secrets.
import { parseEther } from 'ethers';
import { MAX_TARGET, MIN_TARGET, need } from './protocol.mjs';

/// Amounts offered by default. Each ticket is the *gross* debit, so 1.1 ETH means
/// every participant pays 1.1 ETH and receives 1.1 ETH minus the 9 bps fee.
export const DEFAULT_LADDER = ['0.05', '0.1', '0.25', '0.5', '1.1', '2'].map((eth) => parseEther(eth));

const ETH = (wei) => `${Number(wei) / 1e18}`.replace(/\.?0+$/, '');
/// A table that already holds two seats has no deadline (EthPoolState._stick).
export const NEVER = 0xFFFFFFFFFFFFFFFFn;
export const isUnlimited = (row) => BigInt(row.expiresAtRaw ?? row.expiresAt) === NEVER;

/// Newest round per ladder amount. Paid and expired rounds stay out of the table.
export function boardRows(state, amounts = DEFAULT_LADDER) {
  const now = Number(state.timestamp);
  const rows = [];
  const all = [...state.batches, ...(state.expired ?? []), ...(state.recent ?? [])];
  for (const amount of amounts) {
    const mine = all.filter((b) => b.amount === amount);
    if (mine.length === 0) {
      rows.push({ amount, round: 0n, target: 0, count: 0, seatsLeft: 0, status: 'none', locked: 0n, expiresAt: 0 });
      continue;
    }
    const row = mine.reduce((a, b) => (b.round > a.round ? b : a));
    rows.push({
      ...row,
      unlimited: isUnlimited(row),
      seatsLeft: Math.max(row.target - row.count, 0),
      status: row.paid ? 'paid'
        : row.status === 'ready' ? 'ready'
          : row.status === 'expired' || row.expiresAt <= now ? 'expired' : 'open',
      locked: amount * BigInt(row.count),
    });
  }
  return rows;
}

/// Joinable rows first, fuller before emptier, then by the amount already committed,
/// then by the larger denomination. A batch that is already full is for the relayer,
/// not for a new participant.
export function rank(rows) {
  const open = rows.filter((r) => r.status === 'open');
  const ready = rows.filter((r) => r.status === 'ready');
  const byFill = (a, b) => (b.count / b.target) - (a.count / a.target)
    || (b.locked > a.locked ? 1 : b.locked < a.locked ? -1 : 0)
    || (b.amount > a.amount ? 1 : b.amount < a.amount ? -1 : 0);
  return [...open.sort(byFill), ...ready.sort((a, b) => (b.amount > a.amount ? 1 : -1))];
}

/// Where a wallet should go for one amount: join the live round when it exists,
/// otherwise open the next round with the seat count the wallet picked.
export function planJoin(rows, { amount, target, recipient, salt }) {
  need(amount > 0n, 'amount phải > 0');
  const row = rows.find((r) => r.amount === amount);
  if (row?.status === 'open') {
    need(row.count < row.target, 'bảng đã đầy, chờ relayer chi');
    return { amount, round: row.round, target: row.target, seat: row.count + 1, seatsLeft: row.seatsLeft, recipient, salt };
  }
  const wanted = Number(target);
  need(Number.isInteger(wanted) && wanted >= MIN_TARGET && wanted <= MAX_TARGET,
    `số người phải trong ${MIN_TARGET}..${MAX_TARGET}`);
  return { amount, round: BigInt(row?.round ?? 0) + 1n, target: wanted, seat: 1, seatsLeft: wanted, recipient, salt };
}

/// Receipt shape the pool expects: BatchTerms without the payable cast.
export const termsOf = ({ amount, round, target, recipient, salt }) => ({ amount, round: BigInt(round), target, recipient, salt });

/// Relayer loop: pay every full batch it can see. The pool pays each recipient with
/// the same 35k gas cap and reverts the whole batch if one of them refuses ETH, so a
/// failure here is reported and skipped, never retried blindly.
export async function settleBoard({ rows, send, report = () => {} }) {
  const paid = [];
  for (const row of rows.filter((r) => r.status === 'ready')) {
    try {
      const receipt = await send('executeBatch', [row.amount, BigInt(row.round)]);
      paid.push({ amount: row.amount, round: row.round, receipt });
      report({ amount: row.amount, round: row.round, gasUsed: receipt?.gasUsed });
    } catch (error) {
      report({ amount: row.amount, round: row.round, failed: true, error });
    }
  }
  return paid;
}

/// Tables that will close within `window` seconds: the wallet should tell the user to
/// finish the proof now or expect a refund.
export function expiringSoon(rows, now, window = 3600) {
  return rows.filter((r) => r.status === 'open' && !isUnlimited(r) && r.expiresAt - now <= window);
}

/// Give the money back. Works in two situations:
///  * the ticket is not queued yet (a seat that never filled) - allowed any time;
///  * the table expired or settled without this ticket - allowed after the fact.
/// The pool rebuilds `ticketId` from the terms, so a client can only sweep slices whose
/// terms it knows: a participant always does, a relayer only when handed them.
export async function leaveTable({ terms, nullifiers, send, report = () => {} }) {
  const receipts = [];
  for (const nullifier of nullifiers) {
    try {
      const receipt = await send('refundPart', [terms, nullifier]);
      receipts.push({ nullifier, receipt });
      report({ nullifier, receipt });
    } catch (error) {
      report({ nullifier, failed: true, error });
    }
  }
  return receipts;
}

export function describe(rows) {
  const width = (s, n) => String(s).padEnd(n);
  const lines = [width('mệnh giá', 12) + width('người', 9) + width('còn', 6) + width('khoá', 14) + 'trạng thái'];
  for (const row of rank(rows)) {
    const status = row.status === 'open' && row.unlimited ? 'open (không hạn)' : row.status;
    lines.push(width(`${ETH(row.amount)} ETH`, 12) + width(`${row.count}/${row.target}`, 9)
      + width(row.seatsLeft, 6) + width(`${ETH(row.locked)} ETH`, 14) + status);
  }
  return lines.join('\n');
}
