// SPDX-License-Identifier: MIT
pragma solidity ^0.8.20;

// Import Safe contracts
// For @safe-global/safe-contracts v1.x:
import "@safe-global/safe-contracts/contracts/base/ModuleManager.sol";
import "@safe-global/safe-contracts/contracts/base/Module.sol";

/**
 * @title SessionKeyModule
 * @notice A Safe module that enables session key authorization for copy trading.
 * 
 * This module allows a Safe wallet to authorize session keys that can sign
 * orders on behalf of the Safe, with policy-based restrictions and expiry.
 * 
 * The module must be enabled on the Safe wallet before use.
 */
contract SessionKeyModule is Module {
    // Mapping: Safe address => session key address => SessionKeyInfo
    mapping(address => mapping(address => SessionKeyInfo)) public sessionKeys;
    
    // Mapping: Safe address => session key address => bool (for quick lookup)
    mapping(address => mapping(address => bool)) public isAuthorized;
    
    struct SessionKeyInfo {
        bytes32 policyHash;      // Hash of the session key policy
        uint256 expiry;          // Unix timestamp when the key expires
        bool revoked;           // Whether the key has been revoked
    }
    
    event SessionKeyAuthorized(
        address indexed safe,
        address indexed sessionKey,
        bytes32 policyHash,
        uint256 expiry
    );
    
    event SessionKeyRevoked(
        address indexed safe,
        address indexed sessionKey
    );
    
    /**
     * @notice Authorize a session key for this Safe
     * @param sessionKey The address of the session key to authorize
     * @param policyHash The hash of the session key policy (SHA-256 of JSON)
     * @param expiry The Unix timestamp when the session key expires
     */
    function authorizeSessionKey(
        address sessionKey,
        bytes32 policyHash,
        uint256 expiry
    ) external {
        address safe = msg.sender;
        
        // Verify this module is enabled on the Safe
        require(
            ModuleManager(safe).isModuleEnabled(address(this)),
            "SessionKeyModule: Module not enabled on Safe"
        );
        
        // Verify expiry is in the future
        require(expiry > block.timestamp, "SessionKeyModule: Expiry must be in the future");
        
        // Verify session key is not zero address
        require(sessionKey != address(0), "SessionKeyModule: Invalid session key address");
        
        // Store session key info
        sessionKeys[safe][sessionKey] = SessionKeyInfo({
            policyHash: policyHash,
            expiry: expiry,
            revoked: false
        });
        
        isAuthorized[safe][sessionKey] = true;
        
        emit SessionKeyAuthorized(safe, sessionKey, policyHash, expiry);
    }
    
    /**
     * @notice Revoke a session key
     * @param sessionKey The address of the session key to revoke
     */
    function revokeSessionKey(address sessionKey) external {
        address safe = msg.sender;
        
        require(
            ModuleManager(safe).isModuleEnabled(address(this)),
            "SessionKeyModule: Module not enabled on Safe"
        );
        
        require(
            isAuthorized[safe][sessionKey],
            "SessionKeyModule: Session key not authorized"
        );
        
        sessionKeys[safe][sessionKey].revoked = true;
        isAuthorized[safe][sessionKey] = false;
        
        emit SessionKeyRevoked(safe, sessionKey);
    }
    
    /**
     * @notice Check if a session key is authorized and valid
     * @param safe The Safe wallet address
     * @param sessionKey The session key address to check
     * @return True if the session key is authorized, not expired, and not revoked
     */
    function isAuthorized(address safe, address sessionKey) external view returns (bool) {
        if (!isAuthorized[safe][sessionKey]) {
            return false;
        }
        
        SessionKeyInfo memory info = sessionKeys[safe][sessionKey];
        
        // Check if revoked
        if (info.revoked) {
            return false;
        }
        
        // Check if expired
        if (block.timestamp >= info.expiry) {
            return false;
        }
        
        return true;
    }
    
    /**
     * @notice Get the policy hash for a session key
     * @param safe The Safe wallet address
     * @param sessionKey The session key address
     * @return The policy hash, or 0 if not authorized
     */
    function getSessionKeyPolicy(address safe, address sessionKey) external view returns (bytes32) {
        if (!isAuthorized[safe][sessionKey]) {
            return bytes32(0);
        }
        return sessionKeys[safe][sessionKey].policyHash;
    }
    
    /**
     * @notice Get the expiry timestamp for a session key
     * @param safe The Safe wallet address
     * @param sessionKey The session key address
     * @return The expiry timestamp, or 0 if not authorized
     */
    function getSessionKeyExpiry(address safe, address sessionKey) external view returns (uint256) {
        if (!isAuthorized[safe][sessionKey]) {
            return 0;
        }
        return sessionKeys[safe][sessionKey].expiry;
    }
    
    /**
     * @notice Interface for ISmartWallet compatibility
     * These functions are called with the Safe address as msg.sender
     */
    function isAuthorized(address sessionKey) external view returns (bool) {
        return this.isAuthorized(msg.sender, sessionKey);
    }
    
    function getSessionKeyPolicy(address sessionKey) external view returns (bytes32) {
        return this.getSessionKeyPolicy(msg.sender, sessionKey);
    }
    
    function getSessionKeyExpiry(address sessionKey) external view returns (uint256) {
        return this.getSessionKeyExpiry(msg.sender, sessionKey);
    }
}
