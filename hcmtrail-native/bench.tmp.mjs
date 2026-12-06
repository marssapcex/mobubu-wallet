import { readFileSync } from 'node:fs';
import { Contract } from 'ethers';
import { deployEthPool } from './pool/local.mjs';
import { TX_GAS_CAP } from './testnet/networks.mjs';


const opts = { gasLimit: TX_GAS_CAP };

const vm = await deployEthPool();
const { pool, provider } = vm;
const poseidon = await pool.poseidon();

// 1. raw hash2 cost
const h = new Contract(poseidon, ['function hash2(bytes32,bytes32) view returns (bytes32)'], await provider.getSigner(0));
const a = '0x' + '11'.repeat(32);
console.log('hash2 gas', (await h.hash2.estimateGas(a, a)).toString());

// 2. verifier-only gas with the committed upstream proof
const spec = new URL('./contracts/vendor/nonos/spec/not-before/transfer-eth-shape1/', import.meta.url);
const proof = '0x' + readFileSync(new URL('proof.bin', spec)).toString('hex');
const publics = [...readFileSync(new URL('publics.json', spec), 'utf8').matchAll(/\d+/g)].map((m) => BigInt(m[0]));
console.log('publics', publics.length);
const B = 40, HEAD_END = B + 5716, TAIL_START = HEAD_END + 19 * 384, TAIL_END = TAIL_START + 92;
const CLAIMS_START = TAIL_END + 19 * 368, CLAIMS_END = CLAIMS_START + 4 + 59 * 16 + 8;
const slice = (s, e) => '0x' + proof.slice(2 + s * 2, 2 + e * 2);
const head = slice(B, HEAD_END) + slice(TAIL_START, TAIL_END).slice(2);
const queries = slice(HEAD_END, TAIL_START) + slice(TAIL_END, CLAIMS_START).slice(2) + slice(CLAIMS_END, (proof.length - 2) / 2).slice(2);
const claims = slice(CLAIMS_START, CLAIMS_END);
const walk = await pool.starkWalk();
const evaluator = await pool.starkEvaluator();
const walkContract = new Contract(walk,
  ['function verifyWholeComposed(bytes head, bytes claims, bytes queries, uint256[] limbs, address evaluator) view returns (bool)'],
  await provider.getSigner(0));
const ok = await walkContract.verifyWholeComposed.staticCall(head, claims, queries, publics, evaluator);
console.log('verify ok?', ok);
console.log('verifier gas (estimate)', (await walkContract.verifyWholeComposed.estimateGas(head, claims, queries, publics, evaluator)).toString());
vm.close();
