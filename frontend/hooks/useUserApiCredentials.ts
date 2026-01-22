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
    if (!ethersSigner) {
      console.warn("resolveCredentials: No ethersSigner available");
      return null;
    }
    if (credentials) {
      console.log("resolveCredentials: Using cached credentials");
      return credentials;
    }

    console.log("resolveCredentials: Creating/deriving API credentials...");
    const tempClient = new ClobClient(CLOB_BASE_URL, CHAIN_ID, ethersSigner);
    let creds: UserApiCredentials;

    try {
      console.log("resolveCredentials: Attempting to derive API key...");
      creds = (await tempClient.deriveApiKey()) as UserApiCredentials;
      console.log("resolveCredentials: Successfully derived API key");
    } catch (error: any) {
      // deriveApiKey can fail if no key exists yet - that's expected for new users
      const errorMessage = error?.response?.data?.error || error?.message || String(error);
      console.log("resolveCredentials: Derive failed (this is normal for new users), attempting to create new API key...", errorMessage);
      try {
        creds = (await tempClient.createApiKey()) as UserApiCredentials;
        console.log("resolveCredentials: Successfully created API key");
      } catch (createError: any) {
        const createErrorMessage = createError?.response?.data?.error || createError?.message || String(createError);
        console.error("resolveCredentials: Failed to create API key:", createErrorMessage);
        throw new Error(`Failed to get API credentials: ${createErrorMessage}`);
      }
    }

    if (!creds || !creds.key || !creds.secret || !creds.passphrase) {
      throw new Error("API credentials are missing required fields");
    }

    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(creds));
    setCredentials(creds);
    console.log("resolveCredentials: Credentials saved and returned");
    return creds;
  }, [credentials, ethersSigner]);

  return { credentials, resolveCredentials };
}
