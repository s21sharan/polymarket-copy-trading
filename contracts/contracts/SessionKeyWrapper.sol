// SPDX-License-Identifier: MIT
pragma solidity ^0.8.20;

import "./ISmartWallet.sol";
import "./SessionKeyModule.sol";

/**
 * @title SessionKeyWrapper
 * @notice A wrapper contract that makes a Safe wallet implement ISmartWallet directly
 * 
 * This contract can be deployed as a singleton and used to check session key
 * authorization for any Safe that has the SessionKeyModule enabled.
 * 
 * Alternative approach: Instead of deploying this, you can set SMART_WALLET_CONTRACT_ADDRESS
 * to the SessionKeyModule address and call it directly.
 */
contract SessionKeyWrapper is ISmartWallet {
    SessionKeyModule public immutable sessionKeyModule;
    
    constructor(address _sessionKeyModule) {
        sessionKeyModule = SessionKeyModule(_sessionKeyModule);
    }
    
    /**
     * @notice Check if a session key is authorized for a Safe wallet
     * @param safeAddress The Safe wallet address
     * @param sessionKey The session key address
     * @return True if authorized
     */
    function isAuthorizedForSafe(
        address safeAddress,
        address sessionKey
    ) external view returns (bool) {
        return sessionKeyModule.isAuthorized(safeAddress, sessionKey);
    }
    
    /**
     * @notice ISmartWallet interface - delegates to module
     * Note: This requires the Safe address to be passed as context
     * For direct Safe integration, use the module directly
     */
    function isAuthorized(address sessionKey) external view returns (bool) {
        // This won't work directly - need Safe address context
        // Use SessionKeyModule directly instead
        revert("Use SessionKeyModule.isAuthorized(safe, sessionKey)");
    }
    
    function getSessionKeyPolicy(address sessionKey) external view returns (bytes32) {
        revert("Use SessionKeyModule.getSessionKeyPolicy(safe, sessionKey)");
    }
    
    function getSessionKeyExpiry(address sessionKey) external view returns (uint256) {
        revert("Use SessionKeyModule.getSessionKeyExpiry(safe, sessionKey)");
    }
}
