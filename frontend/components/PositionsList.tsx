"use client";

import { useState } from "react";
import Sparkline from "@/components/polyvest/Sparkline";
import PositionDetailModal from "@/components/PositionDetailModal";
import type { PortfolioPosition, PortfolioOrder, PortfolioSummary } from "@/lib/api";

interface PositionsListProps {
  positions: PortfolioPosition[];
  orders?: PortfolioOrder[];
  summary?: PortfolioSummary | null;
}

function formatPnl(value: number): string {
  const sign = value >= 0 ? "+" : "";
  return `${sign}$${Math.abs(value).toLocaleString(undefined, { minimumFractionDigits: 0, maximumFractionDigits: 0 })}`;
}

export default function PositionsList({ positions, orders = [], summary = null }: PositionsListProps) {
  const [selectedPosition, setSelectedPosition] = useState<PortfolioPosition | null>(null);

  if (positions.length === 0) {
    return (
      <div className="app-frame p-8 text-center">
        <p className="text-[var(--mute)] text-sm">No open positions yet</p>
      </div>
    );
  }

  return (
    <>
      <div style={{ display: "grid", gridTemplateColumns: "repeat(3,1fr)", gap: 14 }}>
        {positions.map((p) => {
          const pnlPositive = p.total_pnl >= 0;
          const isYes = p.outcome_index === 0 || p.outcome.toLowerCase() === "yes";
          return (
            <div
              key={p.asset}
              className="tc lift"
              style={{ padding: 18, cursor: "pointer" }}
              onClick={() => setSelectedPosition(p)}
            >
              <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between" }}>
                <span
                  className="pill"
                  style={isYes
                    ? { background: "var(--lime)", color: "var(--ink)", borderColor: "var(--lime)" }
                    : { background: "#2a2a27", color: "#cfd1cb" }}
                >
                  {p.outcome}
                </span>
                <span className="mono" style={{ fontSize: 11, color: "#9AA09A" }}>
                  {p.size.toFixed(0)} shares
                </span>
              </div>
              <div style={{ fontSize: 15, fontWeight: 500, marginTop: 12, lineHeight: 1.35 }}>
                {p.title}
              </div>
              <div style={{ marginTop: 10 }}>
                <Sparkline
                  seed={p.asset}
                  w={300}
                  h={40}
                  up={pnlPositive}
                  color={pnlPositive ? "var(--lime)" : "#FF6B5B"}
                />
              </div>
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "flex-end", marginTop: 10 }}>
                <div>
                  <div className="mono" style={{ fontSize: 10, color: "#777", letterSpacing: ".08em" }}>
                    SIZE · ENTRY
                  </div>
                  <div className="mono" style={{ fontSize: 12, color: "#cfd1cb", marginTop: 2 }}>
                    ${p.current_value.toFixed(0)} · ${p.avg_price.toFixed(2)}
                  </div>
                </div>
                <div
                  className="serif tabular"
                  style={{ fontSize: 24, color: pnlPositive ? "var(--lime)" : "#FF6B5B" }}
                >
                  {formatPnl(p.total_pnl)}
                </div>
              </div>
            </div>
          );
        })}
      </div>

      {selectedPosition && (
        <PositionDetailModal
          position={selectedPosition}
          orders={orders}
          summary={summary}
          onClose={() => setSelectedPosition(null)}
        />
      )}
    </>
  );
}
