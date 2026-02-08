import { useState, useCallback } from "react";
import { useWallet } from "../providers/WalletContext";
import { useTrading } from "../providers/TradingContext";
import {
  createMagicSession,
  createSessionKey,
  createRelationship,
  activateRelationship,
  getLeaders,
  type Leader,
} from "../lib/api";
import useSessionKeyAuthorization from "./useSessionKeyAuthorization";

export type OnboardingStep = 1 | 2 | 3 | 4;

export interface OnboardingState {
  currentStep: OnboardingStep;
  email: string;
  leaders: Leader[];
  selectedLeaderId: string;
  allocation: string;
  maxPerTrade: string;
  maxTotalExposure: string;
  dailyLossLimit: string;
  isLoading: boolean;
  error?: string;
  moduleNotEnabled?: boolean;
}

export default function useOnboarding() {
  const { eoaAddress, safeAddress, connect, magicAvailable } = useWallet();
  const { initialize } = useTrading();
  const { authorizeSessionKey, checkModuleEnabled, enableModule: enableModuleFn, getModuleAddress } = useSessionKeyAuthorization();

  const [state, setState] = useState<OnboardingState>({
    currentStep: 1,
    email: "",
    leaders: [],
    selectedLeaderId: "",
    allocation: "250",
    maxPerTrade: "100",
    maxTotalExposure: "1000",
    dailyLossLimit: "50",
    isLoading: false,
  });

  const loadLeaders = useCallback(async () => {
    try {
      const leadersList = await getLeaders();
      setState((prev) => ({
        ...prev,
        leaders: leadersList,
        selectedLeaderId: leadersList.length > 0 ? leadersList[0].id : "",
      }));
    } catch (err) {
      setState((prev) => ({
        ...prev,
        error: err instanceof Error ? err.message : "Failed to load traders",
      }));
    }
  }, []);

  const handleStep1 = useCallback(
    async (email: string) => {
      if (!magicAvailable) {
        setState((prev) => ({
          ...prev,
          error: "Magic Link is not configured",
        }));
        return;
      }

      setState((prev) => ({ ...prev, email, isLoading: true, error: undefined }));

      try {
        // Pass email to connect so it can logout if different email is already logged in
        await connect(email);
        setState((prev) => ({ ...prev, currentStep: 2, isLoading: false }));
      } catch (err) {
        setState((prev) => ({
          ...prev,
          error: err instanceof Error ? err.message : "Failed to connect wallet",
          isLoading: false,
        }));
      }
    },
    [connect, magicAvailable]
  );

  const handleStep2 = useCallback(async () => {
    if (!eoaAddress || !safeAddress) {
      setState((prev) => ({
        ...prev,
        error: "Wallet not connected",
      }));
      return;
    }

    setState((prev) => ({ ...prev, isLoading: true, error: undefined }));

    try {
      // Initialize trading session (creates Safe, gets credentials, creates Magic session)
      // This already does everything we need, so we don't need to duplicate the work
      await initialize();

      // Load leaders for step 4
      await loadLeaders();

      setState((prev) => ({ ...prev, currentStep: 3, isLoading: false }));
    } catch (err) {
      setState((prev) => ({
        ...prev,
        error: err instanceof Error ? err.message : "Failed to setup trading account",
        isLoading: false,
      }));
    }
  }, [eoaAddress, safeAddress, initialize, loadLeaders]);

  const handleStep3 = useCallback(async () => {
    // Fund account step - just proceed to next step
    setState((prev) => ({ ...prev, currentStep: 4, error: undefined }));
  }, []);

  const handleStep4 = useCallback(async (skipModuleCheck = false) => {
    if (!safeAddress || !state.selectedLeaderId) {
      setState((prev) => ({
        ...prev,
        error: "Please select a trader to follow",
        moduleNotEnabled: false,
      }));
      return;
    }

    setState((prev) => ({ ...prev, isLoading: true, error: undefined, moduleNotEnabled: false }));

    try {
      if (!skipModuleCheck) {
        let isModuleEnabled = await checkModuleEnabled();
        if (!isModuleEnabled) {
          for (let i = 0; i < 3; i++) {
            await new Promise((r) => setTimeout(r, 2000));
            isModuleEnabled = await checkModuleEnabled();
            if (isModuleEnabled) break;
          }
        }
        if (!isModuleEnabled) {
          setState((prev) => ({
            ...prev,
            isLoading: false,
            moduleNotEnabled: true,
            error: undefined,
          }));
          return undefined;
        }
      }

      // Create session key with risk limits
      const sessionKey = await createSessionKey({
        follower_wallet_address: safeAddress,
        expiry_days: 7,
        max_per_market_usdc: parseFloat(state.maxPerTrade),
        max_total_exposure_usdc: parseFloat(state.maxTotalExposure),
        max_daily_loss_usdc: parseFloat(state.dailyLossLimit),
      });

      // Compute policy hash
      const policyJson = JSON.stringify({
        max_per_market_usdc: parseFloat(state.maxPerTrade),
        max_total_exposure_usdc: parseFloat(state.maxTotalExposure),
        max_daily_loss_usdc: parseFloat(state.dailyLossLimit),
        allowed_operations: ["place_order"],
        expiry_days: 7,
      });

      const encoder = new TextEncoder();
      const data = encoder.encode(policyJson);
      const hashBuffer = await crypto.subtle.digest("SHA-256", data);
      const hashArray = Array.from(new Uint8Array(hashBuffer));
      const policyHash =
        "0x" +
        hashArray
          .map((b) => b.toString(16).padStart(2, "0"))
          .join("")
          .toLowerCase();

      const expiryTimestamp = BigInt(
        Math.floor(new Date(sessionKey.valid_until).getTime() / 1000)
      );

      // Authorize session key on-chain
      await authorizeSessionKey(sessionKey.public_key, policyHash, expiryTimestamp);

      // Create relationship with session key
      const relationship = await createRelationship({
        follower_wallet: safeAddress,
        leader_id: state.selectedLeaderId,
        allocation_usdc: parseFloat(state.allocation),
        max_per_market_usdc: parseFloat(state.maxPerTrade),
        max_total_exposure_usdc: parseFloat(state.maxTotalExposure),
        max_daily_loss_usdc: parseFloat(state.dailyLossLimit),
        max_slippage_bps: 75,
        min_liquidity_usdc: 500,
        session_key_id: sessionKey.session_key_id,
      });

      // Activate relationship
      await activateRelationship(relationship.relationship_id, false);

      // Store relationship ID for dashboard access
      localStorage.setItem("relationshipId", relationship.relationship_id);

      setState((prev) => ({ ...prev, isLoading: false, moduleNotEnabled: false }));

      return relationship.relationship_id;
    } catch (err: any) {
      // Check if it's a module not enabled error
      if (err?.message === "MODULE_NOT_ENABLED" || (err?.message && err.message.includes("not enabled"))) {
        setState((prev) => ({
          ...prev,
          isLoading: false,
          moduleNotEnabled: true,
          error: undefined,
        }));
        return;
      }
      
      setState((prev) => ({
        ...prev,
        error: err instanceof Error ? err.message : "Failed to start trading",
        isLoading: false,
        moduleNotEnabled: false,
      }));
      throw err;
    }
  }, [safeAddress, state.selectedLeaderId, state.maxPerTrade, state.maxTotalExposure, state.dailyLossLimit, state.allocation, authorizeSessionKey, checkModuleEnabled]);

  const updateField = useCallback(
    (field: keyof OnboardingState, value: string) => {
      setState((prev) => ({ ...prev, [field]: value }));
    },
    []
  );

  const checkModuleStatus = useCallback(async () => {
    if (!safeAddress) return false;
    return await checkModuleEnabled();
  }, [safeAddress, checkModuleEnabled]);

  const enableModule = useCallback(async () => {
    setState((prev) => ({ ...prev, isLoading: true, error: undefined }));
    try {
      await enableModuleFn();
      // No throw = either we just enabled or it was already enabled; clear block and continue
      setState((prev) => ({ ...prev, moduleNotEnabled: false, error: undefined, isLoading: false }));
      return true;
    } catch (err) {
      setState((prev) => ({ ...prev, isLoading: false }));
      console.error("Failed to enable module:", err);
      throw err;
    }
  }, [enableModuleFn]);

  const setStep = useCallback((step: OnboardingStep) => {
    setState((prev) => ({ ...prev, currentStep: step, error: undefined }));
  }, []);

  const clearModuleBlock = useCallback(() => {
    setState((prev) => ({ ...prev, moduleNotEnabled: false, error: undefined }));
  }, []);

  return {
    state,
    handleStep1,
    handleStep2,
    handleStep3,
    handleStep4,
    updateField,
    checkModuleStatus,
    enableModule,
    getModuleAddress,
    setStep,
    clearModuleBlock,
  };
}
