"use client";

import QueryProvider from "./QueryProvider";
import WalletProvider from "./WalletProvider";
import TradingProvider from "./TradingProvider";

export default function Providers({ children }: { children: React.ReactNode }) {
  return (
    <QueryProvider>
      <WalletProvider>
        <TradingProvider>{children}</TradingProvider>
      </WalletProvider>
    </QueryProvider>
  );
}
