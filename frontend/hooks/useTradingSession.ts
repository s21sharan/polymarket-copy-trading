import { useCallback, useMemo, useState } from "react";
import { RelayClient } from "@polymarket/builder-relayer-client";
import useRelayClient from "./useRelayClient";
import useUserApiCredentials from "./useUserApiCredentials";
import useSafeDeployment from "./useSafeDeployment";
import useTokenApprovals from "./useTokenApprovals";
import useClobClient from "./useClobClient";

const STEPS = [
  "Initialize relay",
  "Deploy safe",
  "Fetch API credentials",
  "Check approvals",
  "Ready",
];

export default function useTradingSession() {
  const relayClient = useRelayClient();
  const { credentials, resolveCredentials } = useUserApiCredentials();
  const { ensureSafe } = useSafeDeployment(relayClient);
  const { ensureApprovals } = useTokenApprovals(relayClient);
  const clobClient = useClobClient(credentials);

  const [currentStepIndex, setCurrentStepIndex] = useState(0);
  const [isInitializing, setIsInitializing] = useState(false);
  const [error, setError] = useState<string>();

  const initialize = useCallback(async () => {
    if (!relayClient) {
      setError("Relay client not ready yet.");
      return;
    }

    setIsInitializing(true);
    setError(undefined);
    setCurrentStepIndex(0);

    try {
      setCurrentStepIndex(1);
      await ensureSafe();

      setCurrentStepIndex(2);
      await resolveCredentials();

      setCurrentStepIndex(3);
      await ensureApprovals();

      setCurrentStepIndex(4);
    } catch (err) {
      setError(
        err instanceof Error ? err.message : "Failed to initialize trading session."
      );
    } finally {
      setIsInitializing(false);
    }
  }, [ensureApprovals, ensureSafe, relayClient, resolveCredentials]);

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
    }),
    [
      relayClient,
      clobClient,
      currentStepIndex,
      isInitializing,
      error,
      initialize,
      reset,
    ]
  );

  return state;
}
