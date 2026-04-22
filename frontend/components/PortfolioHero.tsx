"use client";

import { useState } from "react";
import BigChart from "@/components/polyvest/BigChart";
import LiveDot from "@/components/polyvest/LiveDot";
import KPI from "@/components/polyvest/KPI";
import usePortfolioHistory from "@/hooks/usePortfolioHistory";
import type { PortfolioSummary } from "@/lib/api";

interface PortfolioHeroProps {
  summary: PortfolioSummary | null;
  usdcBalance: string;
  sessionKeyAddress: string | null;
  leaderName?: string;
  relationshipId?: string;
}

const periods = ["1H", "1D", "1W", "1M", "6M", "1Y", "ALL"];

function formatUsd(value: number): string {
  const abs = Math.abs(value);
  const sign = value < 0 ? "-" : "+";
  if (abs >= 1_000_000) return `${sign}$${(abs / 1_000_000).toFixed(2)}M`;
  if (abs >= 1_000) return `${sign}$${abs.toLocaleString(undefined, { minimumFractionDigits: 2, maximumFractionDigits: 2 })}`;
  return `${sign}$${abs.toFixed(2)}`;
}

export default function PortfolioHero({
  summary,
  usdcBalance,
  sessionKeyAddress,
  leaderName,
  relationshipId,
}: PortfolioHeroProps) {
  const [activePeriod, setActivePeriod] = useState("1W");
  const { history } = usePortfolioHistory(relationshipId, activePeriod);

  const totalValue = (summary?.total_value ?? 0) + parseFloat(usdcBalance || "0");
  const totalPnl = summary?.total_pnl ?? 0;
  const pnlPct = summary && summary.allocation_usdc > 0
    ? ((totalPnl / summary.allocation_usdc) * 100).toFixed(2)
    : "0.00";
  const pnlPositive = totalPnl >= 0;

  // Split balance into whole and cents
  const wholeStr = Math.floor(totalValue).toLocaleString();
  const centsStr = (totalValue % 1).toFixed(2).slice(1); // ".14"

  return (
    <div className="app-frame" style={{ padding: 28 }}>
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "flex-start" }}>
        <div>
          <div className="mono" style={{ fontSize: 11, color: "#9AA09A", letterSpacing: ".1em", textTransform: "uppercase" }}>
            Portfolio{leaderName ? ` · copying @${leaderName}` : ""}
          </div>
          <div className="serif tabular" style={{ fontSize: 88, lineHeight: 1, marginTop: 12, letterSpacing: "-0.03em" }}>
            $<span className="hl">{wholeStr}</span>
            <span style={{ color: "#9AA09A", fontSize: 48 }}>{centsStr}</span>
          </div>
          <div style={{ marginTop: 14, display: "flex", gap: 14, alignItems: "center" }}>
            <span className="mono" style={{ color: pnlPositive ? "var(--lime)" : "var(--danger)", fontSize: 14 }}>
              {pnlPositive ? "▲" : "▼"} {formatUsd(totalPnl)} · {pnlPositive ? "+" : ""}{pnlPct}%
            </span>
            <LiveDot />
          </div>
        </div>
        <div style={{ display: "flex", gap: 6, flexWrap: "wrap", justifyContent: "flex-end" }}>
          {periods.map((p) => (
            <button
              key={p}
              type="button"
              onClick={() => setActivePeriod(p)}
              className={`pill${p === activePeriod ? " active" : ""}`}
            >
              {p}
            </button>
          ))}
        </div>
      </div>
      <div style={{ marginTop: 24 }}>
        <BigChart
          seed={sessionKeyAddress || "portfolio"}
          h={220}
          dataPoints={history?.points}
        />
      </div>
      <div style={{ display: "grid", gridTemplateColumns: "repeat(3,1fr)", gap: 12, marginTop: 22 }}>
        <KPI
          label="Realized P&L"
          value={formatUsd(summary?.total_realized_pnl ?? 0)}
          change={summary ? `${((summary.total_realized_pnl / Math.max(summary.allocation_usdc, 1)) * 100).toFixed(1)}%` : undefined}
          positive={(summary?.total_realized_pnl ?? 0) >= 0}
        />
        <KPI
          label="Unrealized"
          value={formatUsd(summary?.total_unrealized_pnl ?? 0)}
          positive={(summary?.total_unrealized_pnl ?? 0) >= 0}
        />
        <KPI
          label="Net change"
          value={formatUsd(totalPnl)}
          positive={pnlPositive}
        />
      </div>
    </div>
  );
}
