import { useCallback, useState } from "react";
import { RelayClient } from "@polymarket/builder-relayer-client";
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
      console.log("Checking Safe deployment status...");
      console.log("  Safe address:", safeAddress);
      
      // IMPORTANT: Check with Polymarket's relayer first, NOT just on-chain
      // A Safe may be deployed on-chain but not registered with Polymarket
      // Only Safes deployed through their relayer are registered and can have API keys
      let relayerKnowsSafe = false;
      try {
        relayerKnowsSafe = await relayClient.getDeployed(safeAddress);
        console.log("  Relayer knows about Safe:", relayerKnowsSafe);
      } catch (err: any) {
        console.log("  Relayer check failed:", err?.message);
        relayerKnowsSafe = false;
      }

      // Check if Safe is deployed on-chain
      let isDeployedOnChain = false;
      if (ethersSigner.provider) {
        const code = await ethersSigner.provider.getCode(safeAddress);
        isDeployedOnChain = code !== null && code !== "0x";
        console.log("  Deployed on-chain:", isDeployedOnChain);
      }

      // If relayer knows about the Safe, we're good
      if (relayerKnowsSafe) {
        console.log("✅ Safe is registered with Polymarket relayer");
        return;
      }

      // If Safe is on-chain but relayer doesn't know about it, we have a problem
      // This Safe was likely deployed via Safe Protocol Kit, not Polymarket's relayer
      if (isDeployedOnChain && !relayerKnowsSafe) {
        console.warn("⚠️ Safe is deployed on-chain but NOT registered with Polymarket");
        console.warn("  This Safe was likely deployed via Safe Protocol Kit, not Polymarket's relayer.");
        console.warn("  API key creation may fail because Polymarket doesn't recognize this Safe.");
        console.warn("  Attempting to register with relayer via deploy()...");
        
        // Try deploying anyway - the relayer might register it even if it's already deployed
        // or it might fail gracefully
        try {
          const response = await relayClient.deploy();
          console.log("  Deploy request sent, waiting...");
          await response.wait();
          console.log("✅ Safe registration with Polymarket relayer succeeded");
          return;
        } catch (deployError: any) {
          console.warn("  Relayer deploy() failed:", deployError?.message);
          // Check if it's now registered despite the error
          try {
            const nowKnown = await relayClient.getDeployed(safeAddress);
            if (nowKnown) {
              console.log("✅ Safe is now registered with relayer (despite deploy error)");
              return;
            }
          } catch {}
          
          // If we still can't register, warn but continue - maybe API key creation will work
          console.warn("⚠️ Could not register existing Safe with Polymarket relayer.");
          console.warn("  API key creation may fail. Consider using a new email to create a fresh account.");
          return;
        }
      }

      // Safe is not deployed anywhere - deploy via relayer
      console.log("Safe not deployed, deploying via Polymarket relayer...");
      try {
        const response = await relayClient.deploy();
        console.log("  Deployment transaction sent, waiting for confirmation...");
        const result = await response.wait();
        console.log("✅ Safe deployed via Polymarket relayer");
        if (result?.transactionHash) {
          console.log("  Transaction hash:", result.transactionHash);
        }
        
        // Verify it's actually deployed now
        if (ethersSigner.provider) {
          for (let i = 0; i < 5; i++) {
            await new Promise(resolve => setTimeout(resolve, 1000 * (i + 1)));
            const newCode = await ethersSigner.provider.getCode(safeAddress);
            if (newCode && newCode !== "0x") {
              console.log("✅ Safe deployment verified on-chain");
              return;
            }
            if (i < 4) {
              console.log(`  Safe not yet visible on-chain, retrying... (attempt ${i + 2}/5)`);
            }
          }
          console.warn("  Warning: Safe not visible on-chain after deployment confirmation");
        }
      } catch (error: any) {
        // Check if Safe got deployed despite the error
        if (ethersSigner.provider) {
          const code = await ethersSigner.provider.getCode(safeAddress);
          if (code && code !== "0x") {
            console.log("✅ Safe is deployed on-chain (deployment succeeded despite error)");
            return;
          }
        }
        throw new Error(
          `Failed to deploy Safe: ${error?.message || "Unknown error"}. ` +
          `Ensure POLYMARKET_BUILDER_API_KEY, POLYMARKET_BUILDER_SECRET, and POLYMARKET_BUILDER_PASSPHRASE ` +
          `are set in frontend/.env.local`
        );
      }
    } finally {
      setIsDeploying(false);
    }
  }, [relayClient, safeAddress, ethersSigner]);

  return { isDeploying, ensureSafe };
}
