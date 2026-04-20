"use client";

import { useState, useEffect } from "react";
import { getTraderProfile, type TraderProfile } from "@/lib/api";
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";

function formatUsd(n: number): string {
  if (Math.abs(n) >= 1_000_000) return `$${(n / 1_000_000).toFixed(1)}M`;
  if (Math.abs(n) >= 1_000) return `$${(n / 1_000).toFixed(1)}k`;
  return `$${n.toFixed(0)}`;
}

function truncateAddr(addr: string): string {
  if (addr.length <= 12) return addr;
  return `${addr.slice(0, 6)}...${addr.slice(-4)}`;
}

function timeAgo(ts: number): string {
  const diff = Math.floor(Date.now() / 1000 - ts);
  if (diff < 60) return `${diff}s ago`;
  if (diff < 3600) return `${Math.floor(diff / 60)}m ago`;
  if (diff < 86400) return `${Math.floor(diff / 3600)}h ago`;
  return `${Math.floor(diff / 86400)}d ago`;
}

interface Props {
  address: string | null;
  open: boolean;
  onClose: () => void;
  onCopy?: (address: string) => void;
}

export default function TraderProfileModal({
  address,
  open,
  onClose,
  onCopy,
}: Props) {
  const [profile, setProfile] = useState<TraderProfile | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string>();
  const [tab, setTab] = useState<"positions" | "trades">("positions");

  useEffect(() => {
    if (!address || !open) return;
    setLoading(true);
    setError(undefined);
    setProfile(null);
    getTraderProfile(address)
      .then(setProfile)
      .catch((e) => setError(e.message))
      .finally(() => setLoading(false));
  }, [address, open]);

  return (
    <Dialog open={open} onOpenChange={(v) => !v && onClose()}>
      <DialogContent className="bg-[#141414] border-[#262626] text-[#fafafa] max-w-2xl max-h-[85vh] overflow-y-auto">
        <DialogHeader>
          <DialogTitle className="text-[#fafafa] font-mono text-sm">
            {address ? truncateAddr(address) : "Trader Profile"}
          </DialogTitle>
        </DialogHeader>

        {loading && (
          <div className="space-y-3 py-4">
            {[1, 2, 3].map((i) => (
              <div key={i} className="h-4 bg-[#262626] rounded animate-pulse" />
            ))}
          </div>
        )}

        {error && <p className="text-[#ef4444] text-sm py-4">{error}</p>}

        {profile && (
          <div className="space-y-5">
            {/* Stats Grid */}
            <div className="grid grid-cols-2 sm:grid-cols-4 gap-3">
              <StatCard
                label="Total PnL"
                value={formatUsd(profile.total_pnl)}
                color={profile.total_pnl >= 0 ? "#22c55e" : "#ef4444"}
              />
              <StatCard
                label="Win Rate"
                value={`${(profile.win_rate * 100).toFixed(1)}%`}
                color={profile.win_rate >= 0.5 ? "#22c55e" : "#ef4444"}
              />
              <StatCard label="Trades" value={String(profile.total_trades)} />
              <StatCard
                label="Volume"
                value={formatUsd(profile.total_volume_usdc)}
              />
            </div>

            <div className="grid grid-cols-2 sm:grid-cols-3 gap-3">
              <StatCard
                label="Realized PnL"
                value={formatUsd(profile.realized_pnl)}
                color={profile.realized_pnl >= 0 ? "#22c55e" : "#ef4444"}
              />
              <StatCard
                label="Avg Trade"
                value={formatUsd(profile.avg_trade_size_usdc)}
              />
              <StatCard
                label="Largest Trade"
                value={formatUsd(profile.largest_trade_usdc)}
              />
            </div>

            {/* Copy Button */}
            {onCopy && address && (
              <button
                onClick={() => onCopy(address)}
                className="w-full py-2.5 rounded-lg bg-[var(--lime)] text-[#0a0a0a] font-semibold text-sm hover:bg-[var(--lime-dim)] transition-colors"
              >
                Copy This Trader
              </button>
            )}

            {/* Tab Switcher */}
            <div className="flex gap-1 border-b border-[#262626]">
              <button
                onClick={() => setTab("positions")}
                className={`px-3 py-2 text-sm font-medium border-b-2 transition-colors ${
                  tab === "positions"
                    ? "border-[var(--lime)] text-[#fafafa]"
                    : "border-transparent text-[#737373] hover:text-[#a3a3a3]"
                }`}
              >
                Positions ({profile.active_positions})
              </button>
              <button
                onClick={() => setTab("trades")}
                className={`px-3 py-2 text-sm font-medium border-b-2 transition-colors ${
                  tab === "trades"
                    ? "border-[var(--lime)] text-[#fafafa]"
                    : "border-transparent text-[#737373] hover:text-[#a3a3a3]"
                }`}
              >
                Recent Trades ({profile.recent_trades.length})
              </button>
            </div>

            {/* Positions Tab */}
            {tab === "positions" && (
              <div className="space-y-1">
                {profile.positions.length === 0 && (
                  <p className="text-[#737373] text-sm py-4 text-center">
                    No active positions
                  </p>
                )}
                {profile.positions.map((pos, i) => (
                  <div
                    key={i}
                    className="flex items-center justify-between py-2.5 px-3 rounded-lg hover:bg-[#1a1a1a] transition-colors"
                  >
                    <div className="min-w-0 flex-1">
                      <p className="text-[#fafafa] text-sm truncate">
                        {pos.market_question}
                      </p>
                      <div className="flex items-center gap-2 mt-0.5">
                        <span className="text-[#737373] text-xs">
                          {pos.outcome}
                        </span>
                        <span className="text-[#737373] text-xs">
                          {pos.size.toFixed(1)} shares @ {pos.avg_price.toFixed(2)}
                        </span>
                      </div>
                    </div>
                    <div className="text-right shrink-0 ml-3">
                      <p
                        className="text-sm font-medium"
                        style={{
                          color: pos.pnl >= 0 ? "#22c55e" : "#ef4444",
                        }}
                      >
                        {pos.pnl >= 0 ? "+" : ""}
                        {formatUsd(pos.pnl)}
                      </p>
                      <p className="text-[#737373] text-xs">
                        {formatUsd(pos.current_value)}
                      </p>
                    </div>
                  </div>
                ))}
              </div>
            )}

            {/* Trades Tab */}
            {tab === "trades" && (
              <div className="space-y-1">
                {profile.recent_trades.length === 0 && (
                  <p className="text-[#737373] text-sm py-4 text-center">
                    No recent trades
                  </p>
                )}
                {profile.recent_trades.map((trade, i) => (
                  <div
                    key={i}
                    className="flex items-center justify-between py-2.5 px-3 rounded-lg hover:bg-[#1a1a1a] transition-colors"
                  >
                    <div className="min-w-0 flex-1">
                      <p className="text-[#fafafa] text-sm truncate">
                        {trade.market_question}
                      </p>
                      <div className="flex items-center gap-2 mt-0.5">
                        <span
                          className="text-xs font-medium"
                          style={{
                            color:
                              trade.side === "BUY" ? "#22c55e" : "#ef4444",
                          }}
                        >
                          {trade.side}
                        </span>
                        <span className="text-[#737373] text-xs">
                          {trade.outcome}
                        </span>
                        <span className="text-[#737373] text-xs">
                          @ {trade.price.toFixed(2)}
                        </span>
                      </div>
                    </div>
                    <div className="text-right shrink-0 ml-3">
                      <p className="text-[#fafafa] text-sm font-medium">
                        {formatUsd(trade.usdc_size)}
                      </p>
                      <p className="text-[#737373] text-xs">
                        {timeAgo(trade.timestamp)}
                      </p>
                    </div>
                  </div>
                ))}
              </div>
            )}
          </div>
        )}
      </DialogContent>
    </Dialog>
  );
}

function StatCard({
  label,
  value,
  color,
}: {
  label: string;
  value: string;
  color?: string;
}) {
  return (
    <div className="rounded-lg border border-[#262626] bg-[#0a0a0a] p-3">
      <p className="text-[#737373] text-xs">{label}</p>
      <p
        className="text-lg font-semibold mt-0.5"
        style={{ color: color || "#fafafa" }}
      >
        {value}
      </p>
    </div>
  );
}
