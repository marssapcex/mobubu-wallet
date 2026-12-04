#!/usr/bin/env node
// Small command line front end. Everything it prints comes from the same modules
// the web app uses, so the numbers cannot drift from pool/protocol.mjs.
import { existsSync, statSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { Contract, formatEther, getAddress, JsonRpcProvider, parseEther } from 'ethers';
import {
  FEE_BPS, MAX_TARGET, MIN_DEPOSIT, MIN_TARGET, decodeNoteKey, encodeNoteKey, poolDomain, privateBackup,
  readBackup, splitDeposit,
} from './protocol.mjs';
import * as codec from '../testnet/notes.mjs';
import { DEFAULT_LADDER, boardRows, describe } from './board.mjs';
import { readPool } from './view.mjs';

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const PROVER = resolve(ROOT, 'build/eth-pool/prover.wasm');
const PINS = resolve(ROOT, 'scripts/check-stark-pins.mjs');

// Only what a read-only client needs; the CLI never signs a transaction.
const POOL_ABI = [
  'function shieldedNative() view returns (uint256)',
  'function reservedNative() view returns (uint256)',
  'function currentRoot() view returns (bytes32)',
  'function leafCount() view returns (uint64)',
  'function getBatch(uint256 amount, uint64 round) view returns (uint64, uint8, uint8, bool)',
  'event BatchOpened(uint256 indexed amount, uint64 indexed round, uint8 target, uint64 expiresAt)',
  'event TicketQueued(uint256 indexed amount, uint64 indexed round, bytes32 indexed ticket)',
  'event BatchPaid(uint256 indexed amount, uint64 indexed round, uint8 count, uint256 total, uint256 fee)',
  'event LeafAppended(uint64 indexed index, bytes32 indexed commitment)',
  'event NullifiersSpent(bytes32 indexed first, bytes32 indexed second)',
  'event PartReserved(bytes32 indexed ticket, bytes32 indexed nullifier, uint64 value, bytes32 refundLeaf)',
  'event Refunded(bytes32 indexed nullifier, bytes32 indexed leaf, uint64 index, uint64 value)',
];

const HELP = `hcmtrail — CLI cho HCMTrail ETH Vault V3 (lab)

  hcmtrail quote <eth>                        chia một khoản nạp thành note và phí 9 bps
  hcmtrail note --amount <eth> --chain-id <id> --pool <0x..>
                                              sinh note mới (offline) và in khóa hceth3
  hcmtrail check --key <hceth3...> --chain-id <id> --pool <0x..>
                                              kiểm tra khóa note thuộc đúng pool
  hcmtrail status --rpc <url> --pool <0x..>   đọc trạng thái pool qua RPC
  hcmtrail board --rpc <url> --pool <0x..> [--amount 1.1]
                                              bảng rút công khai, xếp theo độ đầy
  hcmtrail seats                              giới hạn số người mỗi bảng
  hcmtrail prover                             prover.wasm có sẵn hay phải build
  hcmtrail pins                               kiểm tra pin của zk-STARK
  hcmtrail --help

Nạp/rút cần prover.wasm và ví; dùng apps/eth-pool hoặc pool/*.mjs cho đường đó.
Thoát: 0 thành công · 1 lỗi · 2 sai cú pháp.`;

function args(argv) {
  const flags = {};
  const rest = [];
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a.startsWith('--')) {
      const [k, inline] = a.slice(2).split('=');
      if (inline !== undefined) flags[k] = inline;
      else if (argv[i + 1] !== undefined && !argv[i + 1].startsWith('--')) flags[k] = argv[++i];
      else flags[k] = true;
    } else rest.push(a);
  }
  return { flags, rest };
}

const fail = (message) => { console.error(`lỗi: ${message}`); process.exit(1); };
const usage = (message) => { console.error(`lỗi: ${message}\n`); console.error(HELP); process.exit(2); };

function poolContext(flags) {
  const chainId = flags['chain-id'];
  const pool = flags.pool;
  if (!chainId) usage('thiếu --chain-id');
  if (!pool) usage('thiếu --pool');
  const address = /^0x[0-9a-fA-F]{40}$/.test(String(pool)) ? getAddress(String(pool)) : usage('--pool phải là địa chỉ 0x 40 ký tự');
  const context = { chainId: String(chainId), pool: address, domain: poolDomain(String(chainId), address) };
  return context;
}

const commands = {
  quote(argv) {
    const { rest } = args(argv);
    const amount = rest[0] ?? usage('cần số ETH, ví dụ: hcmtrail quote 0.25');
    let gross;
    try { gross = parseEther(amount); } catch { usage(`không đọc được số ETH "${amount}"`); }
    if (gross < MIN_DEPOSIT) fail(`nạp tối thiểu ${formatEther(MIN_DEPOSIT)} ETH`);
    const groups = splitDeposit(gross, codec);
    const fee = groups.reduce((sum, g) => sum + g.fee, 0n);
    const notes = groups.flatMap((g) => g.notes);
    console.log(`nạp      ${formatEther(gross)} ETH`);
    console.log(`phí      ${formatEther(fee)} ETH (${Number(FEE_BPS) / 100}%)`);
    console.log(`vào pool ${formatEther(gross - fee)} ETH`);
    console.log(`giao dịch ${groups.length} · note ${notes.length} · lớn nhất ${formatEther(notes.reduce((m, n) => n.value > m ? n.value : m, 0n))} ETH`);
    for (const [i, g] of groups.entries()) {
      console.log(`  tx ${i + 1}: ${formatEther(g.gross)} ETH → ${g.notes.map((n) => formatEther(n.value)).join(' + ')} (phí ${g.fee} wei)`);
    }
  },

  note(argv) {
    const { flags } = args(argv);
    const amount = flags.amount ?? usage('thiếu --amount');
    const ctx = poolContext(flags);
    let gross;
    try { gross = parseEther(String(amount)); } catch { usage(`không đọc được số ETH "${amount}"`); }
    if (gross < MIN_DEPOSIT) fail(`nạp tối thiểu ${formatEther(MIN_DEPOSIT)} ETH`);
    const groups = splitDeposit(gross, codec);
    const notes = groups.flatMap((g) => g.notes);
    const key = encodeNoteKey(privateBackup(ctx, notes));
    const restored = readBackup(decodeNoteKey(key), ctx, codec);
    if (restored.notes.length !== notes.length) fail('khóa vừa sinh không đọc lại được');
    console.error(`note ${notes.length} · pool ${ctx.pool} · chain ${ctx.chainId}`);
    console.error(`tổng ${formatEther(notes.reduce((s, n) => s + n.value, 0n))} ETH sau phí · cất khóa này, ai có nó có tiền`);
    console.log(key);
  },

  check(argv) {
    const { flags } = args(argv);
    const key = flags.key ?? usage('thiếu --key');
    const ctx = poolContext(flags);
    const data = decodeNoteKey(String(key));
    const { notes, refunds } = readBackup(data, ctx, codec);
    console.log(`hợp lệ: ${notes.length} note, ${refunds.length} bản hoàn · ${formatEther(notes.reduce((s, n) => s + n.value, 0n))} ETH`);
  },

  async status(argv) {
    const { flags } = args(argv);
    const rpc = flags.rpc ?? usage('thiếu --rpc');
    const pool = flags.pool ?? usage('thiếu --pool');
    if (!/^0x[0-9a-fA-F]{40}$/.test(String(pool))) usage('--pool phải là địa chỉ 0x 40 ký tự');
    const provider = new JsonRpcProvider(String(rpc));
    const c = new Contract(getAddress(String(pool)), [
      'function shieldedNative() view returns (uint256)',
      'function leafCount() view returns (uint64)',
      'function currentRoot() view returns (bytes32)',
      'function ROOT_HISTORY() view returns (uint256)',
    ], provider);
    const [shielded, leaves, root, history] = await Promise.all(
      [c.shieldedNative(), c.leafCount(), c.currentRoot(), c.ROOT_HISTORY()]);
    // Wei and ETH side by side: the pool never rounds, so the CLI must not either.
    console.log(`pool           ${getAddress(String(pool))} (chain ${(await provider.getNetwork()).chainId})`);
    console.log(`shieldedNative ${shielded} wei \u00b7 ${formatEther(shielded)} ETH`);
    console.log(`leafCount      ${leaves}`);
    console.log(`currentRoot    ${root}`);
    console.log(`ROOT_HISTORY   ${history} root gần nhất được chấp nhận cho proof`);
  },

  async board(argv) {
    const { flags } = args(argv);
    const rpc = flags.rpc ?? usage('thiếu --rpc');
    const pool = flags.pool ?? usage('thiếu --pool');
    if (!/^0x[0-9a-fA-F]{40}$/.test(String(pool))) usage('--pool phải là địa chỉ 0x 40 ký tự');
    const ladder = flags.amount ? String(flags.amount).split(',').map((eth) => parseEther(eth.trim())) : DEFAULT_LADDER;
    const provider = new JsonRpcProvider(String(rpc));
    const c = new Contract(getAddress(String(pool)), POOL_ABI, provider);
    const state = await readPool(c, provider, Number(flags.from ?? 0));
    // Same rule the wallet uses: fuller tables first, then the amount already committed.
    console.log(describe(boardRows(state, ladder)));
    console.log(`\nshielded ${formatEther(state.shielded)} ETH · reserved ${formatEther(state.reserved)} ETH · block ${state.block}`);
  },

  seats() {
    console.log(`mỗi bảng: ${MIN_TARGET}..${MAX_TARGET} người, cùng một mệnh giá, cùng net, cùng 35k gas mỗi người`);
  },

  prover() {
    if (!existsSync(PROVER)) {
      console.log('chưa có prover.wasm');
      console.log('build: rustc 1.88.0 + wasm32-unknown-unknown → npm run build:pool:legacy:wasm');
      process.exit(1);
    }
    const { size } = statSync(PROVER);
    console.log(`prover.wasm ${size} B tại ${PROVER}`);
  },

  pins() {
    const run = spawnSync(process.execPath, [PINS], { stdio: 'inherit', cwd: ROOT });
    process.exit(run.status ?? 1);
  },
};

const [command, ...rest] = process.argv.slice(2);
if (!command || command === '--help' || command === '-h' || command === 'help') {
  console.log(HELP);
  process.exit(0);
}
const run = commands[command];
if (!run) usage(`không có lệnh "${command}"`);
await run(rest);
