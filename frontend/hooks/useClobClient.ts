import { useMemo } from "react";
import { ClobClient } from "@polymarket/clob-client";
import { BuilderConfig } from "@polymarket/builder-signing-sdk";
import { useWallet } from "../providers/WalletContext";
import { UserApiCredentials } from "./useUserApiCredentials";

const CLOB_BASE_URL = "https://clob.polymarket.com";
const CHAIN_ID = 137;

export default function useClobClient(credentials?: UserApiCredentials | null) {
  const { ethersSigner, safeAddress } = useWallet();

  return useMemo(() => {
    if (!ethersSigner || !credentials || !safeAddress) return undefined;

    const builderConfig = new BuilderConfig({
      remoteBuilderConfig: {
        url: "/api/polymarket/sign",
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
