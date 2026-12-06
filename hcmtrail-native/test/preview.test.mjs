// The lab server is the only path a browser has into the pool, so its transaction
// endpoint gets its own test: the browser sends a decimal chainId string while the
// server holds a BigInt, and that mismatch silently rejected every browser
// transaction once. Nothing else in the suite starts this server.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { Interface } from 'ethers';

const script = fileURLToPath(new URL('../../scripts/eth-pool-preview.mjs', import.meta.url));
const port = 4700 + (process.pid % 200);
const base = `http://127.0.0.1:${port}/api/ethereum`;

const get = async (path) => {
  const res = await fetch(`${base}/${path}`);
  assert.equal(res.status, 200, `GET ${path}`);
  return res.json();
};

test('the one-lab preview accepts the calldata the browser sends and folds its own tree', { timeout: 180_000 }, async (t) => {
  const child = spawn(process.execPath, [script, '--legacy-devnet'], {
    env: { ...process.env, PORT: String(port) }, stdio: ['ignore', 'pipe', 'pipe'],
  });
  let log = '';
  child.stdout.on('data', (chunk) => { log += chunk; });
  child.stderr.on('data', (chunk) => { log += chunk; });
  t.after(() => child.kill('SIGKILL'));

  const deadline = Date.now() + 90_000;
  while (!log.includes(`port ${port}`)) {
    if (child.exitCode !== null) assert.fail(`preview exited: ${log}`);
    if (Date.now() > deadline) assert.fail(`preview did not start: ${log}`);
    await new Promise((resolve) => setTimeout(resolve, 250));
  }

  const config = await get('config');
  const state = await get('state');
  assert.equal(config.chainId, '31337');
  assert.equal(state.pendingLeaves, '0', 'a fresh lab has nothing waiting to fold');
  assert.equal(state.publishedCount, state.leafCount);

  const iface = new Interface(config.abi);
  const post = (body) => fetch(`${base}/tx`, {
    method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body),
  });
  const calldata = (name, args) => iface.encodeFunctionData(name, args);
  const send = (data, value = '0') => post({ chainId: config.chainId, pool: config.pool, data, value });

  // commitRoot with nothing pending is a legal no-op, not a revert.
  const noop = await send(calldata('commitRoot', []));
  assert.equal(noop.status, 200, await noop.text());

  // A wrong chain, a wrong pool and a foreign selector are all refused.
  assert.equal((await post({ chainId: '1', pool: config.pool, data: calldata('commitRoot', []), value: '0' })).status, 409);
  assert.equal((await post({ chainId: config.chainId, pool: config.pool, data: '0x12345678', value: '0' })).status, 409);
  // Depositing below the minimum is refused by the pool itself.
  assert.equal((await send(calldata('deposit', [config.domainLeaf]), '1')).status, 409);

  // A deposit folds its own leaf: the root covers it in the same transaction.
  const deposit = await send(calldata('deposit', [config.domainLeaf]), String(10n ** 16n));
  assert.equal(deposit.status, 200, await deposit.text());
  const after = await get('state');
  assert.equal(BigInt(after.leafCount), BigInt(state.leafCount) + 1n);
  assert.equal(after.publishedCount, after.leafCount);
  assert.equal(after.pendingLeaves, '0');
  // The snapshot carries the leaves the prover needs, in index order.
  const snap = await get('snapshot');
  assert.equal(BigInt(snap.leaves.length), BigInt(snap.leafCount));
  assert.equal(BigInt(snap.publishedCount), BigInt(snap.leafCount), 'the folded root covers every leaf');
});
