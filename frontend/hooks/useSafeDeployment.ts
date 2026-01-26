import { useCallback, useState } from "react";
import { RelayClient } from "@polymarket/builder-relayer-client";
import { providers } from "ethers";
import { useWallet } from "../providers/WalletContext";

export default function useSafeDeployment(relayClient?: RelayClient) {
  const { safeAddress, ethersSigner } = useWallet();
  const [isDeploying, setIsDeploying] = useState(false);

  const ensureSafe = useCallback(async () => {
    if (!relayClient || !safeAddress || !ethersSigner) {
      throw new Error("Relay client, Safe address, or signer not available");
    }
    
    setIsDeploying(true);
    try {
      // First, check if Safe is already deployed on-chain
      if (ethersSigner.provider) {
        const code = await ethersSigner.provider.getCode(safeAddress);
        if (code && code !== "0x") {
          console.log("✅ Safe is already deployed on-chain");
          return; // Safe is deployed, no need to do anything
        }
      }

      // Safe is not deployed, try to deploy it
      console.log("Safe not deployed, attempting deployment via relay client...");
      const deployed = await relayClient.getDeployed(safeAddress);
      if (!deployed) {
        try {
          const response = await relayClient.deploy();
          console.log("Deployment transaction sent, waiting for confirmation...");
          await response.wait();
          console.log("✅ Deployment transaction confirmed");
          
          // Verify it's actually deployed now (with retry in case of propagation delay)
          if (ethersSigner.provider) {
            for (let i = 0; i < 5; i++) {
              await new Promise(resolve => setTimeout(resolve, 1000 * (i + 1))); // Wait 1s, 2s, 3s, 4s, 5s
              const newCode = await ethersSigner.provider.getCode(safeAddress);
              if (newCode && newCode !== "0x") {
                console.log("✅ Safe deployment verified on-chain");
                return;
              }
              if (i < 4) {
                console.log(`Safe not yet visible on-chain, retrying... (attempt ${i + 2}/5)`);
              }
            }
            throw new Error("Safe deployment transaction confirmed but Safe is not visible on-chain after verification attempts");
          }
        } catch (error: any) {
          // Check one more time if Safe got deployed despite the error
          if (ethersSigner.provider) {
            const code = await ethersSigner.provider.getCode(safeAddress);
            if (code && code !== "0x") {
              console.log("✅ Safe is deployed on-chain (deployment succeeded despite error)");
              return;
            }
          }
          // Re-throw if Safe is not deployed and we can't deploy it
          throw new Error(
            `Failed to deploy Safe: ${error?.message || "Unknown error"}. ` +
            `If this is due to missing Builder API credentials, you may need to set ` +
            `POLYMARKET_BUILDER_API_KEY, POLYMARKET_BUILDER_SECRET, and POLYMARKET_BUILDER_PASSPHRASE ` +
            `in your frontend/.env.local file.`
          );
        }
      } else {
        // Relay says it's deployed, verify on-chain
        if (ethersSigner.provider) {
          const code = await ethersSigner.provider.getCode(safeAddress);
          if (!code || code === "0x") {
            console.warn("Relay says Safe is deployed but on-chain check shows it's not. This might be a timing issue.");
            // Wait a bit and check again
            await new Promise(resolve => setTimeout(resolve, 2000));
            const code2 = await ethersSigner.provider.getCode(safeAddress);
            if (!code2 || code2 === "0x") {
              throw new Error("Relay reports Safe is deployed but on-chain verification failed. The Safe may not actually be deployed.");
            }
          }
        }
      }
    } finally {
      setIsDeploying(false);
    }
  }, [relayClient, safeAddress, ethersSigner]);

  return { isDeploying, ensureSafe };
}
