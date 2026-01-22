import { useCallback, useState } from "react";
import { RelayClient } from "@polymarket/builder-relayer-client";
import { providers } from "ethers";
import { useWallet } from "../providers/WalletContext";

export default function useSafeDeployment(relayClient?: RelayClient) {
  const { safeAddress, ethersSigner } = useWallet();
  const [isDeploying, setIsDeploying] = useState(false);

  const ensureSafe = useCallback(async () => {
    if (!relayClient || !safeAddress || !ethersSigner) return;
    setIsDeploying(true);
    try {
      const deployed = await relayClient.getDeployed(safeAddress);
      if (!deployed) {
        try {
          const response = await relayClient.deploy();
          await response.wait();
        } catch (error: any) {
          // If deployment fails due to missing Builder API credentials,
          // check if the Safe is actually deployed on-chain
          if (ethersSigner.provider) {
            const code = await ethersSigner.provider.getCode(safeAddress);
            if (code && code !== "0x") {
              // Safe is already deployed, just not tracked by the relayer
              console.log("Safe is already deployed on-chain, skipping relayer deployment");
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
      }
    } finally {
      setIsDeploying(false);
    }
  }, [relayClient, safeAddress, ethersSigner]);

  return { isDeploying, ensureSafe };
}
