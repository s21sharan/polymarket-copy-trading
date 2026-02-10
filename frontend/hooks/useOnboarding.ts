import { useState, useCallback } from "react";
import { useWallet } from "../providers/WalletContext";
import { useTrading } from "../providers/TradingContext";
import useSessionKeyAuthorization from "./useSessionKeyAuthorization";

export type OnboardingStep = 1 | 2 | 3;

export interface OnboardingState {
  currentStep: OnboardingStep;
  email: string;
  isLoading: boolean;
  error?: string;
  moduleNotEnabled?: boolean;
}

export default function useOnboarding() {
  const { eoaAddress, safeAddress, connect, magicAvailable } = useWallet();
  const { initialize } = useTrading();
  const { checkModuleEnabled, enableModule: enableModuleFn, getModuleAddress } = useSessionKeyAuthorization();

  const [state, setState] = useState<OnboardingState>({
    currentStep: 1,
    email: "",
    isLoading: false,
  });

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
      await initialize();

      setState((prev) => ({ ...prev, currentStep: 3, isLoading: false }));
    } catch (err) {
      setState((prev) => ({
        ...prev,
        error: err instanceof Error ? err.message : "Failed to setup trading account",
        isLoading: false,
      }));
    }
  }, [eoaAddress, safeAddress, initialize]);

  const handleStep3Complete = useCallback(async () => {
    // Onboarding complete — account is set up (wallet, Safe, trading session, module).
    // Session keys and copy relationships are created from the dashboard.
    setState((prev) => ({ ...prev, isLoading: false }));
  }, []);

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
    handleStep3Complete,
    updateField,
    checkModuleStatus,
    enableModule,
    getModuleAddress,
    setStep,
    clearModuleBlock,
  };
}
