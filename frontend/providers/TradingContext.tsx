import { createContext, useContext } from "react";
import { ClobClient } from "@polymarket/clob-client";
import { RelayClient } from "@polymarket/builder-relayer-client";

export type TradingSessionState = {
  currentStep: string;
  isInitializing: boolean;
  isReady: boolean;
  error?: string;
  relayClient?: RelayClient;
  clobClient?: ClobClient;
  initialize: () => Promise<void>;
  reset: () => void;
  magicSessionId?: string;
  sessionKeyId?: string;
  sessionKeyAddress?: string;
  sessionKeyPolicyHash?: string;
  sessionKeyExpiry?: bigint;
};

export const TradingContext = createContext<TradingSessionState | undefined>(undefined);

export function useTrading(): TradingSessionState {
  const ctx = useContext(TradingContext);
  if (!ctx) {
    throw new Error("useTrading must be used within TradingProvider");
  }
  return ctx;
}
