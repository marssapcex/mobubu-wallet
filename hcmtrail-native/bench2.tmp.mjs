import { AbiCoder, getAddress, keccak256, toBeHex } from 'ethers';
const abiEncode = AbiCoder.defaultAbiCoder().encode.bind(AbiCoder.defaultAbiCoder());
import { deployEthPool } from './pool/local.mjs';
import { TX_GAS_CAP } from './testnet/networks.mjs';
import { directLeg, poolDomain, statement } from './pool/protocol.mjs';

const opts = { gasLimit: TX_GAS_CAP };
const p = (n) => toBeHex(n, 32);
const to = (n) => getAddress(toBeHex(n + 0xf0000n, 20));

const vm = await deployEthPool({ fixtures: true, harness: true });
const { pool, provider, staking } = vm;
const payer = pool.connect(await provider.getSigner(1));
const domain = await pool.domain();
let n = 1000n;
const leg = directLeg(to(1234n), 7_000n, staking.target);
const s = { root: await pool.currentRoot(), notBefore: 1_794_999_600n, nullifiers: [p(n++), p(n++)], change: [p(n++), p(n++)] };
const proof = keccak256(abiEncode(['uint256[]'], [statement(s, leg)]));

const dep = await (await pool.deposit(p(n++), { ...opts, value: 10n ** 17n })).wait();
console.log('deposit gas', dep.gasUsed.toString());
console.log('leaves', (await pool.leafCount()).toString());
const w = await (await payer.withdraw(proof, s, to(1234n), 7000n, opts)).wait();
console.log('withdraw gas (fake proof, no calldata)', w.gasUsed.toString());
console.log('leaves', (await pool.leafCount()).toString());
vm.close();
