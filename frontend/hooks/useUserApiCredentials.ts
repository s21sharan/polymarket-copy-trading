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

    // Guard: Don't create API keys if signer isn't ready
    // This prevents errors during onboarding when wallet isn't fully initialized
    try {
      const address = await ethersSigner.getAddress();
      if (!address) {
        console.warn("resolveCredentials: Signer address not available, skipping API key creation");
        return null;
      }
    } catch (err) {
      console.warn("resolveCredentials: Signer not ready, skipping API key creation", err);
      return null;
    }

    // Ensure signer is ready by getting the address (with retry)
    // Magic Link needs time to fully initialize the provider
    let signerAddress: string | null = null;
    
    for (let attempt = 0; attempt < 5; attempt++) {
      try {
        signerAddress = await ethersSigner.getAddress();
        if (signerAddress) {
          console.log(`resolveCredentials: Signer address retrieved (attempt ${attempt + 1})`);
          break;
        }
      } catch (err) {
        if (attempt < 4) {
          console.log(`resolveCredentials: Signer not ready (attempt ${attempt + 1}/5), waiting...`);
          await new Promise(resolve => setTimeout(resolve, 500));
        }
      }
    }
    
    if (!signerAddress) {
      throw new Error("Signer not available after retries. Please ensure your wallet is fully connected.");
    }

    // Critical: Wait for Magic Link provider to be fully initialized
    // This ensures the signer can actually sign when createApiKey is called
    console.log("resolveCredentials: Waiting for Magic Link provider to be fully ready...");
    await new Promise(resolve => setTimeout(resolve, 1500));

    // Verify signer can actually sign before attempting API key operations
    // This prevents timing issues where signer exists but can't sign yet
    try {
      const testMessage = "api-key-signature-test";
      await Promise.race([
        ethersSigner.signMessage(testMessage),
        new Promise((_, reject) => 
          setTimeout(() => reject(new Error("Sign test timeout")), 3000)
        )
      ]);
      console.log("resolveCredentials: Signer verified - can sign messages");
    } catch (signTestErr: any) {
      console.warn("resolveCredentials: Signer test failed, waiting longer...", signTestErr.message);
      // Wait a bit more if signer isn't ready
      await new Promise(resolve => setTimeout(resolve, 1000));
    }

    console.log("resolveCredentials: Creating API credentials...");
    const tempClient = new ClobClient(CLOB_BASE_URL, CHAIN_ID, ethersSigner);
    let creds: UserApiCredentials;

    // Check if user has cached credentials - if yes, they might have an existing API key
    // If no cached credentials, skip deriveApiKey entirely (new user) and create new key
    const hasCachedCreds = typeof window !== "undefined" && window.localStorage.getItem(STORAGE_KEY);
    
    if (hasCachedCreds) {
      // User has cached credentials, might have existing API key on Polymarket side
      // Try to derive it first
      try {
        console.log("resolveCredentials: Attempting to derive existing API key...");
        creds = (await tempClient.deriveApiKey()) as UserApiCredentials;
        console.log("resolveCredentials: Successfully derived API key");
      } catch (error: any) {
        const errorMessage = error?.response?.data?.error || error?.message || String(error);
        const isNoKeyError = 
          errorMessage?.includes("Could not derive api key") ||
          errorMessage?.includes("derive api key") ||
          (error?.response?.status === 400 && errorMessage?.toLowerCase().includes("derive"));
        
        if (isNoKeyError) {
          // Expected: cached creds are stale, create new key
          console.log("resolveCredentials: Cached credentials are stale, creating new API key...");
          if (typeof window !== "undefined") {
            window.localStorage.removeItem(STORAGE_KEY);
          }
        } else {
          // Unexpected error - might be a timing/signer issue, wait and retry once
          console.warn("resolveCredentials: Unexpected error during derive, waiting and retrying once...", errorMessage);
          await new Promise(resolve => setTimeout(resolve, 1000));
          
          try {
            console.log("resolveCredentials: Retrying deriveApiKey...");
            creds = (await tempClient.deriveApiKey()) as UserApiCredentials;
            console.log("resolveCredentials: Successfully derived API key on retry");
          } catch (retryError: any) {
            const retryErrorMessage = retryError?.response?.data?.error || retryError?.message || String(retryError);
            const isRetryNoKeyError = 
              retryErrorMessage?.includes("Could not derive api key") ||
              retryErrorMessage?.includes("derive api key") ||
              (retryError?.response?.status === 400 && retryErrorMessage?.toLowerCase().includes("derive"));
            
            if (isRetryNoKeyError) {
              console.log("resolveCredentials: Retry confirmed no existing key, creating new one...");
            } else {
              console.warn("resolveCredentials: Retry also failed, will attempt to create new key...", retryErrorMessage);
            }
            // Fall through to createApiKey
          }
        }
        
        // If we don't have creds yet, create a new API key
        if (!creds) {
          try {
            creds = (await tempClient.createApiKey()) as UserApiCredentials;
            console.log("resolveCredentials: Successfully created new API key");
          } catch (createError: any) {
            const createErrorMessage = createError?.response?.data?.error || createError?.message || String(createError);
            console.error("resolveCredentials: Failed to create API key:", createErrorMessage);
            throw new Error(`Failed to create API credentials: ${createErrorMessage}`);
          }
        }
      }
    } else {
      // New user - no cached credentials, skip deriveApiKey entirely
      // This prevents the "Could not derive api key" error for new users
      console.log("resolveCredentials: New user detected (no cached credentials), creating new API key...");
      try {
        creds = (await tempClient.createApiKey()) as UserApiCredentials;
        console.log("resolveCredentials: Successfully created new API key");
      } catch (createError: any) {
        const createErrorMessage = createError?.response?.data?.error || createError?.message || String(createError);
        // Check if this is a "Could not create api key" error - this can happen during onboarding
        // when the wallet isn't fully ready yet. Don't throw in this case, just log and return null.
        if (createErrorMessage?.includes("Could not create api key") || 
            createErrorMessage?.includes("Could not create") ||
            (createError?.response?.status === 400 && createErrorMessage?.toLowerCase().includes("create"))) {
          console.warn("resolveCredentials: API key creation failed (wallet may not be ready), returning null:", createErrorMessage);
          return null;
        }
        console.error("resolveCredentials: Failed to create API key:", createErrorMessage);
        throw new Error(`Failed to create API credentials: ${createErrorMessage}`);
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
