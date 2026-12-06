// Ethereum L1 only. There is no Arbitrum, Base or any other lane: one chain,
// one pool, no packet transport, nothing to bridge. Everything below is an
// in-process EDR lab VM; nothing here is a public RPC or a deployment target.
export const ETHEREUM = 1n;            // the only product chain
export const LAB_CHAIN_ID = 31337n;    // EDR chain ID of the lab VM
export const LAB_LABEL = 'Ethereum L1';
export const SEPOLIA_CHAIN_ID = 11155111n; // used only to test that public IDs are rejected
export const TX_GAS_CAP = 1n << 24n;
export const GOLDILOCKS = 0xffffffff00000001n;
export const STARK_NOTE_LIMIT = GOLDILOCKS - 2n;
export const STARK_IMAGE = '0x4364151e9f54797f3bbf9c8d28465f5a7dcf8ca1aafa9c9b48eb43cedf4e2429';
export const STARK_PARAMS = '0xccba76ed5748b5ee54dfd62935fd1d10998b5c0f84e35a9dc899905cfb1eadb5';
