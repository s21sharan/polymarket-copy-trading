import { useCallback, useState, useRef } from "react";
import { useWallet } from "../providers/WalletContext";
import { Contract, utils } from "ethers";
import { RelayClient, OperationType, type SafeTransaction } from "@polymarket/builder-relayer-client";
import { enableModuleOnSafe, authorizeSessionKeyOnSafe } from "../lib/safeEnableModule";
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

// Get module address from environment or use a default.
// Normalize to checksum so isModuleEnabled checks match Safe's getModules() format.
function getModuleAddressNormalized(): string {
  const raw =
    process.env.NEXT_PUBLIC_SESSION_KEY_MODULE_ADDRESS ||
    process.env.NEXT_PUBLIC_SMART_WALLET_CONTRACT_ADDRESS ||
    "";
  if (!raw || !raw.startsWith("0x")) return raw;
  try {
    return utils.getAddress(raw);
  } catch {
    return raw;
  }
}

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
      expiryTimestamp: bigint,
      options?: { skipModuleCheck?: boolean }
    ) => {
      if (!safeAddress || !ethersSigner) {
        throw new Error("Safe address or signer not available");
      }

      setIsAuthorizing(true);
      setError(undefined);

      const MODULE_ADDRESS = getModuleAddressNormalized();
      if (!MODULE_ADDRESS) {
        throw new Error(
          "SessionKeyModule address not configured. Set NEXT_PUBLIC_SESSION_KEY_MODULE_ADDRESS"
        );
      }

      try {
        const safeContract = new Contract(safeAddress, SAFE_ABI, ethersSigner);

        if (!options?.skipModuleCheck) {
          let isModuleEnabled = await safeContract.isModuleEnabled(MODULE_ADDRESS);
          if (!isModuleEnabled) {
            await new Promise((r) => setTimeout(r, 400));
            isModuleEnabled = await safeContract.isModuleEnabled(MODULE_ADDRESS);
          }
          if (!isModuleEnabled) {
            try {
              const modules: string[] = await safeContract.getModules();
              const want = MODULE_ADDRESS.toLowerCase();
              isModuleEnabled = modules.some((m: string) => (m || "").toLowerCase() === want);
            } catch {
              // ignore
            }
          }
          if (!isModuleEnabled) {
            const moduleNotEnabledError = new Error("MODULE_NOT_ENABLED") as any;
            moduleNotEnabledError.moduleAddress = MODULE_ADDRESS;
            moduleNotEnabledError.safeAddress = safeAddress;
            throw moduleNotEnabledError;
          }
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

        // 1) Try Polymarket relayer first (no MATIC required; relayer may sponsor gas).
        if (relayClient) {
          try {
            const tx: SafeTransaction = {
              to: MODULE_ADDRESS,
              operation: OperationType.Call,
              data: callData,
              value: "0",
            };
            const response = await relayClient.execute([tx], "authorize session key");
            const result = await response.wait();
            if (result && typeof result === "object" && "transactionHash" in result) {
              return (result as { transactionHash: string }).transactionHash;
            }
          } catch (relayErr: unknown) {
            const relayMsg = relayErr instanceof Error ? relayErr.message : String(relayErr);
            console.warn("Relayer authorize failed, falling back to Protocol Kit:", relayMsg);
          }
        }

        // 2) Use Safe Protocol Kit (requires MATIC in signer wallet for gas).
        const eip1193Provider = ethersSigner.provider?.provider as { request(args: { method: string; params?: unknown[] }): Promise<unknown> } | undefined;
        if (eip1193Provider && typeof eip1193Provider.request === "function") {
          const { hash } = await authorizeSessionKeyOnSafe({
            eip1193Provider,
            safeAddress,
            moduleAddress: MODULE_ADDRESS,
            callData,
            chainId: 137,
          });
          return hash;
        }

        // 3) Fallback: direct execTransaction (usually fails with GS020 for 1-of-1)
        const tx = await safeContract.execTransaction(
          MODULE_ADDRESS,
          0,
          callData,
          0,
          0,
          0,
          0,
          "0x0000000000000000000000000000000000000000",
          "0x0000000000000000000000000000000000000000",
          "0x"
        );
        await tx.wait();
        return tx.hash;
      } catch (err) {
        const errorMessage =
          err instanceof Error ? err.message : "Failed to authorize session key";
        const isInsufficientFunds =
          errorMessage.includes("INSUFFICIENT_FUNDS") ||
          errorMessage.includes("insufficient funds") ||
          errorMessage.includes("balance 0");
        const friendlyMessage = isInsufficientFunds
          ? "Your connected wallet needs a small amount of MATIC (Polygon) to pay for gas. Add MATIC to the wallet that controls your Safe (e.g. bridge from another chain or use a faucet), then try again. Alternatively, use the same flow you used to enable the module (if that worked without MATIC)."
          : errorMessage;
        setError(friendlyMessage);
        throw new Error(friendlyMessage);
      } finally {
        setIsAuthorizing(false);
      }
    },
    [safeAddress, ethersSigner, relayClient]
  );


  const enableModuleInternal = useCallback(async (skipDeployCheck: boolean = false): Promise<void> => {
    if (!safeAddress || !ethersSigner || !eoaAddress) {
      throw new Error("Safe address, signer, or EOA address not available");
    }

    const MODULE_ADDRESS = getModuleAddressNormalized();
    if (!MODULE_ADDRESS) {
      throw new Error(
        "SessionKeyModule address not configured. " +
        "Please set NEXT_PUBLIC_SESSION_KEY_MODULE_ADDRESS in your .env.local file."
      );
    }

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
      
      // Prefer Polymarket relayer (no MATIC required); fall back to direct tx (requires MATIC)
      if (relayClient) {
        try {
          const safeInterface = new utils.Interface(SAFE_ABI);
          const enableModuleData = safeInterface.encodeFunctionData("enableModule", [MODULE_ADDRESS]);
          const tx: SafeTransaction = {
            to: safeAddress,
            operation: OperationType.Call,
            data: enableModuleData,
            value: "0",
          };
          console.log("Enabling module via Polymarket relayer (no MATIC required)...");
          const response = await relayClient.execute([tx], "enable SessionKeyModule");
          const result = await response.wait();
          if (result) {
            console.log("Module enabled via relayer:", result.transactionHash);
            return;
          }
          console.warn("Relayer transaction did not reach mined state, falling back to direct tx");
        } catch (relayErr: unknown) {
          const relayMsg = relayErr instanceof Error ? relayErr.message : String(relayErr);
          console.warn("Relayer enable module failed, falling back to direct tx:", relayMsg);
        }
      }

      // Fallback: enable via Safe Protocol Kit (user pays gas; requires MATIC in wallet)
      const eip1193Provider = ethersSigner.provider?.provider as { request(args: { method: string; params?: unknown[] }): Promise<unknown> } | undefined;
      if (!eip1193Provider || typeof eip1193Provider.request !== "function") {
        throw new Error(
          "Provider not available for enabling module. Please ensure your wallet is connected and try again."
        );
      }

      console.log("Enabling module on Safe via Protocol Kit (requires MATIC for gas)...");
      await enableModuleOnSafe({
        eip1193Provider,
        safeAddress,
        moduleAddress: MODULE_ADDRESS,
        chainId: 137, // Polygon mainnet
      });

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
      if (
        errorMessage.includes("INSUFFICIENT_FUNDS") ||
        errorMessage.includes("insufficient funds") ||
        errorMessage.includes("balance 0")
      ) {
        throw new Error(
          "Your wallet has no MATIC to pay for gas. Enabling the module requires a small amount of MATIC (Polygon) in your connected wallet to submit the transaction. " +
          "Please add MATIC to your wallet (e.g. bridge from another chain or buy on an exchange), then try again."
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
    if (!safeAddress || !ethersSigner) return false;
    const moduleAddr = getModuleAddressNormalized();
    if (!moduleAddr) return false;
    try {
      const safeContract = new Contract(safeAddress, SAFE_ABI, ethersSigner);
      let enabled = await safeContract.isModuleEnabled(moduleAddr);
      if (!enabled) {
        const modules: string[] = await safeContract.getModules();
        const want = moduleAddr.toLowerCase();
        enabled = modules.some((m: string) => (m || "").toLowerCase() === want);
      }
      return enabled;
    } catch (err) {
      console.error("Failed to check if module is enabled:", err);
      return false;
    }
  }, [safeAddress, ethersSigner]);

  const checkAuthorization = useCallback(
    async (sessionKeyAddress: string): Promise<boolean> => {
      if (!safeAddress || !ethersSigner) return false;
      const moduleAddr = getModuleAddressNormalized();
      if (!moduleAddr) return false;
      try {
        const moduleContract = new Contract(
          moduleAddr,
          SESSION_KEY_MODULE_ABI,
          ethersSigner
        );
        // Use full signature so ethers v5 picks the 2-arg overload (safe, sessionKey)
        const isAuthorizedTwoArgs = moduleContract["isAuthorized(address,address)"];
        if (typeof isAuthorizedTwoArgs !== "function") {
          console.error("SessionKeyModule ABI: isAuthorized(address,address) not found");
          return false;
        }
        return await isAuthorizedTwoArgs(safeAddress, sessionKeyAddress);
      } catch (err) {
        console.error("Failed to check session key authorization:", err);
        return false;
      }
    },
    [safeAddress, ethersSigner]
  );

  const getModuleAddress = useCallback(() => {
    return getModuleAddressNormalized();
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
