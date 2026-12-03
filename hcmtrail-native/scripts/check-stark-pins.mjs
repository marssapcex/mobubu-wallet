#!/usr/bin/env node
// Kiểm tra phần zk-STARK đang ghim trong repo, không cần cargo/forge.
//
//   node scripts/check-stark-pins.mjs
//
// Nó trả lời đúng một câu hỏi: "phần zk-STARK mà repo này phụ thuộc có còn khớp với
// bản đã đối chiếu upstream hay không, và prover đã build chưa?" Mọi giá trị dưới đây
// lấy từ NON-OS/L1-Shield@9d17ad96 và NON-OS/STARKs@a47d23ae (xem docs/HANDOFF-STARK.md).
import { createHash } from 'node:crypto';
import { readFileSync, existsSync, statSync } from 'node:fs';

const ROOT = new URL('..', import.meta.url).pathname;

// sha256 của bản đã so khớp byte-for-byte với upstream.
const PINS = new Map([
  ['contracts/vendor/nonos/chunk0.hex', '7097bd9712dc26356aa25fc62a195cf3783b2eff9431300bfdc13c6a9793ecd1'],
  ['contracts/vendor/nonos/chunk1.hex', 'cf67feac6e3705dadc8ce42ace4bb472532de90ab55d5193763225a73def76af'],
  ['contracts/vendor/nonos/chunk2.hex', '599369fe67b6c94d21533448a00c8a534eb16ba34c5221e9f0b187ea224eb757'],
  ['contracts/vendor/nonos/PoseidonGoldilocks.sol', 'c6672274872659e9196ca099ff1c005d190fe2965c25e4032a727ca5686fa8ec'],
  ['contracts/vendor/nonos/StarkProofReader.sol', '8c69f4a8648f3a63d2ea600b493fa7f3ad97d56d69140fa7dea1996193e8013e'],
]);

// Bộ spec của statement: chương trình đã biên dịch (program/image/blob) + một vector thật
// (request + publics + proof). Cùng commit, cùng license MIT.
const SPEC = new Map([
  ['contracts/vendor/nonos/spec/not-before/params.json', '947949b51652ad17434b874d66202ce6be0a38bcfcf31fe9df92f522965172c5'],
  ['contracts/vendor/nonos/spec/not-before/meta.json', 'ce7da4ef52148d7d7c9cabd579100b04344a665ef92f55a18fd5b6271434bc67'],
  ['contracts/vendor/nonos/spec/not-before/image.bin', 'a4af0b6cbdaad16561d1af8727b9a022519b39a210aeffab47e5162ad0dbd80a'],
  ['contracts/vendor/nonos/spec/not-before/program.bin', 'bb55bd1a49ad91927409e51ee722d920191d2a200da9cfb0611eb9522873f600'],
  ['contracts/vendor/nonos/spec/not-before/blob0.bin', '3f7d650f75438164085b5d0ea6e615b6f8fa082e0150e7c537ac68a99decba7a'],
  ['contracts/vendor/nonos/spec/not-before/blob1.bin', 'c4b7535ca1719d9447cf8b36917ae98045f3ce40e7d905d9c2217ee3b60c47d1'],
  ['contracts/vendor/nonos/spec/not-before/transfer-eth-shape1/request.json',
    '87441ba29aac617e9533312f59fcdc5ab2d41d42977fbd4bb9214e8ebab5f3d0'],
  ['contracts/vendor/nonos/spec/not-before/transfer-eth-shape1/publics.json',
    '8624c1ad0f5977b33a6b302fe2692bd4374ba0e89fd569c553f72ebc42eb64c4'],
  ['contracts/vendor/nonos/spec/not-before/transfer-eth-shape1/proof.bin',
    'bbc1ef913a239a2c496c860e415fad0dd5c330ddf4a72b89e2a7890a3bc678dd'],
]);

const IDENTITY = [
  ['STARK_IMAGE', '0x4364151e9f54797f3bbf9c8d28465f5a7dcf8ca1aafa9c9b48eb43cedf4e2429',
    'PRODUCTION_IMAGE_HASH trong L1-Shield/deployments/sepolia.env'],
  ['STARK_PARAMS', '0xccba76ed5748b5ee54dfd62935fd1d10998b5c0f84e35a9dc899905cfb1eadb5',
    '"A" trong L1-Shield/spec/not-before/params.json'],
];

const PROVER = 'build/eth-pool/prover.wasm';
const PROVER_BYTES = 768237; // bản build đã đo trong phiên này

let failures = 0;
const line = (cols) => console.log(cols.map((c, i) => c.padEnd([44, 20, 10][i] ?? 0)).join(' '));

console.log('== Chương trình verifier (circuit đã biên dịch, chia 3 chunk vì EIP-170)\n');
line(['file', 'sha256', 'kết quả']);
for (const [rel, want] of PINS) {
  const at = `${ROOT}${rel}`;
  if (!existsSync(at)) { line([rel, '-', 'THIẾU']); failures++; continue; }
  const got = createHash('sha256').update(readFileSync(at)).digest('hex');
  const ok = got === want;
  if (!ok) failures++;
  line([rel, got.slice(0, 12), ok ? 'KHỚP' : 'SAI']);
}

console.log('\n== Bộ spec của statement (chương trình + vector thật)\n');
for (const [rel, want] of SPEC) {
  const at = `${ROOT}${rel}`;
  if (!existsSync(at)) { line([rel.replace('contracts/vendor/nonos/spec/not-before/', 'spec/'), '-', 'THIẾU']); failures++; continue; }
  const got = createHash('sha256').update(readFileSync(at)).digest('hex');
  const ok = got === want;
  if (!ok) failures++;
  line([rel.replace('contracts/vendor/nonos/spec/not-before/', 'spec/'), got.slice(0, 12), ok ? 'KHỚP' : 'SAI']);
}

console.log('\n== Vector: 37 word công khai phải khớp request (scalar + fee recipient)\n');
{
  const base = `${ROOT}contracts/vendor/nonos/spec/not-before/transfer-eth-shape1/`;
  const pubs = JSON.parse(readFileSync(`${base}publics.json`, 'utf8')).publics.map(BigInt);
  const req = JSON.parse(readFileSync(`${base}request.json`, 'utf8'));
  const checks = [
    ['số word = 37', pubs.length === 37],
    ['word 24 = public_amount', pubs[24] === BigInt(req.public_amount)],
    ['word 25 = fee', pubs[25] === BigInt(req.fee)],
    ['word 26 = asset_id', pubs[26] === BigInt(req.asset_id)],
    ['word 27 = clearing_price', pubs[27] === BigInt(req.clearing_price)],
    ['word 36 = not_before', pubs[36] === BigInt(req.not_before)],
    ['not_before trên lưới 600s', BigInt(req.not_before) % 600n === 0n],
    ['word 32..35 = fee_recipient (4 limb 48 bit)', (() => {
      let v = 0n;
      for (let i = 3; i >= 0; i--) v = (v << 48n) | pubs[32 + i];
      return v.toString(16).padStart(40, '0') === BigInt(req.fee_recipient).toString(16).padStart(40, '0');
    })()],
  ];
  for (const [what, ok] of checks) {
    if (!ok) failures++;
    console.log(`  ${ok ? 'KHỚP' : 'SAI'}  ${what}`);
  }
  console.log('  (digest được circuit mã hoá theo vùng Fp nội bộ, không phải phép dịch 64 bit');
  console.log('   của hợp đồng; thứ tự word phía hợp đồng đã được đường thật `npm run');
  console.log('   test:pool:key` xác nhận: verifier thật nhận proof thật.)');
}

console.log('\n== Danh tính bị ghim trong NativeStark (không phải comment)\n');
const stark = readFileSync(`${ROOT}contracts/vault/NativeStark.sol`, 'utf8');
for (const [name, value, why] of IDENTITY) {
  const ok = stark.includes(value.slice(2).length === 64 ? value : value);
  if (!ok) failures++;
  console.log(`${name}: ${ok ? 'KHỚP' : 'SAI'}  (${why})`);
}

console.log('\n== Prover (phần DUY NHẤT không nằm trong git)\n');
if (existsSync(`${ROOT}${PROVER}`)) {
  const size = statSync(`${ROOT}${PROVER}`).size;
  const digest = createHash('sha256').update(readFileSync(`${ROOT}${PROVER}`)).digest('hex');
  console.log(`${PROVER}: ${size} B (kỳ vọng ${PROVER_BYTES}), sha256 ${digest.slice(0, 16)}`);
  if (size !== PROVER_BYTES) console.log('  cảnh báo: khác kích thước bản đã đo');
} else {
  console.log(`${PROVER}: CHƯA CÓ — cần rustc 1.88.0 + target wasm32-unknown-unknown`);
  console.log('  bash scripts/build-pool-wasm.sh --legacy-devnet');
  console.log('  (build/ bị .gitignore, nên prover không đi theo repo — đây là lý do');
  console.log('   `npm run test:pool:key` sẽ hỏng trên máy chưa build wasm.)');
}

console.log(failures === 0 ? '\nKết luận: mọi pin đã đối chiếu đều khớp.' : `\nKết luận: ${failures} mục lệch.`);
process.exit(failures === 0 ? 0 : 1);
