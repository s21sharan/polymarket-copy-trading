"use client";

import { useState, useEffect, useCallback, useRef } from "react";
import { useRouter } from "next/navigation";
import {
  getRecentWhaleTrades,
  getTraderProfile,
  type WhaleTrade,
  type TraderProfile,
} from "@/lib/api";
import TraderProfileModal from "./TraderProfileModal";

// ── Helpers ──────────────────────────────────────────────────────────────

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
  if (diff < 0) return "just now";
  if (diff < 60) return `${diff}s ago`;
  if (diff < 3600) return `${Math.floor(diff / 60)}m ago`;
  if (diff < 86400) return `${Math.floor(diff / 3600)}h ago`;
  return `${Math.floor(diff / 86400)}d ago`;
}

const MIN_USDC_OPTIONS = [5000, 10000, 15000, 20000, 50000, 100000];
const REFRESH_INTERVAL = 30_000; // 30 seconds

// ── Inline Trader Stats (cached per address) ─────────────────────────────

interface TraderStats {
  total_trades: number;
  total_pnl: number;
  win_rate: number;
  avg_trade_size_usdc: number;
}

export default function DiscoverPage() {
  const router = useRouter();

  // Whale trades state
  const [trades, setTrades] = useState<WhaleTrade[]>([]);
  const [isLoading, setIsLoading] = useState(true);
  const [error, setError] = useState<string>();

  // Filters
  const [minUsdc, setMinUsdc] = useState(15000);
  const [sideFilter, setSideFilter] = useState<"ALL" | "BUY" | "SELL">("ALL");
  const [autoRefresh, setAutoRefresh] = useState(true);

  // Trader profile modal
  const [selectedTrader, setSelectedTrader] = useState<string | null>(null);
  const [modalOpen, setModalOpen] = useState(false);

  // Inline trader stats cache
  const [traderStats, setTraderStats] = useState<Record<string, TraderStats>>(
    {}
  );
  const fetchingStats = useRef<Set<string>>(new Set());

  // ── Fetch Whale Trades ──────────────────────────────────────────────

  const fetchTrades = useCallback(async () => {
    try {
      const data = await getRecentWhaleTrades({ min_usdc: minUsdc, limit: 50 });
      setTrades(data);
      setError(undefined);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to load trades");
    } finally {
      setIsLoading(false);
    }
  }, [minUsdc]);

  // Initial load + filter change
  useEffect(() => {
    setIsLoading(true);
    fetchTrades();
  }, [fetchTrades]);

  // Auto-refresh
  useEffect(() => {
    if (!autoRefresh) return;
    const interval = setInterval(fetchTrades, REFRESH_INTERVAL);
    return () => clearInterval(interval);
  }, [autoRefresh, fetchTrades]);

  // ── Fetch Inline Stats for Visible Traders ─────────────────────────

  useEffect(() => {
    const uniqueAddrs = [...new Set(trades.map((t) => t.trader_address))];
    for (const addr of uniqueAddrs) {
      if (traderStats[addr] || fetchingStats.current.has(addr)) continue;
      fetchingStats.current.add(addr);
      getTraderProfile(addr)
        .then((profile) => {
          setTraderStats((prev) => ({
            ...prev,
            [addr]: {
              total_trades: profile.total_trades,
              total_pnl: profile.total_pnl,
              win_rate: profile.win_rate,
              avg_trade_size_usdc: profile.avg_trade_size_usdc,
            },
          }));
        })
        .catch(() => {
          // Silently fail — stats are supplementary
        })
        .finally(() => {
          fetchingStats.current.delete(addr);
        });
    }
  }, [trades]); // eslint-disable-line react-hooks/exhaustive-deps

  // ── Apply Client-Side Filters ──────────────────────────────────────

  const filteredTrades =
    sideFilter === "ALL"
      ? trades
      : trades.filter((t) => t.side === sideFilter);

  // ── Handlers ───────────────────────────────────────────────────────

  const openProfile = (addr: string) => {
    setSelectedTrader(addr);
    setModalOpen(true);
  };

  const handleCopyTrader = (addr: string) => {
    setModalOpen(false);
    router.push(`/dashboard/trade?leader=${addr}`);
  };

  // ── Render ─────────────────────────────────────────────────────────

  return (
    <div className="space-y-6">
      {/* Header */}
      <div>
        <h1 className="text-[#fafafa] font-semibold text-xl">
          Discover Whale Trades
        </h1>
        <p className="text-[#737373] text-sm mt-1">
          Detect large trades and find profitable traders to copy.
        </p>
      </div>

      {/* Filters Bar */}
      <div className="flex flex-wrap items-center gap-3">
        {/* Min USDC Filter */}
        <div className="flex items-center gap-2">
          <label className="text-[#737373] text-xs">Min Trade</label>
          <select
            value={minUsdc}
            onChange={(e) => setMinUsdc(Number(e.target.value))}
            className="bg-[#141414] border border-[#262626] rounded-lg px-3 py-1.5 text-[#fafafa] text-sm focus:outline-none focus:border-[var(--lime)]"
          >
            {MIN_USDC_OPTIONS.map((val) => (
              <option key={val} value={val}>
                {formatUsd(val)}
              </option>
            ))}
          </select>
        </div>

        {/* Side Filter */}
        <div className="flex items-center gap-2">
          <label className="text-[#737373] text-xs">Side</label>
          <select
            value={sideFilter}
            onChange={(e) =>
              setSideFilter(e.target.value as "ALL" | "BUY" | "SELL")
            }
            className="bg-[#141414] border border-[#262626] rounded-lg px-3 py-1.5 text-[#fafafa] text-sm focus:outline-none focus:border-[var(--lime)]"
          >
            <option value="ALL">All</option>
            <option value="BUY">Buy</option>
            <option value="SELL">Sell</option>
          </select>
        </div>

        {/* Auto-refresh toggle */}
        <button
          onClick={() => setAutoRefresh(!autoRefresh)}
          className={`ml-auto flex items-center gap-1.5 px-3 py-1.5 rounded-lg border text-xs font-medium transition-colors ${
            autoRefresh
              ? "border-[var(--lime)]/30 bg-[var(--lime)]/10 text-[var(--lime)]"
              : "border-[#262626] bg-[#141414] text-[#737373]"
          }`}
        >
          <span
            className={`inline-block w-1.5 h-1.5 rounded-full ${
              autoRefresh ? "bg-[#22c55e] animate-pulse" : "bg-[#737373]"
            }`}
          />
          Auto-refresh {autoRefresh ? "ON" : "OFF"}
        </button>

        {/* Manual refresh */}
        <button
          onClick={() => {
            setIsLoading(true);
            fetchTrades();
          }}
          className="px-3 py-1.5 rounded-lg border border-[#262626] bg-[#141414] text-[#737373] text-xs font-medium hover:text-[#fafafa] hover:border-[#404040] transition-colors"
        >
          Refresh
        </button>
      </div>

      {/* Error */}
      {error && <p className="text-[#ef4444] text-sm">{error}</p>}

      {/* Loading */}
      {isLoading && (
        <div className="rounded-xl border border-[#262626] bg-[#141414] divide-y divide-[#262626]">
          {[1, 2, 3, 4, 5].map((i) => (
            <div
              key={i}
              className="py-5 px-4 animate-pulse space-y-2"
            >
              <div className="flex justify-between">
                <div className="h-4 w-48 bg-[#262626] rounded" />
                <div className="h-4 w-20 bg-[#262626] rounded" />
              </div>
              <div className="h-3 w-64 bg-[#1a1a1a] rounded" />
            </div>
          ))}
        </div>
      )}

      {/* Empty State */}
      {!isLoading && filteredTrades.length === 0 && (
        <div className="rounded-xl border border-[#262626] bg-[#141414] py-16 px-4 text-center">
          <p className="text-[#737373] text-sm">
            No whale trades found above {formatUsd(minUsdc)} in the last ~2 minutes.
            {minUsdc > 5000
              ? " Try lowering the minimum trade size."
              : ""}
          </p>
        </div>
      )}

      {/* Whale Trades Feed */}
      {!isLoading && filteredTrades.length > 0 && (
        <div className="rounded-xl border border-[#262626] overflow-hidden bg-[#141414] divide-y divide-[#262626]">
          {filteredTrades.map((trade, i) => {
            const stats = traderStats[trade.trader_address];
            return (
              <div
                key={`${trade.tx_hash || i}-${trade.timestamp}`}
                className="py-4 px-4 hover:bg-[#1a1a1a] transition-colors"
              >
                {/* Top Row: Trader + Amount */}
                <div className="flex items-start justify-between gap-3">
                  <div className="min-w-0 flex-1">
                    {/* Trader Name + Side Badge */}
                    <div className="flex items-center gap-2">
                      <button
                        onClick={() => openProfile(trade.trader_address)}
                        className="text-[#fafafa] text-sm font-medium hover:text-[var(--lime)] transition-colors"
                      >
                        {trade.trader_name || truncateAddr(trade.trader_address)}
                      </button>
                      <span className="text-[#525252] text-xs font-mono">
                        {truncateAddr(trade.trader_address)}
                      </span>
                      <span
                        className="text-xs font-semibold px-1.5 py-0.5 rounded"
                        style={{
                          color:
                            trade.side === "BUY" ? "#22c55e" : "#ef4444",
                          backgroundColor:
                            trade.side === "BUY"
                              ? "rgba(34,197,94,0.1)"
                              : "rgba(239,68,68,0.1)",
                        }}
                      >
                        {trade.side}
                      </span>
                      <span className="text-[#737373] text-xs">
                        {trade.outcome}
                      </span>
                    </div>

                    {/* Market Question */}
                    <p className="text-[#a3a3a3] text-sm mt-1 truncate">
                      {trade.market_question}
                    </p>

                    {/* Inline Trader Stats */}
                    {stats && (
                      <div className="flex items-center gap-3 mt-1.5">
                        <span className="text-[#737373] text-xs">
                          {stats.total_trades} trades
                        </span>
                        <span className="text-[#737373] text-xs">|</span>
                        <span
                          className="text-xs"
                          style={{
                            color:
                              stats.total_pnl >= 0 ? "#22c55e" : "#ef4444",
                          }}
                        >
                          {stats.total_pnl >= 0 ? "+" : ""}
                          {formatUsd(stats.total_pnl)} PnL
                        </span>
                        <span className="text-[#737373] text-xs">|</span>
                        <span className="text-[#737373] text-xs">
                          {(stats.win_rate * 100).toFixed(0)}% win
                        </span>
                        <span className="text-[#737373] text-xs">|</span>
                        <span className="text-[#737373] text-xs">
                          Avg {formatUsd(stats.avg_trade_size_usdc)}
                        </span>
                      </div>
                    )}
                    {!stats && (
                      <div className="flex items-center gap-2 mt-1.5">
                        <div className="h-3 w-40 bg-[#1a1a1a] rounded animate-pulse" />
                      </div>
                    )}
                  </div>

                  {/* Amount + Time */}
                  <div className="text-right shrink-0">
                    <p className="text-[#fafafa] font-semibold text-sm">
                      {formatUsd(trade.usdc_size)}
                    </p>
                    <p className="text-[#737373] text-xs mt-0.5">
                      @ {trade.price.toFixed(2)}
                    </p>
                    <p className="text-[#525252] text-xs mt-0.5">
                      {timeAgo(trade.timestamp)}
                    </p>
                  </div>
                </div>
              </div>
            );
          })}
        </div>
      )}

      {/* Trade Count */}
      {!isLoading && filteredTrades.length > 0 && (
        <p className="text-[#525252] text-xs text-center">
          Showing {filteredTrades.length} trade
          {filteredTrades.length !== 1 ? "s" : ""} above {formatUsd(minUsdc)}
        </p>
      )}

      {/* Trader Profile Modal */}
      <TraderProfileModal
        address={selectedTrader}
        open={modalOpen}
        onClose={() => setModalOpen(false)}
        onCopy={handleCopyTrader}
      />
    </div>
  );
}
