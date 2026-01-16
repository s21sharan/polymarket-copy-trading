import { useMemo } from "react";
import { RelayClient } from "@polymarket/builder-relayer-client";
import { BuilderConfig } from "@polymarket/builder-signing-sdk";
import { useWallet } from "../providers/WalletContext";

const RELAY_URL = "https://relayer-v2.polymarket.com/";
const CHAIN_ID = 137;

export default function useRelayClient() {
  const { ethersSigner } = useWallet();

  return useMemo(() => {
    if (!ethersSigner) return undefined;
    const builderConfig = new BuilderConfig({
      remoteBuilderConfig: {
        url: "/api/polymarket/sign",
      },
    });
    return new RelayClient(RELAY_URL, CHAIN_ID, ethersSigner, builderConfig);
  }, [ethersSigner]);
}
