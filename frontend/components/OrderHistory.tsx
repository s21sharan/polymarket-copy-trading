"use client";

import type { PortfolioOrder } from "@/lib/api";

interface OrderHistoryProps {
  orders: PortfolioOrder[];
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

export default function OrderHistory({ orders }: OrderHistoryProps) {
  if (orders.length === 0) {
    return (
      <div className="app-frame p-8 text-center">
        <p className="text-[var(--mute)] text-sm">No activity yet</p>
      </div>
    );
  }

  return (
    <div className="app-frame" style={{ padding: 0, minHeight: "auto" }}>
      {orders.map((o, i) => {
        const isBuy = o.side.toUpperCase().includes("BUY");
        const label = `${o.side.toUpperCase()} ${o.outcome ?? ""}`.trim();
        const pnl = o.avg_fill_price != null
          ? (o.filled_size * (o.avg_fill_price - o.limit_price))
          : null;
        const pnlPositive = pnl != null && pnl >= 0;
        return (
          <div
            key={o.id}
            style={{
              display: "grid",
              gridTemplateColumns: "80px 1.4fr 1fr 1fr 120px",
              gap: 16,
              padding: "14px 20px",
              alignItems: "center",
              borderBottom: i < orders.length - 1 ? "1px solid #1f1f1f" : "none",
            }}
          >
            <span className="mono" style={{ fontSize: 11, color: "#9AA09A" }}>
              {timeAgo(o.created_at)}
            </span>
            <span style={{ fontSize: 13 }} className="trunc">
              {o.market_question || o.token_id.slice(0, 12) + "..."}
            </span>
            <span
              className="pill"
              style={{
                width: "fit-content",
                background: isBuy ? "var(--lime)" : "#2a2a27",
                color: isBuy ? "#0a0a0a" : "#cfd1cb",
                fontWeight: 600,
              }}
            >
              {label}
            </span>
            <span className="mono" style={{ fontSize: 12, color: "#cfd1cb" }}>
              {o.filled_size.toFixed(0)} @ ${o.limit_price.toFixed(2)}
            </span>
            <span
              className="mono tabular"
              style={{
                fontSize: 12,
                textAlign: "right",
                color: o.status === "FILLED"
                  ? (pnlPositive ? "var(--lime)" : "#FF6B5B")
                  : "#9AA09A",
              }}
            >
              {o.status === "FILLED" && pnl != null
                ? `${pnl >= 0 ? "+" : ""}$${Math.abs(pnl).toFixed(2)}`
                : o.status}
            </span>
          </div>
        );
      })}
    </div>
  );
}
