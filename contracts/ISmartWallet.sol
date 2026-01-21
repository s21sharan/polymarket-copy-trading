// SPDX-License-Identifier: MIT
pragma solidity ^0.8.20;

/**
 * @title ISmartWallet
 * @notice Interface for smart wallet contracts that support session key authorization
 * 
 * This interface is used by the backend OnChainVerifier to check session key
 * authorization status on-chain.
 */
interface ISmartWallet {
    /**
     * @notice Check if a session key is authorized for this wallet
     * @param sessionKey The session key address to check
     * @return True if the session key is authorized, false otherwise
     */
    function isAuthorized(address sessionKey) external view returns (bool);
    
    /**
     * @notice Get the policy hash for a session key
     * @param sessionKey The session key address
     * @return The policy hash as bytes32, or 0 if not authorized
     */
    function getSessionKeyPolicy(address sessionKey) external view returns (bytes32);
    
    /**
     * @notice Get the expiry timestamp for a session key
     * @param sessionKey The session key address
     * @return The Unix timestamp when the session key expires, or 0 if not authorized
     */
    function getSessionKeyExpiry(address sessionKey) external view returns (uint256);
}
