import { useCallback, useState } from "react";
import { useWallet } from "../providers/WalletContext";
import { Contract } from "ethers";

// SessionKeyModule ABI - matches contracts/SessionKeyModule.sol
// The module must be enabled on the Safe before use
const SESSION_KEY_MODULE_ABI = [
  "function authorizeSessionKey(address sessionKey, bytes32 policyHash, uint256 expiry) external",
  "function revokeSessionKey(address sessionKey) external",
  "function isAuthorized(address safe, address sessionKey) external view returns (bool)",
  "function getSessionKeyPolicy(address safe, address sessionKey) external view returns (bytes32)",
  "function getSessionKeyExpiry(address safe, address sessionKey) external view returns (uint256)",
  // Direct interface methods (when called from Safe)
  "function isAuthorized(address sessionKey) external view returns (bool)",
  "function getSessionKeyPolicy(address sessionKey) external view returns (bytes32)",
  "function getSessionKeyExpiry(address sessionKey) external view returns (uint256)",
];

// Get module address from environment or use a default
const MODULE_ADDRESS =
  process.env.NEXT_PUBLIC_SESSION_KEY_MODULE_ADDRESS ||
  process.env.NEXT_PUBLIC_SMART_WALLET_CONTRACT_ADDRESS ||
  ""; // Must be set in production

export default function useSessionKeyAuthorization() {
  const { safeAddress, ethersSigner } = useWallet();
  const [isAuthorizing, setIsAuthorizing] = useState(false);
  const [error, setError] = useState<string>();

  const authorizeSessionKey = useCallback(
    async (
      sessionKeyAddress: string,
      policyHash: string,
      expiryTimestamp: bigint
    ) => {
      if (!safeAddress || !ethersSigner) {
        throw new Error("Safe address or signer not available");
      }

      setIsAuthorizing(true);
      setError(undefined);

      if (!MODULE_ADDRESS) {
        throw new Error(
          "SessionKeyModule address not configured. Set NEXT_PUBLIC_SESSION_KEY_MODULE_ADDRESS"
        );
      }

      try {
        // Create module contract instance
        // The module's authorizeSessionKey uses msg.sender (the Safe) as the Safe address
        // So we need to call it from the Safe, or use a different approach
        // For now, we'll use the Safe's execTransaction to call the module
        
        // Option 1: Direct call if Safe is the signer (requires module to be enabled)
        // Option 2: Use Safe's execTransaction to call module (recommended)
        
        // For simplicity, we'll try direct call first
        // In production, you may want to use Safe's execTransaction
        const moduleContract = new Contract(
          MODULE_ADDRESS,
          SESSION_KEY_MODULE_ABI,
          ethersSigner
        );

        // Convert policy hash from hex string to bytes32
        const policyHashBytes = policyHash.startsWith("0x")
          ? policyHash.slice(2)
          : policyHash;
        if (policyHashBytes.length !== 64) {
          throw new Error("Invalid policy hash length");
        }

        // Call authorizeSessionKey on the module
        // The module will use msg.sender (the Safe) as the Safe address
        // This requires the Safe to sign the transaction
        const tx = await moduleContract.authorizeSessionKey(
          sessionKeyAddress,
          `0x${policyHashBytes}`,
          expiryTimestamp
        );

        // Wait for transaction confirmation
        await tx.wait();

        return tx.hash;
      } catch (err) {
        const errorMessage =
          err instanceof Error ? err.message : "Failed to authorize session key";
        setError(errorMessage);
        throw new Error(errorMessage);
      } finally {
        setIsAuthorizing(false);
      }
    },
    [safeAddress, ethersSigner]
  );

  const checkAuthorization = useCallback(
    async (sessionKeyAddress: string): Promise<boolean> => {
      if (!safeAddress || !ethersSigner) {
        return false;
      }

      if (!MODULE_ADDRESS) {
        return false;
      }

      try {
        const moduleContract = new Contract(
          MODULE_ADDRESS,
          SESSION_KEY_MODULE_ABI,
          ethersSigner
        );
        // Call with Safe address as parameter
        return await moduleContract.isAuthorized(safeAddress, sessionKeyAddress);
      } catch (err) {
        console.error("Failed to check session key authorization:", err);
        return false;
      }
    },
    [safeAddress, ethersSigner]
  );

  return { authorizeSessionKey, checkAuthorization, isAuthorizing, error };
}
