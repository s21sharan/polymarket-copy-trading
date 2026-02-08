import { useCallback, useMemo, useState } from "react";
import { RelayClient } from "@polymarket/builder-relayer-client";
import useRelayClient from "./useRelayClient";
import useUserApiCredentials from "./useUserApiCredentials";
import useSafeDeployment from "./useSafeDeployment";
import useTokenApprovals from "./useTokenApprovals";
import useClobClient from "./useClobClient";
import useSessionKeyAuthorization from "./useSessionKeyAuthorization";
import { useWallet } from "../providers/WalletContext";
import {
  createMagicSession,
  createSessionKey,
} from "../lib/api";

const STEPS = [
  "Initialize relay",
  "Deploy safe",
  "Fetch API credentials",
  "Check approvals",
  "Create Magic session",
  "Ready",
];

export default function useTradingSession() {
  const relayClient = useRelayClient();
  const { credentials, resolveCredentials, clearCredentials } = useUserApiCredentials();
  const { ensureSafe } = useSafeDeployment(relayClient);
  const { ensureApprovals } = useTokenApprovals(relayClient);
  const clobClient = useClobClient(credentials);
  const { eoaAddress, safeAddress } = useWallet();
  const [magicSessionId, setMagicSessionId] = useState<string>();
  const [sessionKeyId, setSessionKeyId] = useState<string>();
  const [sessionKeyAddress, setSessionKeyAddress] = useState<string>();
  const [sessionKeyPolicyHash, setSessionKeyPolicyHash] = useState<string>();
  const [sessionKeyExpiry, setSessionKeyExpiry] = useState<bigint>();

  const [currentStepIndex, setCurrentStepIndex] = useState(0);
  const [isInitializing, setIsInitializing] = useState(false);
  const [error, setError] = useState<string>();

  const initialize = useCallback(async () => {
    if (!relayClient) {
      setError("Relay client not ready yet.");
      return;
    }

    if (!eoaAddress || !safeAddress) {
      setError("Wallet not connected. Please connect with Magic Link first.");
      return;
    }

    console.log("=== Starting Trading Session Initialization ===");
    console.log("EOA Address:", eoaAddress);
    console.log("Safe Address:", safeAddress);

    setIsInitializing(true);
    setError(undefined);
    setCurrentStepIndex(0);

    try {
      // Step 1: Deploy Safe via Polymarket Relayer
      console.log("Step 1: Deploying Safe via Polymarket Relayer...");
      setCurrentStepIndex(1);
      await ensureSafe();
      console.log("✅ Safe deployment complete");

      // Step 2: Get API credentials
      console.log("Step 2: Getting API credentials...");
      setCurrentStepIndex(2);
      const creds = await resolveCredentials();
      if (!creds) {
        throw new Error("Failed to get API credentials. The Safe may not be properly registered with Polymarket.");
      }
      console.log("✅ API credentials obtained (key prefix:", creds.key.substring(0, 8) + "...)");

      // Step 3: Ensure token approvals (non-blocking - can be done later)
      console.log("Step 3: Checking token approvals...");
      setCurrentStepIndex(3);
      try {
        await ensureApprovals();
        console.log("✅ Token approvals complete");
      } catch (approvalError: any) {
        console.warn("⚠️ Token approval failed (non-blocking):", approvalError?.message);
        console.warn("   You may need to set approvals before trading, but onboarding can continue.");
      }

      // Step 4: Create Magic session in our backend
      console.log("Step 4: Creating Magic session in backend...");
      setCurrentStepIndex(4);
      const magicSession = await createMagicSession({
        follower_wallet_address: safeAddress,
        magic_eoa_address: eoaAddress,
        safe_proxy_address: safeAddress,
        clob_api_key: creds.key,
        clob_api_secret: creds.secret,
        clob_api_passphrase: creds.passphrase,
      });
      setMagicSessionId(magicSession.magic_session_id);
      console.log("✅ Magic session created:", magicSession.magic_session_id);

      setCurrentStepIndex(5);
      console.log("=== Trading Session Ready ===");
    } catch (err) {
      console.error("Trading session initialization failed:", err);
      setError(
        err instanceof Error ? err.message : "Failed to initialize trading session."
      );
    } finally {
      setIsInitializing(false);
    }
  }, [
    ensureApprovals,
    ensureSafe,
    relayClient,
    resolveCredentials,
    eoaAddress,
    safeAddress,
  ]);

  const reset = useCallback(() => {
    setError(undefined);
    setCurrentStepIndex(0);
  }, []);

  const state = useMemo(
    () => ({
      relayClient: relayClient as RelayClient | undefined,
      clobClient,
      currentStep: STEPS[currentStepIndex],
      isInitializing,
      isReady: currentStepIndex >= STEPS.length - 1,
      error,
      initialize,
      reset,
      magicSessionId,
      sessionKeyId,
      sessionKeyAddress,
      sessionKeyPolicyHash,
      sessionKeyExpiry,
    }),
    [
      relayClient,
      clobClient,
      currentStepIndex,
      isInitializing,
      error,
      initialize,
      reset,
      magicSessionId,
      sessionKeyId,
      sessionKeyAddress,
      sessionKeyPolicyHash,
      sessionKeyExpiry,
    ]
  );

  return state;
}
