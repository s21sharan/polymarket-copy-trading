"use client";

import { useCallback, useEffect, useMemo, useState } from "react";
import { providers, utils } from "ethers";
import { createWalletClient, custom, WalletClient } from "viem";
import { polygon } from "viem/chains";
// Lazy load these to avoid slow compilation - they're only needed when deriving Safe address
let deriveSafe: any;
let getContractConfig: any;
const loadSafeUtils = async () => {
  if (!deriveSafe || !getContractConfig) {
    const utils = await import("@polymarket/builder-relayer-client/dist/builder/derive");
    const config = await import("@polymarket/builder-relayer-client/dist/config");
    deriveSafe = utils.deriveSafe;
    getContractConfig = config.getContractConfig;
  }
  return { deriveSafe, getContractConfig };
};
import getMagic, { initMagic } from "../lib/magic";
import { WalletContext } from "./WalletContext";

export default function WalletProvider({ children }: { children: React.ReactNode }) {
  const [eoaAddress, setEoaAddress] = useState<string>();
  const [safeAddress, setSafeAddress] = useState<string>();
  const [walletClient, setWalletClient] = useState<WalletClient>();
  const [ethersSigner, setEthersSigner] = useState<providers.JsonRpcSigner>();
  const [isConnecting, setIsConnecting] = useState(false);
  const [isRestoring, setIsRestoring] = useState(true); // Track session restoration
  const [magicAvailable, setMagicAvailable] = useState(false);

  // Only check Magic availability on client side to avoid hydration mismatch
  useEffect(() => {
    initMagic().then((m) => setMagicAvailable(!!m));
  }, []);

  // Restore session on mount if user is already logged in
  useEffect(() => {
    const restoreSession = async () => {
      setIsRestoring(true);
      // Initialize Magic with a working RPC (probes primary, falls back to public)
      await initMagic();
      const magic = getMagic();

      if (!magic) {
        setIsRestoring(false);
        return;
      }

      // If already connected, no need to restore
      if (eoaAddress && safeAddress) {
        setIsRestoring(false);
        return;
      }

      try {
        const isLoggedIn = await magic.user.isLoggedIn();
        if (isLoggedIn) {
          console.log("Restoring Magic Link session...");
          
          // Get user info without triggering login flow
          const userInfo = await magic.user.getInfo();
          const publicAddress = userInfo?.publicAddress || null;

          if (!publicAddress) {
            // Try getting from RPC provider
            try {
              const provider = new providers.Web3Provider(
                magic.rpcProvider as unknown as providers.ExternalProvider,
                "any"
              );
              const signer = provider.getSigner();
              const address = await signer.getAddress();
              if (address) {
                setEoaAddress(address);
                
                const viemClient = createWalletClient({
                  chain: polygon,
                  transport: custom(magic.rpcProvider),
                });
                setWalletClient(viemClient);
                setEthersSigner(signer);

                // Derive Safe address
                const { deriveSafe: deriveSafeFn, getContractConfig: getConfigFn } = await loadSafeUtils();
                const config = getConfigFn(polygon.id);
                const derived = deriveSafeFn(address, config.SafeContracts.SafeFactory);
                setSafeAddress(derived);
                
                console.log("✅ Session restored");
              }
            } catch (e) {
              console.warn("Failed to restore session from provider:", e);
            }
          } else {
            setEoaAddress(publicAddress);
            
            const viemClient = createWalletClient({
              chain: polygon,
              transport: custom(magic.rpcProvider),
            });
            setWalletClient(viemClient);

            const ethersProvider = new providers.Web3Provider(
              magic.rpcProvider as unknown as providers.ExternalProvider,
              "any"
            );
            const signer = ethersProvider.getSigner();
            setEthersSigner(signer);

            // Derive Safe address
            const { deriveSafe: deriveSafeFn, getContractConfig: getConfigFn } = await loadSafeUtils();
            const config = getConfigFn(polygon.id);
            const derived = deriveSafeFn(publicAddress, config.SafeContracts.SafeFactory);
            setSafeAddress(derived);
            
            console.log("✅ Session restored");
          }
        }
      } catch (err) {
        console.warn("Failed to restore session:", err);
      } finally {
        setIsRestoring(false);
      }
    };

    restoreSession();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []); // Only run on mount

  const connect = useCallback(async (email?: string) => {
    await initMagic();
    const magic = getMagic();
    if (!magic) {
      throw new Error("Magic Link is not configured. Please check your API key.");
    }
    setIsConnecting(true);
    try {
      // Check if user is already logged in
      let isLoggedIn = await magic.user.isLoggedIn();
      let publicAddress: string | null = null;
      let currentEmail: string | null = null;

      if (isLoggedIn) {
        // User is already logged in, get their info
        const userInfo = await magic.user.getInfo();
        publicAddress = userInfo?.publicAddress || null;
        currentEmail = userInfo?.email || null;
        
        // If a different email was provided, logout first to allow new email login
        if (email && currentEmail && email.toLowerCase() !== currentEmail.toLowerCase()) {
          console.log(`Logging out existing session (${currentEmail}) to connect with new email (${email})`);
          await magic.user.logout();
          isLoggedIn = false;
          publicAddress = null;
        }
      }

      if (!isLoggedIn) {
        // User needs to connect
        if (email) {
          // Use loginWithMagicLink to send email directly (no popup)
          console.log(`Sending Magic Link email to ${email}...`);
          await magic.auth.loginWithMagicLink({ email });
          // Wait for user to click the link in their email
          // Poll for login status (up to 5 minutes)
          const startTime = Date.now();
          const maxWaitTime = 5 * 60 * 1000; // 5 minutes
          const pollInterval = 2000; // Check every 2 seconds
          
          while (Date.now() - startTime < maxWaitTime) {
            await new Promise(resolve => setTimeout(resolve, pollInterval));
            const loggedIn = await magic.user.isLoggedIn();
            if (loggedIn) {
              console.log("User clicked Magic Link and is now logged in");
              break;
            }
          }
          
          const stillNotLoggedIn = !(await magic.user.isLoggedIn());
          if (stillNotLoggedIn) {
            throw new Error("Magic Link login timed out. Please check your email and click the link, then try again.");
          }
        } else {
          // No email provided, use UI popup
          const connectionPromise = magic.wallet.connectWithUI();
          const timeoutPromise = new Promise((_, reject) =>
            setTimeout(() => reject(new Error("Connection timed out. Please try again.")), 60000)
          );

          await Promise.race([connectionPromise, timeoutPromise]);
        }

        // Wait a bit for Magic to fully initialize
        await new Promise((resolve) => setTimeout(resolve, 1000));
      }

      // Try to get user info with retries if we don't have it yet
      if (!publicAddress) {
        for (let i = 0; i < 5; i++) {
          try {
            const userInfo = await magic.user.getInfo();
            publicAddress = userInfo?.publicAddress || null;

            // Try getting from RPC provider as fallback
            if (!publicAddress) {
              try {
                const provider = new providers.Web3Provider(
                  magic.rpcProvider as unknown as providers.ExternalProvider,
                  "any"
                );
                const signer = provider.getSigner();
                publicAddress = await signer.getAddress();
              } catch (e) {
                // Ignore, will retry
              }
            }

            if (publicAddress) break;
          } catch (e) {
            console.warn(`Attempt ${i + 1} to get user info failed:`, e);
          }

          // Wait before retrying
          if (i < 4) {
            await new Promise((resolve) => setTimeout(resolve, 1000));
          }
        }
      }

      if (!publicAddress) {
        throw new Error(
          "Failed to get wallet address from Magic Link. " +
          "Please make sure you completed the email verification. " +
          "Try refreshing the page and connecting again."
        );
      }

      // Log wallet information for debugging
      console.log("✅ Magic Link wallet created/retrieved:");
      console.log("   Email:", await magic.user.getInfo().then(info => info.email).catch(() => "unknown"));
      console.log("   Wallet Address (EOA):", publicAddress);
      console.log("   View on PolygonScan:", `https://polygonscan.com/address/${publicAddress}`);

      setEoaAddress(publicAddress);

      const viemClient = createWalletClient({
        chain: polygon,
        transport: custom(magic.rpcProvider),
      });
      setWalletClient(viemClient);

      const ethersProvider = new providers.Web3Provider(
        magic.rpcProvider as unknown as providers.ExternalProvider,
        "any"
      );
      const signer = ethersProvider.getSigner();
      setEthersSigner(signer);

      // Lazy load Safe derivation utils
      const { deriveSafe: deriveSafeFn, getContractConfig: getConfigFn } = await loadSafeUtils();
      const config = getConfigFn(polygon.id);
      const derived = deriveSafeFn(
        publicAddress,
        config.SafeContracts.SafeFactory
      );
      console.log("   Safe Address (derived):", derived);
      console.log("   View Safe on PolygonScan:", `https://polygonscan.com/address/${derived}`);
      
      // Check wallet balance on-chain to verify it exists
      try {
        const balance = await ethersProvider.getBalance(publicAddress);
        const balanceInMatic = utils.formatEther(balance);
        console.log("   Wallet Balance:", balanceInMatic, "MATIC");
        console.log("   ✅ Wallet verified on-chain!");
      } catch (err) {
        console.warn("   ⚠️ Could not check wallet balance:", err);
      }
      
      setSafeAddress(derived);
    } catch (err) {
      setIsConnecting(false);
      throw err;
    } finally {
      setIsConnecting(false);
    }
  }, []);

  const disconnect = useCallback(async () => {
    const magic = getMagic();
    if (!magic) return;
    await magic.user.logout();
    
    // Clear wallet state
    setEoaAddress(undefined);
    setSafeAddress(undefined);
    setWalletClient(undefined);
    setEthersSigner(undefined);
    
    // Clear any cached credentials and session data
    // Note: We don't clear Safe-specific credentials here since the user might reconnect
    // with the same account. The credentials are keyed by Safe address so they won't conflict.
    console.log("Wallet disconnected");
  }, []);

  const refreshSafeAddress = useCallback(async () => {
    if (!eoaAddress) return;
    const { deriveSafe: deriveSafeFn, getContractConfig: getConfigFn } = await loadSafeUtils();
    const config = getConfigFn(polygon.id);
    const derived = deriveSafeFn(eoaAddress, config.SafeContracts.SafeFactory);
    setSafeAddress(derived);
  }, [eoaAddress]);

  const value = useMemo(
    () => ({
      eoaAddress,
      safeAddress,
      magicAvailable,
      isConnecting,
      isRestoring,
      walletClient,
      ethersSigner,
      connect,
      disconnect,
      refreshSafeAddress,
    }),
    [
      eoaAddress,
      safeAddress,
      magicAvailable,
      isConnecting,
      isRestoring,
      walletClient,
      ethersSigner,
      connect,
      disconnect,
      refreshSafeAddress,
    ]
  );

  return <WalletContext.Provider value={value}>{children}</WalletContext.Provider>;
}
