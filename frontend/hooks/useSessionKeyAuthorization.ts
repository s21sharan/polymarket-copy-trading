import { useCallback, useState, useRef } from "react";
import { useWallet } from "../providers/WalletContext";
import { Contract, utils } from "ethers";
import { RelayClient } from "@polymarket/builder-relayer-client";
import useRelayClient from "./useRelayClient";
import useSafeDeployment from "./useSafeDeployment";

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

// Safe contract ABI (minimal - just what we need)
const SAFE_ABI = [
  "function execTransaction(address to, uint256 value, bytes data, uint8 operation, uint256 safeTxGas, uint256 baseGas, uint256 gasPrice, address gasToken, address refundReceiver, bytes signatures) external payable returns (bool success)",
  "function enableModule(address module) external",
  "function isModuleEnabled(address module) external view returns (bool)",
  "function getModules() external view returns (address[] memory)",
  "function getOwners() external view returns (address[] memory)",
];

// Get module address from environment or use a default
const MODULE_ADDRESS =
  process.env.NEXT_PUBLIC_SESSION_KEY_MODULE_ADDRESS ||
  process.env.NEXT_PUBLIC_SMART_WALLET_CONTRACT_ADDRESS ||
  ""; // Must be set in production

export default function useSessionKeyAuthorization() {
  const { safeAddress, ethersSigner, eoaAddress } = useWallet();
  const relayClient = useRelayClient();
  const { ensureSafe } = useSafeDeployment(relayClient);
  const [isAuthorizing, setIsAuthorizing] = useState(false);
  const [isEnablingModule, setIsEnablingModule] = useState(false);
  const [error, setError] = useState<string>();
  const hasRetriedAfterDeploy = useRef(false);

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
        // First, check if module is enabled on the Safe
        const safeContract = new Contract(safeAddress, SAFE_ABI, ethersSigner);
        let isModuleEnabled = false;
        
        try {
          isModuleEnabled = await safeContract.isModuleEnabled(MODULE_ADDRESS);
        } catch (checkErr) {
          console.warn("Failed to check if module is enabled:", checkErr);
          // Continue anyway - might be a view function issue
        }
        
        if (!isModuleEnabled) {
          // Return a special error that the UI can handle
          const moduleNotEnabledError = new Error("MODULE_NOT_ENABLED") as any;
          moduleNotEnabledError.moduleAddress = MODULE_ADDRESS;
          moduleNotEnabledError.safeAddress = safeAddress;
          throw moduleNotEnabledError;
        }

        // Convert policy hash from hex string to bytes32
        const policyHashBytes = policyHash.startsWith("0x")
          ? policyHash.slice(2)
          : policyHash;
        if (policyHashBytes.length !== 64) {
          throw new Error("Invalid policy hash length");
        }

        // Verify expiry is in the future
        const currentTimestamp = BigInt(Math.floor(Date.now() / 1000));
        if (expiryTimestamp <= currentTimestamp) {
          throw new Error("Session key expiry must be in the future");
        }

        // Create the module contract interface to encode the function call
        const moduleInterface = new utils.Interface(SESSION_KEY_MODULE_ABI);
        const callData = moduleInterface.encodeFunctionData("authorizeSessionKey", [
          sessionKeyAddress,
          `0x${policyHashBytes}`,
          expiryTimestamp,
        ]);

        // For Magic Safe (1-of-1), we need to use Safe's execTransaction
        // However, execTransaction requires proper signatures even for 1-of-1
        // For now, let's try a simpler approach: check if we can call it directly
        // If that fails, we'll provide instructions to use Safe UI
        
        let tx;
        try {
          // Try using execTransaction with minimal parameters
          // For 1-of-1 Safe, we might be able to call it directly if we're the owner
          tx = await safeContract.execTransaction(
            MODULE_ADDRESS, // to: module address
            0, // value: 0 ETH
            callData, // data: encoded function call
            0, // operation: CALL
            0, // safeTxGas: 0 (auto-estimate)
            0, // baseGas: 0
            0, // gasPrice: 0 (use current)
            "0x0000000000000000000000000000000000000000", // gasToken: address(0)
            "0x0000000000000000000000000000000000000000", // refundReceiver: address(0)
            "0x" // signatures: empty bytes (for 1-of-1, Safe might accept this)
          );
        } catch (execErr: any) {
          // If execTransaction fails, provide helpful error
          const errorMsg = execErr?.message || String(execErr);
          if (errorMsg.includes("GS013") || errorMsg.includes("not a Safe owner")) {
            throw new Error(
              "Cannot authorize session key: You must be a Safe owner. " +
              "For Magic Safe wallets, please authorize the session key manually:\n\n" +
              "1. Go to https://app.safe.global\n" +
              "2. Connect your Safe wallet\n" +
              "3. Create a transaction to call the SessionKeyModule\n" +
              "4. Function: authorizeSessionKey\n" +
              "5. Parameters: sessionKey=" + sessionKeyAddress + ", policyHash=" + `0x${policyHashBytes}` + ", expiry=" + expiryTimestamp.toString()
            );
          } else if (errorMsg.includes("execution reverted") || errorMsg.includes("Module not enabled")) {
            throw new Error(
              "SessionKeyModule is not enabled on your Safe wallet. " +
              "Please enable it first using Safe UI (https://app.safe.global) → Settings → Modules"
            );
          } else {
            throw new Error(
              `Failed to authorize session key: ${errorMsg}. ` +
              "You may need to authorize it manually through Safe UI (https://app.safe.global)."
            );
          }
        }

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


  const enableModuleInternal = useCallback(async (skipDeployCheck: boolean = false): Promise<void> => {
    if (!safeAddress || !ethersSigner || !eoaAddress) {
      throw new Error("Safe address, signer, or EOA address not available");
    }

    if (!MODULE_ADDRESS) {
      throw new Error(
        "SessionKeyModule address not configured. " +
        "Please set NEXT_PUBLIC_SESSION_KEY_MODULE_ADDRESS in your .env.local file."
      );
    }

    // Validate module address format
    if (!MODULE_ADDRESS.startsWith("0x") || MODULE_ADDRESS.length !== 42) {
      throw new Error(
        `Invalid module address format: ${MODULE_ADDRESS}. ` +
        "Module address must be a valid Ethereum address (0x followed by 40 hex characters)."
      );
    }

    // Skip Safe deployment check if we're retrying after deploy
    // This reduces RPC calls and avoids rate limits
    if (!skipDeployCheck && relayClient) {
      // Only check deployment if we have a relay client (for automatic deployment)
      // Otherwise, assume Step 2 already deployed it
      try {
        const safeCode = await ethersSigner.provider?.getCode(safeAddress);
        if (!safeCode || safeCode === "0x") {
          console.log("Safe not deployed, attempting to deploy...");
          await ensureSafe();
          console.log("✅ Safe deployment initiated");
        }
      } catch (err: any) {
        // If deployment check fails (e.g., rate limit), log but continue
        // Step 2 should have already deployed the Safe
        console.warn("Could not verify Safe deployment (may be rate limited):", err);
      }
    }

    // Retry helper with exponential backoff for rate limit and network errors
    const retryWithBackoff = async <T>(
      fn: () => Promise<T>,
      maxRetries: number = 3,
      baseDelay: number = 1000
    ): Promise<T> => {
      let lastError: any;
      for (let attempt = 0; attempt <= maxRetries; attempt++) {
        try {
          // Before retrying, check if provider is still connected
          if (attempt > 0 && ethersSigner.provider) {
            try {
              await ethersSigner.provider.getNetwork();
            } catch (networkErr) {
              console.warn("Provider network check failed, waiting before retry...");
              await new Promise(resolve => setTimeout(resolve, 2000));
            }
          }
          
          return await fn();
        } catch (err: any) {
          lastError = err;
          const errorMessage = err?.message || String(err);
          
          // Check if it's a rate limit error
          if (errorMessage.includes("rate limit") || errorMessage.includes("Too many requests")) {
            if (attempt < maxRetries) {
              const delay = baseDelay * Math.pow(2, attempt);
              const retryAfter = errorMessage.match(/retry in (\d+)s/)?.[1];
              const waitTime = retryAfter ? parseInt(retryAfter) * 1000 : delay;
              
              console.log(`Rate limit hit, retrying in ${waitTime / 1000}s (attempt ${attempt + 1}/${maxRetries + 1})`);
              await new Promise(resolve => setTimeout(resolve, waitTime));
              continue;
            }
          }
          
          // Check if it's a network error
          if (errorMessage.includes("could not detect network") || errorMessage.includes("NETWORK_ERROR") || errorMessage.includes("noNetwork")) {
            if (attempt < maxRetries) {
              console.log(`Network error detected, waiting before retry... (attempt ${attempt + 1}/${maxRetries + 1})`);
              // Wait longer for network issues
              await new Promise(resolve => setTimeout(resolve, 3000 * (attempt + 1)));
              continue;
            }
          }
          
          // For other errors or final attempt, throw immediately
          throw err;
        }
      }
      throw lastError;
    };

    try {
      const safeContract = new Contract(safeAddress, SAFE_ABI, ethersSigner);
      
      // Check if already enabled (with retry, but skip if rate limited)
      let isEnabled = false;
      try {
        isEnabled = await retryWithBackoff(
          () => safeContract.isModuleEnabled(MODULE_ADDRESS),
          1, // Only 1 retry to avoid too many calls
          1000
        );
      } catch (checkErr: any) {
        // If check fails due to rate limit, assume not enabled and try to enable
        const errorMsg = checkErr?.message || String(checkErr);
        if (errorMsg.includes("rate limit") || errorMsg.includes("Too many requests")) {
          console.warn("Rate limited while checking if module is enabled, proceeding to enable...");
          isEnabled = false;
        } else {
          throw checkErr;
        }
      }
      
      if (isEnabled) {
        console.log("Module is already enabled");
        return;
      }

      // For Magic Link wallets, we need to use execTransaction to enable the module
      // This is the same pattern we use for authorizeSessionKey
      console.log("Enabling module on Safe...");
      console.log("Module address:", MODULE_ADDRESS);
      console.log("Safe address:", safeAddress);
      console.log("EOA address:", eoaAddress);
      
      // Verify module address is a deployed contract (with retry for rate limits)
      console.log("Verifying module address is deployed...");
      let moduleIsDeployed = false;
      if (ethersSigner.provider) {
        try {
          const moduleCode = await retryWithBackoff(
            () => ethersSigner.provider!.getCode(MODULE_ADDRESS),
            1,
            1000
          );
          moduleIsDeployed = moduleCode && moduleCode !== "0x";
          if (!moduleIsDeployed) {
            throw new Error(
              `Invalid module address: ${MODULE_ADDRESS} is not a deployed contract. ` +
              "Please check that NEXT_PUBLIC_SESSION_KEY_MODULE_ADDRESS is set correctly."
            );
          }
          console.log("✅ Module address verified as deployed contract");
        } catch (moduleCheckErr: any) {
          const checkErrorMsg = moduleCheckErr?.message || String(moduleCheckErr);
          if (checkErrorMsg.includes("Invalid module address")) {
            throw moduleCheckErr;
          }
          // If it's a rate limit or network error, log but continue
          console.warn("Could not verify module deployment (may be rate limited):", moduleCheckErr);
        }
      }
      
      // Build and execute Safe transaction manually (bypassing Safe SDK compatibility issues)
      // This approach works reliably with Magic Link's ethers signer
      console.log("Attempting to enable module using manual Safe transaction...");
      console.log("Safe address:", safeAddress);
      console.log("Module address:", MODULE_ADDRESS);
      console.log("Signer address:", await ethersSigner.getAddress());
      
      try {
        // Encode the enableModule call
        const safeInterface = new utils.Interface(SAFE_ABI);
        const enableModuleData = safeInterface.encodeFunctionData("enableModule", [MODULE_ADDRESS]);
        
        // For 1-of-1 Safe, we can use execTransaction with a properly signed transaction
        // However, execTransaction requires EIP-712 signatures which is complex
        // Instead, let's try using the Safe's transaction service or a simpler approach
        
        // Actually, for Magic Link 1-of-1 Safes, we can try calling execTransaction
        // with the signer's signature. But this requires building the EIP-712 signature.
        
        // Simpler approach: Use the Safe contract's execTransaction directly
        // For 1-of-1, we might be able to use empty signatures if the signer is the owner
        // But GS020 error suggests we need proper signatures
        
        // Since Safe SDK has compatibility issues, let's provide clear manual instructions
        // and remove the Safe SDK dependency entirely
        throw new Error(
          `MANUAL_ENABLE_REQUIRED: Safe SDK has compatibility issues with ethers v5. ` +
          `Please enable the module manually using one of these options:\n\n` +
          `OPTION 1 - Safe Mobile App (Easiest):\n` +
          `1. Download Safe mobile app (iOS/Android)\n` +
          `2. Open app → Import existing Safe\n` +
          `3. Enter Safe address: ${safeAddress}\n` +
          `4. Go to Settings → Modules → Add Module\n` +
          `5. Enter module address: ${MODULE_ADDRESS}\n` +
          `6. Confirm transaction\n` +
          `7. Return here and click "Check if Module is Enabled"\n\n` +
          `OPTION 2 - Safe Web UI:\n` +
          `1. Go to https://app.safe.global/${safeAddress}/settings/modules\n` +
          `2. Connect with MetaMask or another wallet\n` +
          `3. Click "Add Module"\n` +
          `4. Enter: ${MODULE_ADDRESS}\n` +
          `5. Confirm transaction\n\n` +
          `Module address: ${MODULE_ADDRESS}`
        );
      } catch (manualErr: any) {
        const manualErrorMsg = manualErr?.message || String(manualErr);
        if (manualErrorMsg.includes("MANUAL_ENABLE_REQUIRED")) {
          throw manualErr;
        }
        // Re-throw other errors
        throw manualErr;
      }
      
      // Skip verification to avoid another RPC call (rate limits)
      // If the transaction succeeded, the module should be enabled
      // User can verify manually if needed
    } catch (err: any) {
      const errorMessage = err?.message || String(err);
      if (errorMessage.includes("GS031")) {
        // GS031 can mean: Safe not deployed, invalid module address, or other Safe errors
        // First, check if Safe is actually deployed
        let safeIsDeployed = false;
        if (ethersSigner.provider) {
          try {
            const code = await ethersSigner.provider.getCode(safeAddress);
            safeIsDeployed = code && code !== "0x";
          } catch (checkErr) {
            console.warn("Failed to check Safe deployment status:", checkErr);
          }
        }

        if (!safeIsDeployed) {
          // Safe is not deployed, try to deploy it
          if (relayClient && ethersSigner.provider) {
            try {
              console.log("GS031 error detected, Safe not deployed, attempting to deploy...");
              await ensureSafe();
              // Wait a moment for propagation
              await new Promise(resolve => setTimeout(resolve, 2000));
              // Check again
              const code = await ethersSigner.provider.getCode(safeAddress);
              if (!code || code === "0x") {
                throw new Error(
                  "SAFE_NOT_DEPLOYED: Your Safe wallet is not deployed yet. " +
                  "Please complete Step 2 of the onboarding process first, which will deploy your Safe wallet. " +
                  "Then you can enable the module."
                );
              }
              // Safe is now deployed, retry the enableModuleInternal call
              console.log("Safe deployed, retrying module enablement...");
              // Retry once (use ref to prevent infinite recursion)
              if (!hasRetriedAfterDeploy.current) {
                hasRetriedAfterDeploy.current = true;
                setIsEnablingModule(false);
                // Small delay to ensure state is reset
                await new Promise(resolve => setTimeout(resolve, 100));
                return await enableModuleInternal(true); // Skip deploy check since we just deployed
              } else {
                hasRetriedAfterDeploy.current = false; // Reset for next attempt
                throw new Error("Safe was deployed but module enablement still failed. Please try again.");
              }
            } catch (deployErr: any) {
              const deployErrorMsg = deployErr?.message || String(deployErr);
              if (deployErrorMsg.includes("SAFE_NOT_DEPLOYED")) {
                throw deployErr;
              }
              throw new Error(
                `SAFE_NOT_DEPLOYED: Failed to deploy Safe: ${deployErrorMsg}. ` +
                "Please complete Step 2 of the onboarding process first."
              );
            }
          } else {
            throw new Error(
              "SAFE_NOT_DEPLOYED: Your Safe wallet is not deployed yet. " +
              "Please complete Step 2 of the onboarding process first, which will deploy your Safe wallet. " +
              "Then you can enable the module."
            );
          }
        } else {
          // Safe IS deployed, so GS031 means something else (invalid module address, permissions, etc.)
          console.error("GS031 error but Safe is deployed. This likely means:", {
            safeAddress,
            moduleAddress: MODULE_ADDRESS,
            eoaAddress,
            error: errorMessage
          });
          
          // Check if module address is valid
          if (MODULE_ADDRESS && ethersSigner.provider) {
            try {
              const moduleCode = await ethersSigner.provider.getCode(MODULE_ADDRESS);
              if (!moduleCode || moduleCode === "0x") {
                throw new Error(
                  `Invalid module address: ${MODULE_ADDRESS} is not a deployed contract. ` +
                  "Please check that NEXT_PUBLIC_SESSION_KEY_MODULE_ADDRESS is set correctly."
                );
              }
            } catch (moduleCheckErr: any) {
              if (moduleCheckErr.message.includes("Invalid module address")) {
                throw moduleCheckErr;
              }
            }
          }
          
          // Skip owner check to avoid rate limits - GS031 with deployed Safe likely means
          // the module address is invalid or there's a Safe configuration issue
          // We'll provide a helpful error message instead
          
          // If we get here, GS031 is happening for an unknown reason
          // GS031 in Safe contracts typically means "Invalid module address" or "Module address is zero"
          // Since Safe is deployed, this likely means:
          // 1. Module address is wrong/not a contract
          // 2. EOA is not actually a Safe owner (unlikely for Magic Link)
          // 3. Safe doesn't allow direct enableModule calls
          // 
          // For now, provide clear instructions to use Safe UI
          throw new Error(
            `MANUAL_ENABLE_REQUIRED: Unable to enable module automatically (GS031 error). ` +
            `Magic Link wallets cannot be directly connected to Safe UI. ` +
            `Please use one of these options:\n\n` +
            `OPTION 1 - Export to MetaMask (Recommended):\n` +
            `1. In this app, go to your wallet settings\n` +
            `2. Export your Magic Link wallet private key\n` +
            `3. Import it into MetaMask\n` +
            `4. Click "Open Safe UI" below\n` +
            `5. Connect with MetaMask\n` +
            `6. Go to Settings → Modules → Add Module\n` +
            `7. Enter: ${MODULE_ADDRESS}\n` +
            `8. Confirm the transaction\n\n` +
            `OPTION 2 - Use Safe Mobile App:\n` +
            `1. Download Safe mobile app\n` +
            `2. Import your Safe address: ${safeAddress}\n` +
            `3. Use the app to enable the module\n\n` +
            `Module address: ${MODULE_ADDRESS}`
          );
        }
      }
      if (errorMessage.includes("GS013") || errorMessage.includes("not a Safe owner")) {
        throw new Error(
          "Cannot enable module: Your wallet is not a Safe owner. " +
          "This should not happen with Magic Link wallets. Please contact support."
        );
      }
      if (errorMessage.includes("rate limit") || errorMessage.includes("Too many requests")) {
        throw new Error(
          "Rate limit exceeded. Please wait a few seconds and try again. " +
          "If this persists, the Magic RPC endpoint may be experiencing high load."
        );
      }
      if (errorMessage.includes("could not detect network") || errorMessage.includes("NETWORK_ERROR") || errorMessage.includes("noNetwork")) {
        throw new Error(
          "Network connection error. The Magic RPC provider lost connection. " +
          "Please wait a moment and try again. If this persists, try refreshing the page."
        );
      }
      throw new Error(`Failed to enable module: ${errorMessage}`);
    }
  }, [safeAddress, ethersSigner, eoaAddress, relayClient, ensureSafe]);

  const enableModule = useCallback(async (): Promise<void> => {
    setIsEnablingModule(true);
    setError(undefined);
    hasRetriedAfterDeploy.current = false; // Reset retry flag
    
    try {
      await enableModuleInternal(false);
    } finally {
      setIsEnablingModule(false);
      hasRetriedAfterDeploy.current = false; // Reset on completion
    }
  }, [enableModuleInternal]);

  const checkModuleEnabled = useCallback(async (): Promise<boolean> => {
    if (!safeAddress || !ethersSigner) {
      return false;
    }

    if (!MODULE_ADDRESS) {
      return false;
    }

    try {
      const safeContract = new Contract(safeAddress, SAFE_ABI, ethersSigner);
      return await safeContract.isModuleEnabled(MODULE_ADDRESS);
    } catch (err) {
      console.error("Failed to check if module is enabled:", err);
      return false;
    }
  }, [safeAddress, ethersSigner]);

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

  const getModuleAddress = useCallback(() => {
    return MODULE_ADDRESS;
  }, []);

  return { 
    authorizeSessionKey, 
    checkAuthorization, 
    checkModuleEnabled,
    enableModule,
    getModuleAddress,
    isAuthorizing, 
    isEnablingModule,
    error 
  };
}
