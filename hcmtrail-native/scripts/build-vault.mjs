import assert from 'node:assert/strict';
import { mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { getBytes, Interface, keccak256, ZeroAddress, ZeroHash } from 'ethers';
import { compileSolidity } from './compile.mjs';
import { requireEthPoolRelease } from '../pool/release-policy.mjs';

const root = new URL('../', import.meta.url);
const nonos = 'contracts/vendor/nonos';
const nb = `${nonos}/verifier/nb`;
const poolPath = 'contracts/ethereum/EthShieldedPool.sol';
const stakingPath = 'contracts/ethereum/EthFeeStaking.sol';
const hcmtPath = 'contracts/ethereum/HcmtToken.sol';
const poolFixture = 'test/fixtures/EthPoolFixture.sol';
const labTokenPath = 'test/fixtures/LabStakeToken.sol';
const labMessages = 'test/fixtures/LocalMessageTransport.sol';

function files(dir) {
  return readdirSync(new URL(`${dir}/`, root), { withFileTypes: true }).flatMap((e) => {
    const path = `${dir}/${e.name}`;
    return e.isDirectory() ? files(path) : e.name.endsWith('.sol') ? [path] : [];
  }).sort();
}

// Every 32-byte literal in the two pinning contracts must be the code hash of
// one of the helpers compiled above. A stale pin (e.g. after an optimiser
// change) then fails here, with a readable message, instead of surfacing as
// WrongStarkCode/WrongPoseidonCode during deployment in some test.
const pinnedSources = ['contracts/vault/NativeStark.sol', 'contracts/ethereum/EthPoolState.sol'];
function enforcePins(stark) {
  const hashes = new Set([stark(`${nb}/PrepareNb_A.sol`, 'PrepareNb_A'), stark(`${nb}/WalkNb_A.sol`, 'WalkNb_A'),
    stark(`${nb}/NbStraightEvaluatorAt.sol`, 'NbStraightEvaluatorAt'),
    stark(`${nonos}/PoseidonGoldilocks.sol`, 'PoseidonGoldilocks')].map((a) => keccak256(a.runtimeTemplate)));
  for (let i = 0; i < 3; i++) {
    hashes.add(keccak256(`0x${readFileSync(new URL(`${nonos}/chunk${i}.hex`, root), 'utf8').trim()}`));
  }
  for (const path of pinnedSources) {
    // STARK_IMAGE / STARK_PARAMS are protocol digests, not code hashes.
    const source = readFileSync(new URL(path, root), 'utf8').split('\n')
      .filter((line) => !/STARK_IMAGE|STARK_PARAMS/.test(line)).join('\n');
    for (const literal of source.match(/0x[0-9a-fA-F]{64}/g) ?? []) {
      assert(hashes.has(literal.toLowerCase()),
        `${path} pins ${literal}, which is not the code hash of the current STARK helper build`);
    }
  }
}

function enforceSize(a, args) {
  a.initWithArgsBytes = getBytes(a.bytecode).length + getBytes(new Interface(a.abi).encodeDeploy(args)).length;
  assert(a.initWithArgsBytes <= 49_152, 'ETH pool exceeds the EIP-3860 initcode limit');
  assert(getBytes(a.runtimeTemplate).length <= 24_576, 'ETH pool exceeds the EIP-170 runtime limit');
}

// Two optimiser profiles on purpose. The imported STARK helpers (prepare, walk,
// evaluator, Poseidon) keep `runs: 200` — the profile their code hashes are
// pinned at in NativeStark.sol / EthPoolState.sol, and the profile the measured
// withdraw gas belongs to. The pool itself is compiled at `runs: 1` because its
// runtime has to stay under EIP-170. Pins are literals, so the two profiles
// never mix inside one contract.
const starkPaths = [...files(nonos), 'contracts/vault/NativeStark.sol', 'contracts/vault/NativeNoteTree.sol',
  'contracts/vault/NativeNoteDeposits.sol'];

/// Close a small file set over its relative imports, so the pinned helpers can be
/// recompiled on their own instead of re-parsing every imported verifier shape.
function withImports(entries) {
  const seen = new Set();
  const walk = (path) => {
    if (seen.has(path)) return;
    const source = readFileSync(new URL(path, root), 'utf8');
    seen.add(path);
    for (const [, target] of source.matchAll(/import[^;]*?from\s*"([^"]+)"/g)) {
      walk(new URL(target, new URL(path, root)).pathname.replace(`${root.pathname}`, ''));
    }
  };
  entries.forEach(walk);
  return [...seen];
}

export function compileVaults({ fixtures = false, labToken = false } = {}) {
  const paths = [...starkPaths, stakingPath, hcmtPath, poolPath, 'contracts/ethereum/EthPoolState.sol',
    'contracts/ethereum/EthNetworkState.sol', 'contracts/ethereum/RollupMessageTransport.sol'];
  if (fixtures) paths.push(poolFixture);
  if (labToken || fixtures) paths.push(labTokenPath, labMessages);
  const meta = { metadata: { bytecodeHash: 'none' } };
  const outputs = { [poolPath]: ['EthShieldedPool'], [stakingPath]: ['EthFeeStaking'], [hcmtPath]: ['HcmtToken'] };
  if (fixtures) Object.assign(outputs, { [poolFixture]: ['EthPoolHarness', 'EthNetworkHarness', 'RejectEth'],
    [labTokenPath]: ['LabStakeToken', 'LabTaxedToken'] });
  if (labToken || fixtures) Object.assign(outputs, { [labMessages]: ['LocalMessageTransport', 'LocalArbMessageBridge', 'LocalArbMessageOutbox'] });
  if (labToken || fixtures) outputs[labTokenPath] ??= ['LabStakeToken'];
  const { artifact } = compileSolidity(paths, { settings: { ...meta, optimizer: { enabled: true, runs: 1 } }, outputs });
  const starkEntries = [`${nb}/PrepareNb_A.sol`, `${nb}/WalkNb_A.sol`, `${nb}/NbStraightEvaluatorAt.sol`,
    `${nonos}/verifier/shapes/CodeChunk.sol`, `${nonos}/PoseidonGoldilocks.sol`];
  const stark = compileSolidity(withImports(starkEntries), { settings: meta, outputs: {
    [starkEntries[0]]: ['PrepareNb_A'], [starkEntries[1]]: ['WalkNb_A'], [starkEntries[2]]: ['NbStraightEvaluatorAt'],
    [starkEntries[3]]: ['Chunk'], [starkEntries[4]]: ['PoseidonGoldilocks'] } }).artifact;
  enforcePins(stark);
  const pool = artifact(poolPath, 'EthShieldedPool');
  const staking = artifact(stakingPath, 'EthFeeStaking');
  const hcmt = artifact(hcmtPath, 'HcmtToken');
  enforceSize(pool, [31337, ...Array(5).fill(ZeroAddress), [ZeroHash, Array(3).fill(ZeroAddress), Array(4).fill(ZeroAddress)]]);
  enforceSize(staking, [ZeroAddress]);
  enforceSize(hcmt, [ZeroAddress]);
  return {
    pool, staking, hcmt,
    prepare: stark(`${nb}/PrepareNb_A.sol`, 'PrepareNb_A'),
    walk: stark(`${nb}/WalkNb_A.sol`, 'WalkNb_A'),
    evaluator: stark(`${nb}/NbStraightEvaluatorAt.sol`, 'NbStraightEvaluatorAt'),
    chunk: stark(`${nonos}/verifier/shapes/CodeChunk.sol`, 'Chunk'),
    chunks: Array.from({ length: 3 }, (_, i) => `0x${readFileSync(new URL(`${nonos}/chunk${i}.hex`, root), 'utf8').trim()}`),
    poseidon: stark(`${nonos}/PoseidonGoldilocks.sol`, 'PoseidonGoldilocks'),
    ...((labToken || fixtures) && {
      labToken: artifact(labTokenPath, 'LabStakeToken'),
      labMessenger: artifact(labMessages, 'LocalMessageTransport'),
      labBridge: artifact(labMessages, 'LocalArbMessageBridge'),
      labOutbox: artifact(labMessages, 'LocalArbMessageOutbox'),
    }),
    ...(fixtures && {
      poolHarness: artifact(poolFixture, 'EthPoolHarness'), networkHarness: artifact(poolFixture, 'EthNetworkHarness'), reject: artifact(poolFixture, 'RejectEth'),
      taxedToken: artifact(labTokenPath, 'LabTaxedToken'),
    }),
  };
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const [mode, extra] = process.argv.slice(2);
  const lab = '--pool-legacy-devnet';
  if (!extra && [undefined, '--pool', '--pool-256'].includes(mode)) requireEthPoolRelease();
  if (extra || ![lab, '--pins'].includes(mode)) {
    throw new Error('Usage: node scripts/build-vault.mjs [--pool-legacy-devnet | --pins] (test ETH only).');
  }
  const { prepare, walk, evaluator, chunk, chunks, poseidon, pool, staking, hcmt } = compileVaults();
  if (mode === '--pins') {
    console.log(JSON.stringify(Object.fromEntries(Object.entries({ prepare, walk, evaluator, poseidon }).map(([key, a]) =>
      [key, { hash: keccak256(a.runtimeTemplate), bytes: getBytes(a.runtimeTemplate).length, immutables: a.immutableReferences }])), null, 2));
  } else {
    const dir = new URL('build/eth-pool/', root);
    mkdirSync(dir, { recursive: true });
    const a = { PrepareNb_A: prepare, WalkNb_A: walk, NbStraightEvaluatorAt: evaluator, Chunk: chunk,
      EvaluatorChunks: chunks, PoseidonGoldilocks: poseidon, EthShieldedPool: pool, EthFeeStaking: staking, HcmtToken: hcmt };
    for (const [name, artifact] of Object.entries(a)) {
      writeFileSync(new URL(`${name}.json`, dir), `${JSON.stringify(artifact, null, 2)}\n`);
    }
    console.log(`Built ETH pool + staking for local lab only: ${pool.initWithArgsBytes} B pool initcode+args, ` +
      `${getBytes(pool.runtimeTemplate).length} B pool runtime, ${getBytes(staking.runtimeTemplate).length} B staking runtime. No deployment.`);
  }
}
