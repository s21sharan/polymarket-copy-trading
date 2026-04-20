"use client";

import { useEffect, useState, useCallback } from "react";
import { useRouter } from "next/navigation";
import {
  getLeaderboard,
  getOrCreateLeaderByAddress,
  Leader,
  LeaderboardTrader,
} from "@/lib/api";
import Avatar from "@/components/polyvest/Avatar";

const CATEGORIES = [
  "OVERALL",
  "POLITICS",
  "SPORTS",
  "CRYPTO",
  "ECONOMICS",
  "CULTURE",
  "TECH",
] as const;

const PAGE_SIZE = 30;

function formatPnl(value: number): string {
  const abs = Math.abs(value);
  const sign = value >= 0 ? "" : "-";
  if (abs >= 1_000_000) return `${sign}$${(abs / 1_000_000).toFixed(1)}M`;
  if (abs >= 1_000) return `${sign}$${(abs / 1_000).toFixed(1)}K`;
  return `${sign}$${abs.toFixed(0)}`;
}

function formatPct(value: number | null): string {
  if (value == null) return "--";
  return `${value.toFixed(1)}%`;
}

function formatSharpe(value: number | null): string {
  if (value == null) return "--";
  return value.toFixed(2);
}

function formatCopyScore(value: number | null): string {
  if (value == null) return "--";
  return `${value.toFixed(1)}/10`;
}

function daysAgo(dateStr: string | null): string {
  if (!dateStr) return "Unknown";
  const then = new Date(dateStr).getTime();
  const now = Date.now();
  const diffMs = now - then;
  const diffDays = Math.floor(diffMs / (1000 * 60 * 60 * 24));
  if (diffDays === 0) return "Today";
  if (diffDays === 1) return "1 day ago";
  return `${diffDays} days ago`;
}

function shortenAddr(addr: string): string {
  return `${addr.slice(0, 6)}...${addr.slice(-4)}`;
}

function TraderCard({
  trader,
  onSelect,
}: {
  trader: LeaderboardTrader;
  onSelect: (t: LeaderboardTrader) => void;
}) {
  const pnlPositive = trader.total_pnl >= 0;

  return (
    <button
      type="button"
      onClick={() => onSelect(trader)}
      className="tc p-5 text-left w-full hover:border-[var(--lime)]/30 transition-colors cursor-pointer"
    >
      {/* Header row */}
      <div className="flex items-center gap-3 mb-4">
        <div className="relative">
          <Avatar seed={trader.proxy_wallet} size={40} />
          {trader.leaderboard_rank != null && trader.leaderboard_rank <= 10 && (
            <span className="absolute -top-1 -right-1 w-5 h-5 rounded-full bg-[var(--lime)] text-[var(--bg)] text-[10px] font-bold flex items-center justify-center">
              {trader.leaderboard_rank}
            </span>
          )}
        </div>
        <div className="min-w-0 flex-1">
          <p className="text-sm text-[var(--text)] font-medium truncate">
            {trader.username || shortenAddr(trader.proxy_wallet)}
          </p>
          <p className="text-xs font-mono text-[var(--mute)] truncate">
            {shortenAddr(trader.proxy_wallet)}
          </p>
        </div>
        {trader.leaderboard_rank != null && (
          <span className="text-xs font-mono text-[var(--mute)]">
            #{trader.leaderboard_rank}
          </span>
        )}
      </div>

      {/* PnL highlight */}
      <div className="mb-3">
        <p
          className={`text-2xl ${pnlPositive ? "text-[var(--lime)]" : "text-[var(--danger)]"}`}
          style={{ fontFamily: "var(--font-instrument)" }}
        >
          {formatPnl(trader.total_pnl)}
        </p>
        <p className="text-[10px] font-mono text-[var(--mute)] uppercase">
          Total PnL
        </p>
      </div>

      {/* Stats grid */}
      <div className="grid grid-cols-3 gap-2 text-center mb-3">
        <div>
          <p
            className={`text-base ${(trader.roi ?? 0) >= 0 ? "text-[var(--lime)]" : "text-[var(--danger)]"}`}
            style={{ fontFamily: "var(--font-instrument)" }}
          >
            {formatPct(trader.roi)}
          </p>
          <p className="text-[10px] font-mono text-[var(--mute)] uppercase">
            ROI
          </p>
        </div>
        <div>
          <p
            className="text-base text-[var(--text)]"
            style={{ fontFamily: "var(--font-instrument)" }}
          >
            {formatPct(trader.win_rate)}
          </p>
          <p className="text-[10px] font-mono text-[var(--mute)] uppercase">
            Win
          </p>
        </div>
        <div>
          <p
            className="text-base text-[var(--text)]"
            style={{ fontFamily: "var(--font-instrument)" }}
          >
            {formatSharpe(trader.sharpe_ratio)}
          </p>
          <p className="text-[10px] font-mono text-[var(--mute)] uppercase">
            Sharpe
          </p>
        </div>
      </div>

      {/* Bottom row */}
      <div className="flex items-center justify-between text-[10px] font-mono text-[var(--mute)]">
        <span>Score: {formatCopyScore(trader.copy_score)}</span>
        <span>{trader.trade_count ?? 0} trades</span>
        <span>Active: {daysAgo(trader.last_trade_at)}</span>
      </div>
    </button>
  );
}

function TraderModal({
  trader,
  onClose,
  onCopy,
}: {
  trader: LeaderboardTrader;
  onClose: () => void;
  onCopy: () => void;
}) {
  const pnlPositive = trader.total_pnl >= 0;

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div
        className="app-frame p-6 w-full max-w-md"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between mb-6">
          <h3 className="text-lg text-[var(--text)] font-medium">
            Trader Details
          </h3>
          <button
            type="button"
            onClick={onClose}
            className="text-[var(--mute)] hover:text-[var(--text)] text-xl"
          >
            x
          </button>
        </div>

        {/* Identity */}
        <div className="flex items-center gap-4 mb-6">
          <Avatar seed={trader.proxy_wallet} size={56} />
          <div>
            <p className="text-lg text-[var(--text)] font-medium">
              {trader.username || shortenAddr(trader.proxy_wallet)}
            </p>
            <p className="text-xs font-mono text-[var(--mute)]">
              {trader.proxy_wallet}
            </p>
            {trader.leaderboard_rank != null && (
              <p className="text-xs text-[var(--lime)] mt-1">
                Rank #{trader.leaderboard_rank}
              </p>
            )}
          </div>
        </div>

        {/* PnL + Volume */}
        <div className="grid grid-cols-2 gap-4 mb-4">
          <div className="app-frame p-3 text-center">
            <p
              className={`text-xl ${pnlPositive ? "text-[var(--lime)]" : "text-[var(--danger)]"}`}
              style={{ fontFamily: "var(--font-instrument)" }}
            >
              {formatPnl(trader.total_pnl)}
            </p>
            <p className="text-[10px] font-mono text-[var(--mute)] uppercase">
              PnL
            </p>
          </div>
          <div className="app-frame p-3 text-center">
            <p
              className="text-xl text-[var(--text)]"
              style={{ fontFamily: "var(--font-instrument)" }}
            >
              {formatPnl(trader.total_volume)}
            </p>
            <p className="text-[10px] font-mono text-[var(--mute)] uppercase">
              Volume
            </p>
          </div>
        </div>

        {/* Performance stats */}
        <div className="grid grid-cols-3 gap-4 mb-4">
          <div className="app-frame p-3 text-center">
            <p
              className={`text-xl ${(trader.roi ?? 0) >= 0 ? "text-[var(--lime)]" : "text-[var(--danger)]"}`}
              style={{ fontFamily: "var(--font-instrument)" }}
            >
              {formatPct(trader.roi)}
            </p>
            <p className="text-[10px] font-mono text-[var(--mute)] uppercase">
              ROI
            </p>
          </div>
          <div className="app-frame p-3 text-center">
            <p
              className="text-xl text-[var(--text)]"
              style={{ fontFamily: "var(--font-instrument)" }}
            >
              {formatPct(trader.win_rate)}
            </p>
            <p className="text-[10px] font-mono text-[var(--mute)] uppercase">
              Win Rate
            </p>
          </div>
          <div className="app-frame p-3 text-center">
            <p
              className="text-xl text-[var(--text)]"
              style={{ fontFamily: "var(--font-instrument)" }}
            >
              {formatSharpe(trader.sharpe_ratio)}
            </p>
            <p className="text-[10px] font-mono text-[var(--mute)] uppercase">
              Sharpe
            </p>
          </div>
        </div>

        {/* Additional stats */}
        <div className="grid grid-cols-3 gap-4 mb-6">
          <div className="app-frame p-3 text-center">
            <p
              className="text-xl text-[var(--text)]"
              style={{ fontFamily: "var(--font-instrument)" }}
            >
              {formatCopyScore(trader.copy_score)}
            </p>
            <p className="text-[10px] font-mono text-[var(--mute)] uppercase">
              Copy Score
            </p>
          </div>
          <div className="app-frame p-3 text-center">
            <p
              className="text-xl text-[var(--text)]"
              style={{ fontFamily: "var(--font-instrument)" }}
            >
              {trader.trade_count ?? "--"}
            </p>
            <p className="text-[10px] font-mono text-[var(--mute)] uppercase">
              Trades
            </p>
          </div>
          <div className="app-frame p-3 text-center">
            <p
              className="text-xl text-[var(--text)]"
              style={{ fontFamily: "var(--font-instrument)" }}
            >
              {trader.max_drawdown != null
                ? `${trader.max_drawdown.toFixed(1)}%`
                : "--"}
            </p>
            <p className="text-[10px] font-mono text-[var(--mute)] uppercase">
              Max DD
            </p>
          </div>
        </div>

        {/* Activity */}
        <p className="text-xs text-[var(--mute)] mb-4 text-center">
          Last active: {daysAgo(trader.last_trade_at)}
          {trader.avg_trade_size != null &&
            ` | Avg trade: ${formatPnl(trader.avg_trade_size)}`}
        </p>

        <button type="button" onClick={onCopy} className="btn-lime w-full py-3">
          Copy @{trader.username || shortenAddr(trader.proxy_wallet)}
        </button>
      </div>
    </div>
  );
}

export default function LeadersPage() {
  const router = useRouter();
  const [traders, setTraders] = useState<LeaderboardTrader[]>([]);
  const [total, setTotal] = useState(0);
  const [loading, setLoading] = useState(true);
  const [loadingMore, setLoadingMore] = useState(false);
  const [error, setError] = useState("");
  const [activeCategory, setActiveCategory] = useState<string>("OVERALL");
  const [selectedTrader, setSelectedTrader] =
    useState<LeaderboardTrader | null>(null);
  const [manualAddress, setManualAddress] = useState("");
  const [manualError, setManualError] = useState("");

  const fetchTraders = useCallback(
    async (category: string, offset: number, append: boolean) => {
      try {
        if (append) {
          setLoadingMore(true);
        } else {
          setLoading(true);
        }
        const data = await getLeaderboard({
          category: category === "OVERALL" ? undefined : category,
          limit: PAGE_SIZE,
          offset,
        });
        if (append) {
          setTraders((prev) => [...prev, ...data.traders]);
        } else {
          setTraders(data.traders);
        }
        setTotal(data.total);
        setError("");
      } catch (e: any) {
        setError(e.message || "Failed to load leaderboard");
      } finally {
        setLoading(false);
        setLoadingMore(false);
      }
    },
    []
  );

  useEffect(() => {
    fetchTraders(activeCategory, 0, false);
  }, [activeCategory, fetchTraders]);

  const handleCategoryChange = (cat: string) => {
    setActiveCategory(cat);
    // fetchTraders is triggered by the useEffect above
  };

  const handleLoadMore = () => {
    fetchTraders(activeCategory, traders.length, true);
  };

  const handleManualAdd = async () => {
    if (!manualAddress.trim()) return;
    setManualError("");
    try {
      const leader: Leader = await getOrCreateLeaderByAddress(
        manualAddress.trim()
      );
      // Convert Leader to a minimal LeaderboardTrader for the modal
      const asTrader: LeaderboardTrader = {
        id: leader.id,
        proxy_wallet: leader.leader_proxy_addr,
        username: leader.display_name,
        profile_image: null,
        x_username: null,
        leaderboard_rank: null,
        category: "OVERALL",
        total_pnl: 0,
        total_volume: 0,
        roi: null,
        win_rate: null,
        sharpe_ratio: null,
        sortino_ratio: null,
        max_drawdown: null,
        copy_score: null,
        trade_count: null,
        avg_trade_size: null,
        last_trade_at: null,
        is_active: leader.is_active,
      };
      setSelectedTrader(asTrader);
      setManualAddress("");
    } catch (e: any) {
      setManualError(e.message || "Failed to find leader");
    }
  };

  const handleCopy = () => {
    if (selectedTrader) {
      router.push("/dashboard/trade");
    }
  };

  const hasMore = traders.length < total;

  return (
    <div className="space-y-8">
      {/* Header */}
      <div>
        <h1
          className="text-3xl sm:text-4xl text-[var(--text)] mb-2"
          style={{ fontFamily: "var(--font-instrument)" }}
        >
          Leaderboard
        </h1>
        <p className="text-[var(--mute)] text-sm">
          Browse top Polymarket traders ranked by real performance metrics.
        </p>
      </div>

      {/* Manual address input */}
      <div className="app-frame p-5">
        <label className="text-xs font-mono text-[var(--mute)] uppercase tracking-wider block mb-2">
          Enter leader proxy address
        </label>
        <div className="flex gap-2">
          <input
            type="text"
            placeholder="0x..."
            value={manualAddress}
            onChange={(e) => setManualAddress(e.target.value)}
            className="flex-1 px-4 py-2.5 rounded-xl bg-[var(--ink-3)] border border-[var(--line)] text-[var(--text)] text-sm font-mono placeholder:text-[var(--mute)] focus:outline-none focus:border-[var(--lime)]/50"
          />
          <button
            type="button"
            onClick={handleManualAdd}
            className="btn-lime px-5"
          >
            Find
          </button>
        </div>
        {manualError && (
          <p className="text-[var(--danger)] text-xs mt-2">{manualError}</p>
        )}
      </div>

      {/* Category filter pills */}
      <div className="flex items-center gap-2 flex-wrap">
        {CATEGORIES.map((cat) => (
          <button
            key={cat}
            type="button"
            onClick={() => handleCategoryChange(cat)}
            className={`pill ${cat === activeCategory ? "active" : ""}`}
          >
            {cat}
          </button>
        ))}
      </div>

      {/* Traders grid */}
      {loading ? (
        <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-4">
          {[1, 2, 3, 4, 5, 6].map((i) => (
            <div key={i} className="tc p-5 animate-pulse">
              <div className="flex items-center gap-3 mb-3">
                <div className="w-10 h-10 rounded-full bg-[var(--ink-3)]" />
                <div>
                  <div className="h-4 w-24 bg-[var(--ink-3)] rounded mb-1" />
                  <div className="h-3 w-16 bg-[var(--ink-3)] rounded" />
                </div>
              </div>
              <div className="h-10 w-full bg-[var(--ink-3)] rounded mb-3" />
              <div className="h-6 w-full bg-[var(--ink-3)] rounded" />
            </div>
          ))}
        </div>
      ) : error ? (
        <div className="app-frame p-8 text-center">
          <p className="text-[var(--danger)] text-sm mb-2">{error}</p>
          <p className="text-[var(--mute)] text-xs">
            Make sure the API is running and try again.
          </p>
        </div>
      ) : traders.length === 0 ? (
        <div className="app-frame p-8 text-center dotbg">
          <p className="text-[var(--mute)] text-base mb-2">
            No traders found
          </p>
          <p className="text-[var(--mute)] text-sm">
            {activeCategory !== "OVERALL"
              ? `No traders in the ${activeCategory} category yet. Try OVERALL.`
              : "Use the input above to add a leader by their proxy address."}
          </p>
        </div>
      ) : (
        <>
          {/* Result count */}
          <p className="text-xs font-mono text-[var(--mute)]">
            Showing {traders.length} of {total} traders
          </p>

          <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-4">
            {traders.map((trader) => (
              <TraderCard
                key={trader.id}
                trader={trader}
                onSelect={setSelectedTrader}
              />
            ))}
          </div>

          {/* Load more */}
          {hasMore && (
            <div className="flex justify-center pt-4">
              <button
                type="button"
                onClick={handleLoadMore}
                disabled={loadingMore}
                className="btn-lime px-8 py-3 disabled:opacity-50"
              >
                {loadingMore ? "Loading..." : `Load More (${total - traders.length} remaining)`}
              </button>
            </div>
          )}
        </>
      )}

      {/* Trader modal */}
      {selectedTrader && (
        <TraderModal
          trader={selectedTrader}
          onClose={() => setSelectedTrader(null)}
          onCopy={handleCopy}
        />
      )}
    </div>
  );
}
