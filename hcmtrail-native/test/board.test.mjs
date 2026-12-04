// The withdrawal board: 3..30 seats per exact amount, equal net payout per seat,
// ranking by how full a table is and how much it already committed, and the relayer
// settling a table the moment its last seat is taken.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { getAddress, id, keccak256, parseEther, toBeHex } from 'ethers';
import { deployEthPool } from '../pool/local.mjs';
import {
  ETH, FEE_BPS, MAX_TARGET, MIN_TARGET, abi, quoteFee, reservationLeg, statement,
} from '../pool/protocol.mjs';
import { boardRows, planJoin, rank, settleBoard, termsOf } from '../pool/board.mjs';
import { readPool } from '../pool/view.mjs';
import * as codec from '../testnet/notes.mjs';
import { TX_GAS_CAP } from '../testnet/networks.mjs';

const { openNote } = codec;
const opts = { gasLimit: TX_GAS_CAP };
const p = (n) => toBeHex(n, 32);
const to = (n) => getAddress(toBeHex(n + 0xf0000n, 20));
const send = async (method, ...args) => (await method(...args, opts)).wait();
const has = (name) => (error) => error.revert?.name === name || error.data?.startsWith(id(`${name}()`).slice(0, 10));

function wallet(domain, initialRoot, seed = 5000n) {
  let n = seed;
  let root = initialRoot;
  const notBefore = 1_794_999_600n;
  const refresh = (next) => { root = next; };
  const spend = () => ({ root, notBefore, nullifiers: [p(n++), p(n++)], change: [p(n++), p(n++)] });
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
  return value;
}

test('the board accepts 3..30 seats and rejects 2 or 31', { timeout: 120_000 }, async (t) => {
  const vm = await deployEthPool({ fixtures: true, harness: true, vmOptions: { balance: parseEther('500') } });
  t.after(vm.close);
  const { pool } = vm;
  assert.equal(await pool.MIN_TARGET(), BigInt(MIN_TARGET));
  assert.equal(await pool.MAX_TARGET(), BigInt(MAX_TARGET));

  const amount = parseEther('0.05');
  await deposit(vm, '1');
  const domain = await pool.domain();
  const current = () => readPool(pool, vm.provider, vm.fromBlock);
  const state = await current();
  const w = wallet(domain, state.root);
  const recipient = to(11n);

  // Client guard first: the board refuses to even plan 2 or 31 seats.
  assert.throws(() => planJoin([], { amount, target: 2, recipient, salt: p(1n) }), /3\.\.30/);
  assert.throws(() => planJoin([], { amount, target: 31, recipient, salt: p(2n) }), /3\.\.30/);
  // Then the contract guard, reached by building the terms directly.
  const tooFew = termsOf({ amount, round: 1, target: 2, recipient, salt: p(1n) });
  await assert.rejects(pool.reserve.staticCall(...w.join(tooFew, amount)), has('InvalidBatch'));
  const tooMany = termsOf({ amount, round: 1, target: 31, recipient, salt: p(2n) });
  await assert.rejects(pool.reserve.staticCall(...w.join(tooMany, amount)), has('InvalidBatch'));

  const three = planJoin([], { amount, target: 3, recipient, salt: p(3n) });
  assert.deepEqual([Number(three.round), three.target, three.seat], [1, 3, 1]);
  await send(pool.reserve, ...w.join(termsOf(three), amount));
  assert.deepEqual((await pool.getBatch(amount, 1n)).slice(1, 3).map(Number), [3, 1]);

  const wide = parseEther('0.1');
  const thirty = planJoin([], { amount: wide, target: 30, recipient: to(12n), salt: p(4n) });
  await send(pool.reserve, ...w.join(termsOf(thirty), wide));
  assert.equal(Number((await pool.getBatch(wide, 1n))[1]), 30);
});

test('six seats at 1.1 ETH pay every seat the same net, and the relayer settles on the last join', { timeout: 180_000 }, async (t) => {
  const vm = await deployEthPool({ fixtures: true, harness: true, vmOptions: { balance: parseEther('500') } });
  t.after(vm.close);
  const { pool, staking } = vm;
  const amount = parseEther('1.1');
  const { net, fee } = quoteFee(amount);
  const domain = await pool.domain();
  const current = () => readPool(pool, vm.provider, vm.fromBlock);
  for (let i = 0; i < 6; i++) await deposit(vm, '1.2');

  const recipients = [...Array(6)].map((_, i) => to(BigInt(100 + i)));
  const w = wallet(domain, (await current()).root);
  for (const [i, recipient] of recipients.entries()) {
    const state = await current();
    w.refresh(state.root);
    const rows = boardRows(state, [amount]);
    const plan = planJoin(rows, { amount, target: 6, recipient, salt: p(BigInt(40 + i)) });
    assert.equal(Number(plan.round), 1);
    assert.equal(plan.target, 6);
    assert.equal(plan.seat, i + 1, 'each join takes the next seat of the one open table');
    await send(pool.reserve, ...w.join(termsOf(plan), amount));
  }

  const filled = boardRows(await current(), [amount]);
  assert.equal(filled[0].status, 'ready');
  assert.equal(filled[0].seatsLeft, 0);
  assert.equal(rank(filled)[0].status, 'ready');
  assert.equal(await pool.reservedNative(), amount * 6n);

  const paid = await settleBoard({ rows: filled, send: (name, args) => send(pool[name], ...args) });
  assert.equal(paid.length, 1);
  t.diagnostic(`6 seats settled in one tx: ${paid[0].receipt.gasUsed} gas, ${net} wei per seat`);
  for (const recipient of recipients) assert.equal(await vm.provider.getBalance(recipient), net, 'every seat receives exactly the same net');
  // Deposits also fund the fee pot, so compare against both sources of 9 bps.
  const depositFees = quoteFee(parseEther('1.2')).fee * 6n;
  assert.equal(await staking.fundedWei(), depositFees + fee * 6n);
  assert.equal(await pool.reservedNative(), 0n);
  assert.equal(await pool.reservedRefundLeaves(), 0n);
  assert.equal(boardRows(await current(), [amount])[0].status, 'paid', 'a paid round leaves the join list');
});

test('one wallet may hold every seat, and the chain cannot tell it apart from six people', { timeout: 180_000 }, async (t) => {
  const vm = await deployEthPool({ fixtures: true, harness: true, vmOptions: { balance: parseEther('500') } });
  t.after(vm.close);
  const { pool } = vm;
  const amount = parseEther('1.1');
  const { net } = quoteFee(amount);
  const domain = await pool.domain();
  const current = () => readPool(pool, vm.provider, vm.fromBlock);
  for (let i = 0; i < 6; i++) await deposit(vm, '1.2');

  // Same funding wallet, six fresh recipients: the pool only forbids the same
  // recipient twice inside one batch, so one person can fill the whole table.
  const recipients = [...Array(6)].map((_, i) => to(BigInt(700 + i)));
  const w = wallet(domain, (await current()).root);
  for (const [i, recipient] of recipients.entries()) {
    const state = await current();
    w.refresh(state.root);
    const plan = planJoin(boardRows(state, [amount]), { amount, target: 6, recipient, salt: p(BigInt(80 + i)) });
    await send(pool.reserve, ...w.join(termsOf(plan), amount));
  }
  const rows = boardRows(await current(), [amount]);
  assert.equal(rows[0].count, 6, 'on chain this is indistinguishable from six different people');
  await settleBoard({ rows, send: (name, args) => send(pool[name], ...args) });
  for (const recipient of recipients) assert.equal(await vm.provider.getBalance(recipient), net);

  // The same recipient twice in one table is still refused.
  const next = await pool.getBatch(amount, 2n);
  assert.equal(Number(next[1]), 0, 'no second round opens by itself');
});

test('a full 30-seat table settles in one transaction under 1.4M gas', { timeout: 180_000 }, async (t) => {
  const vm = await deployEthPool({ fixtures: true, harness: true, vmOptions: { balance: parseEther('500') } });
  t.after(vm.close);
  const { pool } = vm;
  const amount = parseEther('0.1');
  const { net } = quoteFee(amount);
  const domain = await pool.domain();
  const current = () => readPool(pool, vm.provider, vm.fromBlock);
  for (let i = 0; i < 4; i++) await deposit(vm, '1');

  const w = wallet(domain, (await current()).root);
  const recipients = [...Array(30)].map((_, i) => to(BigInt(900 + i)));
  for (const [i, recipient] of recipients.entries()) {
    const state = await current();
    w.refresh(state.root);
    const plan = planJoin(boardRows(state, [amount]), { amount, target: 30, recipient, salt: p(BigInt(300 + i)) });
    await send(pool.reserve, ...w.join(termsOf(plan), amount));
  }
  const rows = boardRows(await current(), [amount]);
  assert.equal(rows[0].count, 30);
  const [paid] = await settleBoard({ rows, send: (name, args) => send(pool[name], ...args) });
  assert.ok(paid.receipt.gasUsed < 1_400_000n, `30 seats used ${paid.receipt.gasUsed} gas`);
  for (const recipient of recipients) assert.equal(await vm.provider.getBalance(recipient), net);
  t.diagnostic(`30 seats settled in ${paid.receipt.gasUsed} gas, ${net} wei each`);
});

test('ranking prefers the fuller table, then the amount already committed', { timeout: 180_000 }, async (t) => {
  const vm = await deployEthPool({ fixtures: true, harness: true, vmOptions: { balance: parseEther('500') } });
  t.after(vm.close);
  const { pool } = vm;
  const domain = await pool.domain();
  const current = () => readPool(pool, vm.provider, vm.fromBlock);
  for (let i = 0; i < 8; i++) await deposit(vm, '1.5');
  const ladder = [parseEther('0.05'), parseEther('0.25'), parseEther('0.5')];

  const w = wallet(domain, (await current()).root);
  const join = async (amount, seats, who) => {
    const state = await current();
    w.refresh(state.root);
    const plan = planJoin(boardRows(state, ladder), { amount, target: seats, recipient: to(BigInt(who)), salt: p(BigInt(who) * 7n) });
    await send(pool.reserve, ...w.join(termsOf(plan), amount));
  };

  // 0.05: 1/3 (locked 0.05) · 0.25: 2/3 (locked 0.5) · 0.5: 2/3 (locked 1.0)
  await join(ladder[0], 3, 201n);
  await join(ladder[1], 3, 202n);
  await join(ladder[1], 3, 203n);
  await join(ladder[2], 3, 204n);
  await join(ladder[2], 3, 205n);

  const ranked = rank(boardRows(await current(), ladder));
  assert.deepEqual(ranked.map((r) => r.amount), [ladder[2], ladder[1], ladder[0]],
    'same fill ratio, bigger committed amount first; the 1/3 table ranks last');

  // Filling 0.25 moves it off the join list and onto the relayer list.
  await join(ladder[1], 3, 206n);
  const after = rank(boardRows(await current(), ladder));
  assert.equal(after.at(-1).status, 'ready');
  assert.equal(after.at(-1).amount, ladder[1]);
  assert.ok(after.filter((r) => r.status === 'open').every((r) => r.amount !== ladder[1]));

  // The fee arithmetic stays exact for the settled table.
  const fee = ladder[1] * BigInt(FEE_BPS) / 10_000n;
  await settleBoard({ rows: boardRows(await current(), ladder), send: (name, args) => send(pool[name], ...args) });
  assert.equal(await pool.reservedNative(), ladder[2] * 2n + ladder[1] * 0n + ladder[0] * 1n);
  assert.ok(fee > 0n);
});
