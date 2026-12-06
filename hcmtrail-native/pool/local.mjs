import { Contract } from 'ethers';
import { TX_GAS_CAP } from '../testnet/networks.mjs';
import { compileVaults } from '../scripts/build-vault.mjs';
import { LOCAL_ID, localEvm } from '../test/local-evm.mjs';

const compiled = new Map();
function getArtifacts(fixtures, harness) {
  if (harness && !fixtures) throw new Error('Harness must be explicitly enabled in a test.');
  if (!compiled.has(fixtures)) compiled.set(fixtures, compileVaults({ fixtures, labToken: true }));
  return compiled.get(fixtures);
}

export async function deployNoteStack(deploy, artifacts) {
  const prep = await deploy(artifacts.prepare);
  const walk = await deploy(artifacts.walk, prep.target);
  const chunks = [];
  for (const code of artifacts.chunks) chunks.push((await deploy(artifacts.chunk, code)).target);
  const evaluator = await deploy(artifacts.evaluator, chunks);
  const hasher = await deploy(artifacts.poseidon);
  return [hasher.target, prep.target, walk.target, evaluator.target];
}

/// One Ethereum L1 lab VM, one pool, no peers. `harness` swaps the pinned STARK
/// verifier for the fake-proof fixture; only tests may ask for it.
export async function deployEthPool({ chainId = LOCAL_ID, fixtures = false, harness = false, vmOptions } = {}) {
  if (BigInt(chainId) !== LOCAL_ID) {
    throw new Error('The pool lab is Ethereum L1 only; no other chain is supported.');
  }
  const artifacts = getArtifacts(fixtures, harness);
  const vm = await localEvm(chainId, vmOptions);
  try {
    const deploy = (artifact, ...args) => vm.deploy(artifact, ...args, { gasLimit: TX_GAS_CAP });
    const token = await deploy(artifacts.hcmt, await vm.signer.getAddress());
    const stack = harness ? [] : await deployNoteStack(deploy, artifacts);
    const pool = harness
      ? await deploy(artifacts.poolHarness, token.target)
      : await deploy(artifacts.pool, BigInt(LOCAL_ID), token.target, ...stack);
    const staking = new Contract(await pool.feeStaking(), artifacts.staking.abi, vm.signer);
    const created = await pool.deploymentTransaction().wait();
    return { ...vm, artifacts, token, stack, pool, staking, fromBlock: created.blockNumber };
  } catch (e) {
    vm.close();
    throw e;
  }
}
