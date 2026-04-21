"use client";

import { useEffect } from "react";
import Sparkline from "@/components/polyvest/Sparkline";
import type { PortfolioPosition, PortfolioOrder, PortfolioSummary } from "@/lib/api";

interface PositionDetailModalProps {
  position: PortfolioPosition;
  orders: PortfolioOrder[];
  summary: PortfolioSummary | null;
  onClose: () => void;
}

function formatUsd(value: number, decimals = 2): string {
  return `$${Math.abs(value).toLocaleString(undefined, { minimumFractionDigits: decimals, maximumFractionDigits: decimals })}`;
}

function formatPnl(value: number): string {
  const sign = value >= 0 ? "+" : "-";
  return `${sign}${formatUsd(value)}`;
}

function formatPct(value: number): string {
  const sign = value >= 0 ? "+" : "";
  return `${sign}${value.toFixed(1)}%`;
}

function timeAgo(dateStr: string): string {
  const diff = Date.now() - new Date(dateStr).getTime();
  const mins = Math.floor(diff / 60000);
  if (mins < 1) return "just now";
  if (mins < 60) return `${mins}m ago`;
  const hrs = Math.floor(mins / 60);
  if (hrs < 24) return `${hrs}h ago`;
  return `${Math.floor(hrs / 24)}d ago`;
}

export default function PositionDetailModal({ position: p, orders, summary, onClose }: PositionDetailModalProps) {
  // Close on Escape
  useEffect(() => {
    const handler = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", handler);
    return () => window.removeEventListener("keydown", handler);
  }, [onClose]);

  const pnlPositive = p.total_pnl >= 0;
  const isYes = p.outcome_index === 0 || p.outcome.toLowerCase() === "yes";
  const returnPct = p.initial_value > 0 ? (p.unrealized_pnl / p.initial_value) * 100 : 0;
  const maxGain = p.size * (1 - p.avg_price); // shares resolve at $1
  const maxLoss = p.size * p.avg_price; // shares resolve at $0 (cost basis)
  const portfolioWeight = summary && summary.total_value > 0
    ? (p.current_value / summary.total_value) * 100
    : 0;

  // Filter orders related to this position (match by token_id = asset, or by market title)
  const relatedOrders = orders.filter(
    (o) => o.token_id === p.asset || (o.market_question && o.market_question === p.title)
  );

  return (
    // Backdrop
    <div
      onClick={onClose}
      style={{
        position: "fixed",
        inset: 0,
        zIndex: 1000,
        background: "rgba(0, 0, 0, 0.7)",
        backdropFilter: "blur(6px)",
        display: "flex",
        alignItems: "center",
        justifyContent: "center",
        padding: 24,
      }}
    >
      {/* Modal */}
      <div
        onClick={(e) => e.stopPropagation()}
        style={{
          width: "100%",
          maxWidth: 560,
          maxHeight: "85vh",
          overflowY: "auto",
          background: "var(--ink)",
          border: "1px solid #333",
          borderRadius: 24,
          boxShadow: "0 24px 64px rgba(0,0,0,0.6)",
        }}
      >
        {/* Header */}
        <div style={{ padding: "24px 28px 0", position: "relative" }}>
          <button
            type="button"
            onClick={onClose}
            style={{
              position: "absolute",
              top: 20,
              right: 24,
              width: 32,
              height: 32,
              borderRadius: "50%",
              background: "var(--ink-3)",
              border: "1px solid var(--line)",
              color: "var(--mute)",
              cursor: "pointer",
              display: "flex",
              alignItems: "center",
              justifyContent: "center",
              fontSize: 16,
            }}
          >
            ✕
          </button>

          <span
            className="pill"
            style={isYes
              ? { background: "var(--lime)", color: "var(--ink)", borderColor: "var(--lime)" }
              : { background: "#2a2a27", color: "#cfd1cb" }}
          >
            {p.outcome}
          </span>

          <h3 style={{ fontSize: 20, fontWeight: 500, marginTop: 14, lineHeight: 1.35, paddingRight: 40 }}>
            {p.title}
          </h3>

          {/* Sparkline */}
          <div style={{ marginTop: 12 }}>
            <Sparkline
              seed={p.asset}
              w={480}
              h={50}
              up={pnlPositive}
              color={pnlPositive ? "var(--lime)" : "#FF6B5B"}
            />
          </div>
        </div>

        {/* Price & P&L hero row */}
        <div style={{ padding: "20px 28px", display: "grid", gridTemplateColumns: "1fr 1fr", gap: 12 }}>
          <div style={{
            padding: "16px 18px",
            background: "var(--ink-2)",
            borderRadius: 16,
            border: "1px solid var(--line)",
          }}>
            <div className="mono" style={{ fontSize: 10, color: "var(--mute)", letterSpacing: ".1em" }}>
              CURRENT PRICE
            </div>
            <div className="serif tabular" style={{ fontSize: 32, color: "var(--text)", marginTop: 4 }}>
              {p.cur_price.toFixed(2)}¢
            </div>
          </div>
          <div style={{
            padding: "16px 18px",
            background: "var(--ink-2)",
            borderRadius: 16,
            border: "1px solid var(--line)",
          }}>
            <div className="mono" style={{ fontSize: 10, color: "var(--mute)", letterSpacing: ".1em" }}>
              TOTAL P&L
            </div>
            <div className="serif tabular" style={{
              fontSize: 32,
              color: pnlPositive ? "var(--lime)" : "#FF6B5B",
              marginTop: 4,
            }}>
              {formatPnl(p.total_pnl)}
            </div>
          </div>
        </div>

        {/* Metrics grid */}
        <div style={{ padding: "0 28px 20px" }}>
          <div style={{
            display: "grid",
            gridTemplateColumns: "1fr 1fr 1fr",
            gap: 10,
          }}>
            {[
              { label: "ENTRY PRICE", value: `${p.avg_price.toFixed(2)}¢` },
              { label: "SHARES", value: p.size.toFixed(1) },
              { label: "COST BASIS", value: formatUsd(p.initial_value, 0) },
              { label: "CURRENT VALUE", value: formatUsd(p.current_value, 0) },
              { label: "UNREALIZED P&L", value: formatPnl(p.unrealized_pnl), color: p.unrealized_pnl >= 0 ? "var(--lime)" : "#FF6B5B" },
              { label: "RETURN %", value: formatPct(returnPct), color: returnPct >= 0 ? "var(--lime)" : "#FF6B5B" },
              { label: "REALIZED P&L", value: formatPnl(p.realized_pnl), color: p.realized_pnl >= 0 ? "var(--lime)" : "#FF6B5B" },
              { label: "MAX GAIN", value: formatUsd(maxGain, 0) },
              { label: "MAX LOSS", value: formatUsd(maxLoss, 0) },
            ].map((m) => (
              <div key={m.label} style={{
                padding: "12px 14px",
                background: "#0f0f0e",
                border: "1px solid #242320",
                borderRadius: 12,
              }}>
                <div className="mono" style={{
                  fontSize: 9,
                  color: "var(--mute)",
                  letterSpacing: ".1em",
                  textTransform: "uppercase",
                }}>
                  {m.label}
                </div>
                <div className="mono tabular" style={{
                  fontSize: 16,
                  color: m.color || "var(--text)",
                  marginTop: 4,
                }}>
                  {m.value}
                </div>
              </div>
            ))}
          </div>
        </div>

        {/* Portfolio weight bar */}
        <div style={{ padding: "0 28px 20px" }}>
          <div style={{
            padding: "14px 18px",
            background: "var(--ink-2)",
            borderRadius: 14,
            border: "1px solid var(--line)",
          }}>
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 8 }}>
              <span className="mono" style={{ fontSize: 10, color: "var(--mute)", letterSpacing: ".1em" }}>
                PORTFOLIO WEIGHT
              </span>
              <span className="mono tabular" style={{ fontSize: 13, color: "var(--text)" }}>
                {portfolioWeight.toFixed(1)}%
              </span>
            </div>
            <div style={{ height: 6, background: "#2a2a27", borderRadius: 999, overflow: "hidden" }}>
              <div style={{
                width: `${Math.min(portfolioWeight, 100)}%`,
                height: "100%",
                background: "var(--lime)",
                borderRadius: 999,
                transition: "width 0.3s",
              }} />
            </div>
          </div>
        </div>

        {/* Trade history for this position */}
        <div style={{ padding: "0 28px 28px" }}>
          <div className="mono" style={{ fontSize: 10, color: "var(--lime-dim)", letterSpacing: ".18em", marginBottom: 10 }}>
            [ TRADE HISTORY · {relatedOrders.length} ORDERS ]
          </div>
          {relatedOrders.length === 0 ? (
            <div style={{
              padding: "20px",
              background: "#0f0f0e",
              border: "1px solid #242320",
              borderRadius: 14,
              textAlign: "center",
            }}>
              <span className="mono" style={{ fontSize: 12, color: "var(--mute)" }}>
                No orders found for this market
              </span>
            </div>
          ) : (
            <div style={{
              background: "#0f0f0e",
              border: "1px solid #242320",
              borderRadius: 14,
              overflow: "hidden",
            }}>
              {relatedOrders.map((o, i) => {
                const isBuy = o.side.toUpperCase().includes("BUY");
                const pnl = o.avg_fill_price != null
                  ? o.filled_size * (o.avg_fill_price - o.limit_price)
                  : null;
                return (
                  <div
                    key={o.id}
                    style={{
                      display: "grid",
                      gridTemplateColumns: "72px 1fr 80px 80px",
                      gap: 10,
                      padding: "12px 16px",
                      alignItems: "center",
                      borderBottom: i < relatedOrders.length - 1 ? "1px solid #1f1f1f" : "none",
                    }}
                  >
                    <span className="mono" style={{ fontSize: 10, color: "#9AA09A" }}>
                      {timeAgo(o.created_at)}
                    </span>
                    <span style={{
                      fontSize: 12,
                      fontWeight: 600,
                      color: isBuy ? "var(--lime)" : "#FF6B5B",
                    }}>
                      {o.side.toUpperCase()} {o.outcome ?? ""}
                    </span>
                    <span className="mono" style={{ fontSize: 11, color: "#cfd1cb" }}>
                      {o.filled_size.toFixed(0)} @ {o.limit_price.toFixed(2)}
                    </span>
                    <span className="mono tabular" style={{
                      fontSize: 11,
                      textAlign: "right",
                      color: o.status === "FILLED"
                        ? (pnl != null && pnl >= 0 ? "var(--lime)" : "#FF6B5B")
                        : "#9AA09A",
                    }}>
                      {o.status === "FILLED" && pnl != null
                        ? `${pnl >= 0 ? "+" : ""}$${Math.abs(pnl).toFixed(2)}`
                        : o.status}
                    </span>
                  </div>
                );
              })}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
