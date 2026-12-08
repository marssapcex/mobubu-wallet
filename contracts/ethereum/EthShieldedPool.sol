// SPDX-License-Identifier: MIT
pragma solidity 0.8.24;

import {EthPoolState} from "./EthPoolState.sol";
import {EthPoolVerified} from "./EthPoolState.sol";
import {NativeStark} from "../vault/NativeStark.sol";

/// @notice Ethereum L1 only. There is no cross-chain route, no remote peer and no
/// packet transport in this contract: a note is spent to ETH on the chain where the
/// note lives. The lab profile accepts only the in-process chain ID 31337; public
/// chain IDs (mainnet, Sepolia) are rejected before any user funds exist.
contract EthShieldedPool is EthPoolVerified {
    constructor(uint256 chainId_, address stakeToken, address hasher, address prepare, address walk, address evaluator)
        NativeStark(prepare, walk, evaluator)
        EthPoolState(_local(chainId_), STARK_IMAGE, _pinnedHasher(hasher), stakeToken) {}

    function _local(uint256 chainId_) private view returns (uint256) {
        if (chainId_ != block.chainid || chainId_ != 31337) revert LegacyProfileLocalOnly();
        return chainId_;
    }
}
