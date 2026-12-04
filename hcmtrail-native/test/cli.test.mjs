// The CLI is a thin shell over pool/protocol.mjs; these tests pin the contract a
// user sees: exit codes, that a generated key round-trips, and that the quote
// matches splitDeposit exactly (no rounding invented in the printer).
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { parseEther } from 'ethers';
import { MIN_DEPOSIT, decodeNoteKey, readBackup, splitDeposit } from '../pool/protocol.mjs';
import * as codec from '../testnet/notes.mjs';

const CLI = fileURLToPath(new URL('../pool/cli.mjs', import.meta.url));
const POOL = '0x1111111111111111111111111111111111111111';
const run = (...argv) => spawnSync(process.execPath, [CLI, ...argv], { encoding: 'utf8' });

test('quote prints the same split as splitDeposit, including the last wei', () => {
  const { status, stdout } = run('quote', '0.0521');
  assert.equal(status, 0);
  const groups = splitDeposit(parseEther('0.0521'), codec);
  const fee = groups.reduce((sum, g) => sum + g.fee, 0n);
  assert.match(stdout, new RegExp(`giao dịch ${groups.length} \\u00b7 note ${groups.flatMap((g) => g.notes).length}`));
  for (const g of groups) assert.match(stdout, new RegExp(`phí ${g.fee} wei`));
  assert.ok(fee > 0n);
  assert.equal(run('quote', '0.001').status, 1, 'below the 0.01 ETH minimum');
  assert.equal(run('quote', 'nope').status, 2, 'usage error');
});

test('note generates an hceth3 key that check reads back for the right pool', () => {
  const made = run('note', '--amount', '0.02', '--chain-id', '31337', '--pool', POOL);
  assert.equal(made.status, 0);
  const key = made.stdout.trim();
  assert.match(key, /^hceth3\.[A-Za-z0-9_-]+\.[0-9a-f]{16}$/);
  const data = decodeNoteKey(key);
  const restored = readBackup(data, {
    chainId: '31337', pool: POOL, domain: data.domain,
  }, codec);
  assert.equal(restored.notes.length, 1);
  assert.ok(restored.notes[0].value <= parseEther('0.02') && restored.notes[0].value >= MIN_DEPOSIT);

  const ok = run('check', '--key', key, '--chain-id', '31337', '--pool', POOL);
  assert.equal(ok.status, 0);
  assert.match(ok.stdout, /hợp lệ: 1 note/);

  const other = run('check', '--key', key, '--chain-id', '31339', '--pool', POOL);
  assert.equal(other.status, 1, 'a key is bound to one chain');
  assert.match(other.stderr, /pool hoặc phiên devnet khác/);
});

test('prover reports the wasm honestly instead of pretending it is bundled', () => {
  const { status, stdout } = run('prover');
  if (status === 0) assert.match(stdout, /prover\.wasm \d+ B/);
  else {
    assert.equal(status, 1);
    assert.match(stdout, /chưa có prover\.wasm/);
    assert.match(stdout, /rustc 1\.88\.0/);
  }
});

test('help and unknown commands use the documented exit codes', () => {
  const help = run();
  assert.equal(help.status, 0);
  assert.match(help.stdout, /hcmtrail quote/);
  assert.match(help.stdout, /Thoát: 0 thành công/);
  assert.equal(run('--help').stdout, help.stdout);

  const bogus = run('bogus');
  assert.equal(bogus.status, 2);
  assert.match(bogus.stderr, /không có lệnh "bogus"/);
  assert.match(bogus.stderr, /hcmtrail quote/, 'usage errors reprint the help');

  assert.equal(run('board').status, 2, 'board needs --rpc');
  assert.match(run('board').stderr, /thiếu --rpc/);
  assert.match(run('seats').stdout, /3\.\.30 người/);
  assert.equal(run('note', '--amount', '0.02').status, 2, 'missing --chain-id');
  assert.equal(run('note', '--amount', '0.02', '--chain-id', '1', '--pool', '0x12').status, 2);
});
