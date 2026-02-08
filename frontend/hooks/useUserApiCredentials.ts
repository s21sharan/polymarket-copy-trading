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

// Storage key includes the Safe address to prevent credential conflicts
const getStorageKey = (safeAddress: string) => `polymarket.copytrader.creds.${safeAddress.toLowerCase()}`;

export default function useUserApiCredentials() {
  const { ethersSigner, safeAddress } = useWallet();
  const [credentials, setCredentials] = useState<UserApiCredentials | null>(() => {
    if (typeof window === "undefined" || !safeAddress) return null;
    const raw = window.localStorage.getItem(getStorageKey(safeAddress));
    return raw ? (JSON.parse(raw) as UserApiCredentials) : null;
  });

  const resolveCredentials = useCallback(async () => {
    if (!ethersSigner) {
      console.warn("resolveCredentials: No ethersSigner available");
      return null;
    }
    
    if (!safeAddress) {
      console.warn("resolveCredentials: No Safe address available, skipping API key creation");
      return null;
    }

    // Check for cached credentials for this specific Safe address
    const storageKey = getStorageKey(safeAddress);
    const cachedRaw = window.localStorage.getItem(storageKey);
    if (cachedRaw) {
      const cached = JSON.parse(cachedRaw) as UserApiCredentials;
      if (cached.key && cached.secret && cached.passphrase) {
        console.log("resolveCredentials: Using cached credentials for Safe:", safeAddress);
        setCredentials(cached);
        return cached;
      }
    }

    // Guard: Don't create API keys if signer isn't ready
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
    let signerAddress: string | null = null;
    
    for (let attempt = 0; attempt < 5; attempt++) {
      try {
        signerAddress = await ethersSigner.getAddress();
        if (signerAddress) {
          console.log(`resolveCredentials: Signer address retrieved (attempt ${attempt + 1}):`, signerAddress);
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

    // Wait for Magic Link provider to be fully initialized
    console.log("resolveCredentials: Waiting for Magic Link provider to be fully ready...");
    await new Promise(resolve => setTimeout(resolve, 1500));

    // Verify signer can actually sign before attempting API key operations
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
      await new Promise(resolve => setTimeout(resolve, 1000));
    }

    console.log("resolveCredentials: Creating API credentials...");
    console.log("  EOA Address (signer):", signerAddress);
    console.log("  Safe Address (funder):", safeAddress);
    
    // IMPORTANT: For API key creation, use a BASIC client with just the signer
    // Do NOT pass signatureType or funder - those are only for order signing
    // This matches the official Polymarket example:
    // https://github.com/Polymarket/magic-safe-builder-example
    const tempClient = new ClobClient(
      CLOB_BASE_URL, 
      CHAIN_ID, 
      ethersSigner
      // No credentials, signatureType, or funder for API key creation
    );
    
    let creds: UserApiCredentials;

    // Helper to validate credentials
    const isValidCreds = (c: any): c is UserApiCredentials => {
      return c && typeof c.key === 'string' && c.key.length > 0 &&
             typeof c.secret === 'string' && c.secret.length > 0 &&
             typeof c.passphrase === 'string' && c.passphrase.length > 0;
    };

    // Try to derive existing credentials first (for returning users)
    // Fall back to creating new credentials if derive fails
    try {
      console.log("resolveCredentials: Trying to derive existing API key...");
      const derivedCreds = await tempClient.deriveApiKey();
      
      // Validate - deriveApiKey may return empty object on failure instead of throwing
      if (isValidCreds(derivedCreds)) {
        creds = derivedCreds as UserApiCredentials;
        console.log("resolveCredentials: Successfully derived existing API key");
      } else {
        console.log("resolveCredentials: deriveApiKey returned invalid credentials, creating new key...");
        throw new Error("Invalid derived credentials");
      }
    } catch (deriveError: any) {
      console.log("resolveCredentials: deriveApiKey failed, creating new key...", deriveError?.message);
      
      try {
        // Create new credentials without a nonce (let Polymarket handle it)
        const createdCreds = await tempClient.createApiKey();
        
        // Validate - createApiKey may also return empty object on failure
        if (isValidCreds(createdCreds)) {
          creds = createdCreds as UserApiCredentials;
          console.log("resolveCredentials: Successfully created new API key");
        } else {
          console.error("resolveCredentials: createApiKey returned invalid credentials:", createdCreds);
          throw new Error("createApiKey returned invalid credentials");
        }
      } catch (createError: any) {
        const createErrorMessage = createError?.response?.data?.error || createError?.message || String(createError);
        
        // Check if this is a "Could not create api key" error - wallet may not be ready
        if (createErrorMessage?.includes("Could not create api key") || 
            createErrorMessage?.includes("Could not create") ||
            createErrorMessage?.includes("Invalid funder") ||
            (createError?.response?.status === 400 && createErrorMessage?.toLowerCase().includes("create"))) {
          console.warn("resolveCredentials: API key creation failed (wallet may not be registered with Polymarket):", createErrorMessage);
          console.warn("The Safe wallet must be deployed via Polymarket's relayer before API keys can be created.");
          return null;
        }
        
        console.error("resolveCredentials: Failed to create API key:", createErrorMessage);
        throw new Error(`Failed to create API credentials: ${createErrorMessage}`);
      }
    }

    if (!creds || !creds.key || !creds.secret || !creds.passphrase) {
      throw new Error("API credentials are missing required fields");
    }

    // Store credentials keyed by Safe address
    window.localStorage.setItem(storageKey, JSON.stringify(creds));
    setCredentials(creds);
    console.log("resolveCredentials: Credentials saved for Safe:", safeAddress);
    console.log("  API Key prefix:", creds.key.substring(0, 8));
    return creds;
  }, [ethersSigner, safeAddress]);

  // Clear credentials (for logout or when switching accounts)
  const clearCredentials = useCallback(() => {
    if (safeAddress) {
      window.localStorage.removeItem(getStorageKey(safeAddress));
    }
    setCredentials(null);
  }, [safeAddress]);

  return { credentials, resolveCredentials, clearCredentials };
}
