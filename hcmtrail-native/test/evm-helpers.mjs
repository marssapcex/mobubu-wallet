import { TX_GAS_CAP } from '../testnet/networks.mjs';

export const opts = { gasLimit: TX_GAS_CAP };
export const sent = async (method, ...args) => (await method(...args, opts)).wait();
