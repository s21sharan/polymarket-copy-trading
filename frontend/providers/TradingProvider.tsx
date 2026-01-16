"use client";

import useTradingSession from "../hooks/useTradingSession";
import { TradingContext } from "./TradingContext";

export default function TradingProvider({ children }: { children: React.ReactNode }) {
  const state = useTradingSession();
  return <TradingContext.Provider value={state}>{children}</TradingContext.Provider>;
}
