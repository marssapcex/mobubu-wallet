// F-7: the note tree keeps a bounded ring of recent roots, so a proof cannot be
// replayed against a root that has scrolled out of the window.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { getAddress, id, keccak256, parseEther, toBeHex } from 'ethers';
import { deployEthPool } from '../pool/local.mjs';
import { ETH, abi, directLeg, quoteFee, statement } from '../pool/protocol.mjs';
import * as codec from '../testnet/notes.mjs';
import { TX_GAS_CAP } from '../testnet/networks.mjs';

const { openNote } = codec;
// MIN_DEPOSIT is 0.01 ETH; keep a little headroom for the 9 bps fee.
const HALF = parseEther('0.02');
const opts = { gasLimit: TX_GAS_CAP };
const p = (n) => toBeHex(n, 32);
const to = (n) => getAddress(toBeHex(n + 0xf0000n, 20));
const has = (name) => (error) => error.revert?.name === name || error.data?.startsWith(id(`${name}()`).slice(0, 10));

function mock(domain, root) {
  let n = 1000n;
  const notBefore = 1_794_999_600n;
  const spend = () => ({ root, notBefore, nullifiers: [p(n++), p(n++)], change: [p(n++), p(n++)] });
  const proof = (s, leg) => keccak256(abi.encode(['uint256[]'], [statement(s, leg)]));
  return { spend, proof };
}

test('root ring keeps exactly the last ROOT_HISTORY roots and reports expiry', { timeout: 300_000 }, async (t) => {
  const vm = await deployEthPool({ fixtures: true, vmOptions: { balance: parseEther('500') } });
  t.after(vm.close);
  const { pool } = vm;
  const history = Number(await pool.ROOT_HISTORY());
  assert.equal(history, 100);

  const deposit = async () => {
    const note = openNote(ETH, quoteFee(HALF).net);
    await (await pool.deposit(note.ownerCommit, { ...opts, value: HALF })).wait();
    return pool.currentRoot();
  };

  const roots = [await deposit()];             // root at ring slot 1
  assert.equal(await pool.isKnownRoot(roots[0]), true);
  for (let i = 1; i < history; i++) roots.push(await deposit());
  // Ring holds slots 1..99 then wraps to 100 publishes: roots[0] must still be live.
  assert.equal(await pool.isKnownRoot(roots[0]), true, 'oldest live root must stay known');
  roots.push(await deposit());                 // 101st publish evicts roots[0]
  assert.equal(await pool.isKnownRoot(roots[0]), false, 'evicted root must be unknown');
  assert.equal(await pool.isKnownRoot(roots[1]), true, 'root inside the window stays known');
  assert.equal(await pool.isKnownRoot(await pool.currentRoot()), true);
  assert.equal(await pool.isKnownRoot(p(0xdeadn)), false);
  // The ring wraps by design: 100 deposits after the constructor fill slots 1..99
  // then 0, so the window slides without ever growing storage.
});

test('a proof built on an evicted root is rejected with UnknownRoot', { timeout: 300_000 }, async (t) => {
  const vm = await deployEthPool({ fixtures: true, harness: true, vmOptions: { balance: parseEther('500') } });
  t.after(vm.close);
  const { pool, staking } = vm;
  const value = HALF;
  const note = openNote(ETH, quoteFee(value).net);
  await (await pool.deposit(note.ownerCommit, { ...opts, value })).wait();
  const stale = await pool.currentRoot();
  const domain = await pool.domain();

  // Scroll the stale root out of the window.
  for (let i = 0; i < Number(await pool.ROOT_HISTORY()); i++) {
    const n = openNote(ETH, quoteFee(value).net);
    await (await pool.deposit(n.ownerCommit, { ...opts, value })).wait();
  }
  assert.equal(await pool.isKnownRoot(stale), false);

  const amount = 1_000n;
  const { spend, proof } = mock(domain, stale);
  const s = spend();
  const leg = directLeg(to(4321n), amount, staking.target);
  await assert.rejects(pool.withdraw.staticCall(proof(s, leg), s, to(4321n), amount), has('UnknownRoot'));

  // The same proof shape is accepted once it targets a live root.
  const fresh = mock(domain, await pool.currentRoot());
  const s2 = fresh.spend();
  const leg2 = directLeg(to(4321n), amount, staking.target);
  await (await pool.withdraw(fresh.proof(s2, leg2), s2, to(4321n), amount, opts)).wait();
  assert.equal(await vm.provider.getBalance(to(4321n)), leg2.amount);
});
