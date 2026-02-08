import { useMemo } from "react";
import { RelayClient } from "@polymarket/builder-relayer-client";
import { BuilderConfig } from "@polymarket/builder-signing-sdk";
import { useWallet } from "../providers/WalletContext";

const RELAY_URL = "https://relayer-v2.polymarket.com/";
const CHAIN_ID = 137;

// RelayerTxType values (from builder-relayer-client)
// SAFE = "SAFE", PROXY = "PROXY"
const RELAYER_TX_TYPE_SAFE = "SAFE";

// Get the base URL for API routes
const getApiUrl = () => {
  if (typeof window !== "undefined") {
    return `${window.location.origin}/api/polymarket/sign`;
  }
  // Fallback for SSR (shouldn't happen in this hook, but just in case)
  return process.env.NEXT_PUBLIC_API_URL 
    ? `${process.env.NEXT_PUBLIC_API_URL}/api/polymarket/sign`
    : "http://localhost:30001/api/polymarket/sign";
};

export default function useRelayClient() {
  const { ethersSigner } = useWallet();

  return useMemo(() => {
    if (!ethersSigner) return undefined;
    const builderConfig = new BuilderConfig({
      remoteBuilderConfig: {
        url: getApiUrl(),
      },
    });
    // Use SAFE wallet type - this matches how we deploy the wallet
    return new RelayClient(
      RELAY_URL,
      CHAIN_ID,
      ethersSigner,
      builderConfig,
      RELAYER_TX_TYPE_SAFE as any
    );
  }, [ethersSigner]);
}
