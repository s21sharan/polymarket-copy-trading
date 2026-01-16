import { useCallback, useState } from "react";
import { RelayClient } from "@polymarket/builder-relayer-client";
import { useWallet } from "../providers/WalletContext";

export default function useSafeDeployment(relayClient?: RelayClient) {
  const { safeAddress } = useWallet();
  const [isDeploying, setIsDeploying] = useState(false);

  const ensureSafe = useCallback(async () => {
    if (!relayClient || !safeAddress) return;
    setIsDeploying(true);
    try {
      const deployed = await relayClient.getDeployed(safeAddress);
      if (!deployed) {
        const response = await relayClient.deploy();
        await response.wait();
      }
    } finally {
      setIsDeploying(false);
    }
  }, [relayClient, safeAddress]);

  return { isDeploying, ensureSafe };
}
