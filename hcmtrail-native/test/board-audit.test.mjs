// Adversarial pass over the withdrawal board: leaving a table, being refunded when a
// table never fills, replay, griefing, stale roots, and gas bounds. These are the cases
// an audit asks about first; each one asserts balances, not just revert names.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { getAddress, id, keccak256, parseEther, toBeHex } from 'ethers';
import { deployEthPool } from '../pool/local.mjs';
import {
  ETH, MAX_TARGET, MIN_TARGET, abi, quoteFee, reservationLeg, statement,
} from '../pool/protocol.mjs';
import {
  boardRows, expiringSoon, leaveTable, planJoin, settleBoard, termsOf,
} from '../pool/board.mjs';
import { readPool } from '../pool/view.mjs';
import * as codec from '../testnet/notes.mjs';
import { TX_GAS_CAP } from '../testnet/networks.mjs';

const { openNote } = codec;
const opts = { gasLimit: TX_GAS_CAP };
const p = (n) => toBeHex(n, 32);
const to = (n) => getAddress(toBeHex(n + 0xf0000n, 20));
const send = async (method, ...args) => (await method(...args, opts)).wait();
const has = (name) => (error) => Boolean(error.revert?.name === name
  || String(error.data ?? '').startsWith(id(`${name}()`).slice(0, 10)));
const release = async (vm, at) => {
  await vm.provider.send('evm_setNextBlockTimestamp', [Number(at)]);
  await vm.provider.send('evm_mine', []);
};

function wallet(domain, root, seed = 6000n) {
  let n = seed;
  let current = root;
  const notBefore = 1_794_999_600n;
  const refresh = (next) => { current = next; };
  const spend = () => ({ root: current, notBefore, nullifiers: [p(n++), p(n++)], change: [p(n++), p(n++)] });
  const proof = (s, leg) => keccak256(abi.encode(['uint256[]'], [statement(s, leg)]));
  const join = (terms, value, refundOwner = p(n++)) => {
    const s = spend();
    return [proof(s, reservationLeg(domain, terms, value, refundOwner)), s, terms, value, refundOwner];
  };
  return { spend, proof, join, refresh };
}

async function deposit(vm, eth) {
  const value = parseEther(eth);
  const note = openNote(ETH, quoteFee(value).net);
  await (await vm.pool.deposit(note.ownerCommit, { ...opts, value })).wait();
}

async function invariants(vm) {
  const { pool } = vm;
  const [shielded, reserved, balance] = await Promise.all([
    pool.shieldedNative(), pool.reservedNative(), vm.provider.getBalance(pool.target),
  ]);
  assert.equal(balance, shielded + reserved, 'pool ETH must equal shielded + reserved');
  return { shielded, reserved };
}

test('leaving a table early is allowed, and the ticket tally shrinks with it', { timeout: 180_000 }, async (t) => {
  const vm = await deployEthPool({ fixtures: true, harness: true, vmOptions: { balance: parseEther('500') } });
  t.after(vm.close);
  const { pool } = vm;
  const amount = parseEther('0.5');
  const domain = await pool.domain();
  const current = () => readPool(pool, vm.provider, vm.fromBlock);
  await deposit(vm, '2');
  const w = wallet(domain, (await current()).root);

  const terms = termsOf(planJoin(boardRows(await current(), [amount]), { amount, target: 3, recipient: to(31n), salt: p(7n) }));
  const half = amount / 2n;
  // Two slices that do not add up to a seat: the table shows 0/3, nobody is queued.
  const first = w.join(terms, half);
  await send(pool.reserve, ...first);
  const second = w.join(terms, amount - half - 1n);
  await send(pool.reserve, ...second);
  await invariants(vm);
  assert.equal((await pool.getBatch(amount, 1n)).count, 0n);

  // Leave: both slices go back to private notes, before any expiry.
  const left = await leaveTable({ terms, nullifiers: [first[1].nullifiers[0], second[1].nullifiers[0]],
    send: (name, args) => send(pool[name], ...args) });
  assert.equal(left.length, 2);
  const clean = await invariants(vm);
  assert.equal(clean.reserved, 0n);
  assert.equal(await pool.reservedRefundLeaves(), 0n);
  // Leaving twice is impossible: the nullifier is gone.
  await assert.rejects(pool.refundPart.staticCall(terms, first[1].nullifiers[0]), has('RefundUnavailable'));

  // Rejoining must fund the whole seat again, which proves the tally was decremented.
  assert.equal((await pool.getBatch(amount, 1n)).count, 0n);
  const again = w.join(terms, amount - 1n);
  await send(pool.reserve, ...again);
  assert.equal((await pool.getBatch(amount, 1n)).count, 0n, 'a 1 wei gap is still not a seat');
  const full = w.join(terms, 1n);
  await send(pool.reserve, ...full);
  assert.equal((await pool.getBatch(amount, 1n)).count, 1n);
  await invariants(vm);
});

test('a table that never fills can be refunded after expiry, slice by slice', { timeout: 180_000 }, async (t) => {
  const vm = await deployEthPool({ fixtures: true, harness: true, vmOptions: { balance: parseEther('500') } });
  t.after(vm.close);
  const { pool, staking } = vm;
  const amount = parseEther('0.5');
  const domain = await pool.domain();
  const current = () => readPool(pool, vm.provider, vm.fromBlock);
  await deposit(vm, '3');
  const w = wallet(domain, (await current()).root);
  const seats = [];
  for (const who of [41n, 42n]) {
    const terms = termsOf(planJoin(boardRows(await current(), [amount]), { amount, target: 3, recipient: to(who), salt: p(who) }));
    const args = w.join(terms, amount);
    await send(pool.reserve, ...args);
    seats.push({ terms, args });
  }
  const before = await current();
  const row = boardRows(before, [amount])[0];
  assert.equal(row.count, 2);
  assert.equal(row.status, 'open');
  assert.equal(expiringSoon(boardRows(before, [amount]), before.timestamp, 3600).length, 0);

  const { expiresAt } = await pool.getBatch(amount, 1n);
  await release(vm, expiresAt);
  assert.equal(boardRows(await current(), [amount])[0].status, 'expired');
  // A live table refuses to hand back a queued seat; an expired one does not.
  await assert.rejects(pool.executeBatch.staticCall(amount, 1n), has('BatchNotReady'));

  const leaves = await pool.leafCount();
  for (const { terms, args } of seats) {
    const receipts = await leaveTable({ terms, nullifiers: [args[1].nullifiers[0]], send: (name, a) => send(pool[name], ...a) });
    assert.equal(receipts.length, 1);
  }
  const after = await invariants(vm);
  assert.equal(after.reserved, 0n, 'every wei came back out of escrow');
  assert.equal(await pool.reservedRefundLeaves(), 0n);
  assert.equal(await pool.leafCount(), leaves + 2n, 'each refund opens one note leaf');
  // The fee pot never moved: a refund is not a second fee event.
  assert.equal(await staking.fundedWei(), quoteFee(parseEther('3')).fee, 'only the deposit paid a fee');
});

test('a queued seat cannot be pulled out of a live table', { timeout: 120_000 }, async (t) => {
  const vm = await deployEthPool({ fixtures: true, harness: true, vmOptions: { balance: parseEther('500') } });
  t.after(vm.close);
  const { pool } = vm;
  const amount = parseEther('0.5');
  const domain = await pool.domain();
  const current = () => readPool(pool, vm.provider, vm.fromBlock);
  await deposit(vm, '3');
  const w = wallet(domain, (await current()).root);
  const terms = termsOf(planJoin(boardRows(await current(), [amount]), { amount, target: 3, recipient: to(51n), salt: p(51n) }));
  const args = w.join(terms, amount);
  await send(pool.reserve, ...args);
  assert.equal((await pool.getBatch(amount, 1n)).count, 1n);
  // Queued in a live table: the seat is a commitment until the table closes.
  await assert.rejects(pool.refundPart.staticCall(terms, args[1].nullifiers[0]), has('RefundUnavailable'));
  await invariants(vm);
});

test('replay, duplicate seats and stale roots are all refused', { timeout: 120_000 }, async (t) => {
  const vm = await deployEthPool({ fixtures: true, harness: true, vmOptions: { balance: parseEther('500') } });
  t.after(vm.close);
  const { pool } = vm;
  const amount = parseEther('0.5');
  const domain = await pool.domain();
  const current = () => readPool(pool, vm.provider, vm.fromBlock);
  await deposit(vm, '3');
  const fresh = await current();
  const w = wallet(domain, fresh.root);

  const terms = termsOf(planJoin(boardRows(fresh, [amount]), { amount, target: 3, recipient: to(61n), salt: p(61n) }));
  const args = w.join(terms, amount);
  await send(pool.reserve, ...args);
  // Same seat again: the ticket is already full, so the slice check fires first.
  await assert.rejects(pool.reserve.staticCall(...args), has('InvalidAmount'));
  // The same spend aimed at a different seat: the nullifiers are spent.
  const otherTerms = termsOf({ ...terms, recipient: to(66n), salt: p(66n) });
  const otherProof = w.proof(args[1], reservationLeg(domain, otherTerms, amount, args[4]));
  await assert.rejects(pool.reserve.staticCall(otherProof, args[1], otherTerms, amount, args[4]), has('AlreadySpent'));
  // Same recipient, second seat in the same table.
  const twin = termsOf({ ...terms, salt: p(62n) });
  const twinArgs = w.join(twin, amount);
  await assert.rejects(pool.reserve.staticCall(...twinArgs), has('InvalidBatch'));
  // Wrong amount / round / target for the live table.
  for (const bad of [{ ...terms, round: 2n }, { ...terms, target: 4 }, { ...terms, salt: p(63n) }]) {
    await assert.rejects(pool.reserve.staticCall(...w.join(bad, amount)), has('InvalidBatch'));
  }
  // Refund with the wrong terms cannot address this slice.
  await assert.rejects(pool.refundPart.staticCall({ ...terms, salt: p(64n) }, args[1].nullifiers[0]), has('RefundUnavailable'));

  // A proof built on a root that scrolled out of the ring (F-7) is refused.
  const staleRoot = fresh.root;
  for (let i = 0; i < 101; i++) {
    const note = openNote(ETH, quoteFee(parseEther('0.02')).net);
    await (await pool.deposit(note.ownerCommit, { ...opts, value: parseEther('0.02') })).wait();
  }
  assert.equal(await pool.isKnownRoot(staleRoot), false);
  const staleJoin = w.join(termsOf({ amount, round: 1n, target: 3, recipient: to(65n), salt: p(65n) }), amount);
  await assert.rejects(pool.reserve.staticCall(...staleJoin), has('UnknownRoot'));
});

test('a recipient that refuses ETH blocks the whole table, and everyone can still leave', { timeout: 180_000 }, async (t) => {
  const vm = await deployEthPool({ fixtures: true, harness: true, vmOptions: { balance: parseEther('500') } });
  t.after(vm.close);
  const { pool } = vm;
  const receiver = await vm.deploy(vm.artifacts.reject);
  const amount = parseEther('0.5');
  const domain = await pool.domain();
  const current = () => readPool(pool, vm.provider, vm.fromBlock);
  await deposit(vm, '3');
  const w = wallet(domain, (await current()).root);
  const seats = [];
  const recipients = [receiver.target, to(71n), to(72n)];
  for (const [i, recipient] of recipients.entries()) {
    const terms = termsOf(planJoin(boardRows(await current(), [amount]), { amount, target: 3, recipient, salt: p(BigInt(70 + i)) }));
    const args = w.join(terms, amount);
    await send(pool.reserve, ...args);
    seats.push({ terms, args });
  }
  const rows = boardRows(await current(), [amount]);
  assert.equal(rows[0].status, 'ready');
  // F-8: one hostile recipient reverts the settlement, not the other two payments.
  await assert.rejects(send(pool.executeBatch, amount, 1n));
  await invariants(vm);
  assert.equal((await pool.getBatch(amount, 1n)).paid, false);
  for (const address of [to(71n), to(72n)]) assert.equal(await vm.provider.getBalance(address), 0n);

  // Time passes; the table expires and each seat goes back to a note.
  const { expiresAt } = await pool.getBatch(amount, 1n);
  await release(vm, expiresAt);
  for (const { terms, args } of seats) {
    await leaveTable({ terms, nullifiers: [args[1].nullifiers[0]], send: (name, a) => send(pool[name], ...a) });
  }
  const after = await invariants(vm);
  assert.equal(after.reserved, 0n);
  assert.equal(await pool.reservedRefundLeaves(), 0n);
});

test('gas stays inside the bounds the board relies on', { timeout: 180_000 }, async (t) => {
  const vm = await deployEthPool({ fixtures: true, harness: true, vmOptions: { balance: parseEther('500') } });
  t.after(vm.close);
  const { pool } = vm;
  const amount = parseEther('0.5');
  const domain = await pool.domain();
  const current = () => readPool(pool, vm.provider, vm.fromBlock);

  const value = parseEther('3');
  const note = openNote(ETH, quoteFee(value).net);
  const depositTx = await (await pool.deposit(note.ownerCommit, { ...opts, value })).wait();
  assert.ok(depositTx.gasUsed < 99_000_000n, `deposit ${depositTx.gasUsed}`);

  const w = wallet(domain, (await current()).root);
  const seats = [];
  for (const who of [81n, 82n, 83n]) {
    const terms = termsOf(planJoin(boardRows(await current(), [amount]), { amount, target: 3, recipient: to(who), salt: p(who) }));
    const args = w.join(terms, amount);
    seats.push({ terms, args });
  }
  const reserveTx = await send(pool.reserve, ...seats[0].args);
  assert.ok(reserveTx.gasUsed < 99_000_000n, `reserve ${reserveTx.gasUsed}`);
  for (const { args } of seats.slice(1)) await send(pool.reserve, ...args);

  const [paid] = await settleBoard({ rows: boardRows(await current(), [amount]),
    send: (name, args) => send(pool[name], ...args) });
  assert.ok(paid.receipt.gasUsed < 99_000_000n, `3-seat settle ${paid.receipt.gasUsed}`);

  const { expiresAt } = await pool.getBatch(amount, 2n);
  assert.equal(Number(expiresAt), 0, 'a paid table does not open the next round by itself');
  // Leave a table that is still open (3 fresh seats in round 2).
  const w2 = wallet(domain, (await current()).root, 8000n);
  const terms = termsOf(planJoin(boardRows(await current(), [amount]), { amount, target: 3, recipient: to(84n), salt: p(84n) }));
  const partial = w2.join(terms, 1n);
  await send(pool.reserve, ...partial);
  const refundTx = (await leaveTable({ terms, nullifiers: [partial[1].nullifiers[0]],
    send: (name, a) => send(pool[name], ...a) }))[0].receipt;
  assert.ok(refundTx.gasUsed < 99_000_000n, `refund ${refundTx.gasUsed}`);
  t.diagnostic(`deposit ${depositTx.gasUsed} · reserve ${reserveTx.gasUsed} · settle(3) ${paid.receipt.gasUsed} · refund ${refundTx.gasUsed}`);
  await invariants(vm);
});
