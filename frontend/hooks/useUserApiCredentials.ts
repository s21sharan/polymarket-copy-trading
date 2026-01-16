import { useCallback, useState } from "react";
import { ClobClient } from "@polymarket/clob-client";
import { useWallet } from "../providers/WalletContext";

const CLOB_BASE_URL = "https://clob.polymarket.com";
const CHAIN_ID = 137;

export type UserApiCredentials = {
  key: string;
  secret: string;
  passphrase: string;
};

const STORAGE_KEY = "polymarket.copytrader.creds";

export default function useUserApiCredentials() {
  const { ethersSigner } = useWallet();
  const [credentials, setCredentials] = useState<UserApiCredentials | null>(() => {
    if (typeof window === "undefined") return null;
    const raw = window.localStorage.getItem(STORAGE_KEY);
    return raw ? (JSON.parse(raw) as UserApiCredentials) : null;
  });

  const resolveCredentials = useCallback(async () => {
    if (!ethersSigner) return null;
    if (credentials) return credentials;

    const tempClient = new ClobClient(CLOB_BASE_URL, CHAIN_ID, ethersSigner);
    let creds: UserApiCredentials;

    try {
      creds = (await tempClient.deriveApiKey()) as UserApiCredentials;
    } catch (error) {
      creds = (await tempClient.createApiKey()) as UserApiCredentials;
    }

    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(creds));
    setCredentials(creds);
    return creds;
  }, [credentials, ethersSigner]);

  return { credentials, resolveCredentials };
}
