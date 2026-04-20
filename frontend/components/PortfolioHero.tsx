"use client";

import { useState } from "react";
import usePortfolio from "../hooks/usePortfolio";
import useUsdcBalance from "../hooks/useUsdcBalance";
import { useWallet } from "@/providers/WalletContext";
import BigChart from "@/components/polyvest/BigChart";
import LiveDot from "@/components/polyvest/LiveDot";

interface PortfolioHeroProps {
  relationshipId?: string;
}

const periods = ["1H", "1D", "1W", "1M", "6M", "1Y", "ALL"];

export default function PortfolioHero({ relationshipId }: PortfolioHeroProps) {
  const { safeAddress } = useWallet();
  const { balance, isLoading: balanceLoading, error: balanceError } = useUsdcBalance(safeAddress);
  const { portfolio, isLoading: portfolioLoading, error: portfolioError } = usePortfolio(relationshipId);
  const [activePeriod, setActivePeriod] = useState("1W");

  const isLoading = balanceLoading;

  if (isLoading) {
    return (
      <div className="app-frame p-8 animate-pulse">
        <div className="h-4 w-28 bg-[var(--ink-3)] rounded mb-3" />
        <div className="h-14 w-48 bg-[var(--ink-3)] rounded mb-4" />
        <div className="h-32 w-full bg-[var(--ink-3)] rounded" />
      </div>
    );
  }

  return (
    <div className="app-frame p-8">
      {/* Header row */}
      <div className="flex items-center justify-between mb-2">
        <span className="text-xs font-mono text-[var(--mute)] uppercase tracking-wider">
          Portfolio value
        </span>
        <LiveDot />
      </div>

      {/* Big balance number */}
      <div className="mb-1">
        <span
          className="text-5xl sm:text-6xl tracking-tight text-[var(--text)]"
          style={{ fontFamily: "var(--font-instrument)" }}
        >
          <span className="hl">${balance}</span>
        </span>
      </div>

      {/* Status line */}
      <div className="flex items-center gap-3 mb-6">
        {portfolio && (
          <span className={`text-sm font-mono ${portfolio.active ? "text-[var(--lime)]" : "text-[var(--mute)]"}`}>
            {portfolio.active ? "Actively copying" : "Paused"}
          </span>
        )}
        {portfolio && (
          <span className="text-sm text-[var(--mute)]">
            Allocation: ${portfolio.totalValue.toFixed(2)}
          </span>
        )}
        {balanceError && (
          <span className="text-sm text-[var(--danger)]">{balanceError}</span>
        )}
        {portfolioError && !portfolio && (
          <span className="text-sm text-[var(--danger)]">{portfolioError}</span>
        )}
      </div>

      {/* Chart */}
      <div className="w-full h-[140px] mb-4">
        <BigChart seed={balance || "portfolio"} h={140} />
      </div>

      {/* Period pills */}
      <div className="flex items-center gap-1">
        {periods.map((p) => (
          <button
            key={p}
            type="button"
            onClick={() => setActivePeriod(p)}
            className={`pill text-xs ${p === activePeriod ? "active" : ""}`}
          >
            {p}
          </button>
        ))}
      </div>
    </div>
  );
}
