import { useMemo } from "react";
import { ClobClient } from "@polymarket/clob-client";
import { BuilderConfig } from "@polymarket/builder-signing-sdk";
import { useWallet } from "../providers/WalletContext";
import { UserApiCredentials } from "./useUserApiCredentials";

const CLOB_BASE_URL = "https://clob.polymarket.com";
const CHAIN_ID = 137;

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

export default function useClobClient(credentials?: UserApiCredentials | null) {
  const { ethersSigner, safeAddress } = useWallet();

  return useMemo(() => {
    if (!ethersSigner || !credentials || !safeAddress) return undefined;

    const builderConfig = new BuilderConfig({
      remoteBuilderConfig: {
        url: getApiUrl(),
      },
    });

    return new ClobClient(
      CLOB_BASE_URL,
      CHAIN_ID,
      ethersSigner,
      credentials,
      2,
      safeAddress,
      undefined,
      false,
      builderConfig
    );
  }, [credentials, ethersSigner, safeAddress]);
}
