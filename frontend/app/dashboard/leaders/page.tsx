"use client";

import { useEffect, useState, useCallback } from "react";
import { useRouter } from "next/navigation";
import {
  getLeaderboard,
  getOrCreateLeaderByAddress,
  Leader,
  LeaderboardTrader,
  LeaderboardSortBy,
} from "@/lib/api";
import Avatar from "@/components/polyvest/Avatar";

const CATEGORIES = [
  { key: "OVERALL", label: "All" },
  { key: "POLITICS", label: "Politics" },
  { key: "CRYPTO", label: "Crypto" },
  { key: "ECONOMICS", label: "Economics" },
  { key: "SPORTS", label: "Sports" },
  { key: "CULTURE", label: "Culture" },
  { key: "TECH", label: "Tech" },
] as const;

const SORT_OPTIONS: { key: LeaderboardSortBy; label: string }[] = [
  { key: "pnl", label: "P&L" },
  { key: "roi", label: "ROI" },
  { key: "win_rate", label: "Win Rate" },
  { key: "sharpe", label: "Sharpe" },
  { key: "copy_score", label: "Copy Score" },
  { key: "copiers", label: "Copiers" },
  { key: "trade_count", label: "Trades" },
];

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
  return `${diffDays}d ago`;
}

function shortenAddr(addr: string): string {
  return `${addr.slice(0, 6)}...${addr.slice(-4)}`;
}

function tierColor(tier: string | null): string {
  switch (tier?.toLowerCase()) {
    case "elite":
    case "top":
      return "text-[var(--lime)]";
    case "strong":
    case "good":
      return "text-emerald-400";
    case "average":
    case "moderate":
      return "text-yellow-400";
    default:
      return "text-[var(--mute)]";
  }
}

function categoryBadge(cat: string): string {
  const map: Record<string, string> = {
    POLITICS: "bg-blue-500/15 text-blue-400",
    CRYPTO: "bg-purple-500/15 text-purple-400",
    ECONOMICS: "bg-amber-500/15 text-amber-400",
    SPORTS: "bg-green-500/15 text-green-400",
    CULTURE: "bg-pink-500/15 text-pink-400",
    TECH: "bg-cyan-500/15 text-cyan-400",
  };
  return map[cat] || "bg-[var(--ink-3)] text-[var(--mute)]";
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
      <div className="flex items-center gap-3 mb-3">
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
          <div className="flex items-center gap-2 mt-0.5">
            <p className="text-xs font-mono text-[var(--mute)] truncate">
              {shortenAddr(trader.proxy_wallet)}
            </p>
            {trader.primary_category && trader.primary_category !== "OVERALL" && (
              <span
                className={`text-[9px] font-mono uppercase px-1.5 py-0.5 rounded-full ${categoryBadge(trader.primary_category)}`}
              >
                {trader.primary_category}
              </span>
            )}
          </div>
        </div>
        {trader.leaderboard_rank != null && (
          <span className="text-xs font-mono text-[var(--mute)]">
            #{trader.leaderboard_rank}
          </span>
        )}
      </div>

      {/* PnL + ROI row */}
      <div className="flex items-baseline justify-between mb-3">
        <div>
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
        {trader.roi_percent != null && (
          <div className="text-right">
            <p
              className={`text-lg ${trader.roi_percent >= 0 ? "text-[var(--lime)]" : "text-[var(--danger)]"}`}
              style={{ fontFamily: "var(--font-instrument)" }}
            >
              {formatPct(trader.roi_percent)}
            </p>
            <p className="text-[10px] font-mono text-[var(--mute)] uppercase">
              ROI
            </p>
          </div>
        )}
      </div>

      {/* Stats grid */}
      <div className="grid grid-cols-3 gap-2 text-center mb-3">
        <div>
          <p
            className="text-sm text-[var(--text)]"
            style={{ fontFamily: "var(--font-instrument)" }}
          >
            {formatPct(trader.win_rate)}
          </p>
          <p className="text-[10px] font-mono text-[var(--mute)] uppercase">
            Win Rate
          </p>
        </div>
        <div>
          <p
            className="text-sm text-[var(--text)]"
            style={{ fontFamily: "var(--font-instrument)" }}
          >
            {formatSharpe(trader.sharpe_ratio)}
          </p>
          <p className="text-[10px] font-mono text-[var(--mute)] uppercase">
            Sharpe
          </p>
        </div>
        <div>
          <p
            className="text-sm text-[var(--text)]"
            style={{ fontFamily: "var(--font-instrument)" }}
          >
            {formatCopyScore(trader.copy_score)}
          </p>
          <p className="text-[10px] font-mono text-[var(--mute)] uppercase">
            Score
          </p>
        </div>
      </div>

      {/* Bottom row */}
      <div className="flex items-center justify-between text-[10px] font-mono text-[var(--mute)]">
        <span>{trader.trade_count ?? 0} trades</span>
        {trader.copiers_count > 0 && (
          <span className="text-[var(--lime)]">
            {trader.copiers_count} copier{trader.copiers_count !== 1 ? "s" : ""}
          </span>
        )}
        <span>{daysAgo(trader.last_trade_at)}</span>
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
        className="app-frame p-6 w-full max-w-lg max-h-[90vh] overflow-y-auto"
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
        <div className="flex items-center gap-4 mb-5">
          <Avatar seed={trader.proxy_wallet} size={56} />
          <div className="min-w-0 flex-1">
            <p className="text-lg text-[var(--text)] font-medium truncate">
              {trader.username || shortenAddr(trader.proxy_wallet)}
            </p>
            <p className="text-xs font-mono text-[var(--mute)] truncate">
              {trader.proxy_wallet}
            </p>
            <div className="flex items-center gap-2 mt-1">
              {trader.leaderboard_rank != null && (
                <span className="text-xs text-[var(--lime)]">
                  Rank #{trader.leaderboard_rank}
                </span>
              )}
              {trader.tier && (
                <span className={`text-xs ${tierColor(trader.tier)}`}>
                  {trader.tier}
                </span>
              )}
              {trader.primary_category !== "OVERALL" && (
                <span
                  className={`text-[10px] font-mono uppercase px-1.5 py-0.5 rounded-full ${categoryBadge(trader.primary_category)}`}
                >
                  {trader.primary_category}
                </span>
              )}
            </div>
          </div>
        </div>

        {/* PnL + Volume + ROI */}
        <div className="grid grid-cols-3 gap-3 mb-4">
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
              className={`text-xl ${(trader.roi_percent ?? 0) >= 0 ? "text-[var(--lime)]" : "text-[var(--danger)]"}`}
              style={{ fontFamily: "var(--font-instrument)" }}
            >
              {formatPct(trader.roi_percent)}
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
              {formatPnl(trader.total_volume)}
            </p>
            <p className="text-[10px] font-mono text-[var(--mute)] uppercase">
              Volume
            </p>
          </div>
        </div>

        {/* Performance stats */}
        <div className="grid grid-cols-3 gap-3 mb-4">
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
        </div>

        {/* Additional stats */}
        <div className="grid grid-cols-3 gap-3 mb-4">
          <div className="app-frame p-3 text-center">
            <p
              className="text-xl text-[var(--text)]"
              style={{ fontFamily: "var(--font-instrument)" }}
            >
              {trader.profit_factor != null
                ? trader.profit_factor.toFixed(2)
                : "--"}
            </p>
            <p className="text-[10px] font-mono text-[var(--mute)] uppercase">
              Profit Factor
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

        {/* Copiers + Activity */}
        <div className="grid grid-cols-2 gap-3 mb-4">
          <div className="app-frame p-3 text-center">
            <p
              className="text-xl text-[var(--lime)]"
              style={{ fontFamily: "var(--font-instrument)" }}
            >
              {trader.copiers_count}
            </p>
            <p className="text-[10px] font-mono text-[var(--mute)] uppercase">
              Copiers
            </p>
          </div>
          <div className="app-frame p-3 text-center">
            <p
              className="text-xl text-[var(--text)]"
              style={{ fontFamily: "var(--font-instrument)" }}
            >
              {trader.track_record_days ?? "--"}
            </p>
            <p className="text-[10px] font-mono text-[var(--mute)] uppercase">
              Track Record (d)
            </p>
          </div>
        </div>

        {/* Recommendation */}
        {trader.recommendation && (
          <div className="app-frame p-3 mb-4">
            <p className="text-[10px] font-mono text-[var(--mute)] uppercase mb-1">
              Recommendation
            </p>
            <p className="text-sm text-[var(--text)]">
              {trader.recommendation}
            </p>
          </div>
        )}

        {/* Red flags */}
        {trader.red_flags.length > 0 && (
          <div className="app-frame p-3 mb-4 border-[var(--danger)]/30">
            <p className="text-[10px] font-mono text-[var(--danger)] uppercase mb-1">
              Red Flags
            </p>
            <ul className="text-xs text-[var(--danger)]/80 space-y-0.5">
              {trader.red_flags.map((flag, i) => (
                <li key={i}>- {flag}</li>
              ))}
            </ul>
          </div>
        )}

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
  const [sortBy, setSortBy] = useState<LeaderboardSortBy>("pnl");
  const [selectedTrader, setSelectedTrader] =
    useState<LeaderboardTrader | null>(null);
  const [manualAddress, setManualAddress] = useState("");
  const [manualError, setManualError] = useState("");

  const fetchTraders = useCallback(
    async (category: string, sort: LeaderboardSortBy, offset: number, append: boolean) => {
      try {
        if (append) {
          setLoadingMore(true);
        } else {
          setLoading(true);
        }
        const data = await getLeaderboard({
          category,
          sort_by: sort,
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
    fetchTraders(activeCategory, sortBy, 0, false);
  }, [activeCategory, sortBy, fetchTraders]);

  const handleCategoryChange = (cat: string) => {
    setActiveCategory(cat);
  };

  const handleSortChange = (sort: LeaderboardSortBy) => {
    setSortBy(sort);
  };

  const handleLoadMore = () => {
    fetchTraders(activeCategory, sortBy, traders.length, true);
  };

  const handleManualAdd = async () => {
    if (!manualAddress.trim()) return;
    setManualError("");
    try {
      const leader: Leader = await getOrCreateLeaderByAddress(
        manualAddress.trim()
      );
      const asTrader: LeaderboardTrader = {
        id: leader.id,
        proxy_wallet: leader.leader_proxy_addr,
        username: leader.display_name,
        profile_image: null,
        x_username: null,
        leaderboard_rank: null,
        category: "OVERALL",
        primary_category: "OVERALL",
        total_pnl: 0,
        total_volume: 0,
        roi: null,
        roi_percent: null,
        win_rate: null,
        sharpe_ratio: null,
        sortino_ratio: null,
        max_drawdown: null,
        profit_factor: null,
        copy_score: null,
        trade_count: null,
        avg_trade_size: null,
        tier: null,
        red_flags: [],
        recommendation: null,
        track_record_days: null,
        copiers_count: 0,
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
    <div className="space-y-6">
      {/* Header */}
      <div>
        <h1
          className="text-3xl sm:text-4xl text-[var(--text)] mb-2"
          style={{ fontFamily: "var(--font-instrument)" }}
        >
          Leaderboard
        </h1>
        <p className="text-[var(--mute)] text-sm">
          Top Polymarket traders ranked by real performance. Filter by industry, sort by any metric.
        </p>
      </div>

      {/* Manual address input */}
      <div className="app-frame p-4">
        <label className="text-xs font-mono text-[var(--mute)] uppercase tracking-wider block mb-2">
          Look up trader by address
        </label>
        <div className="flex gap-2">
          <input
            type="text"
            placeholder="0x..."
            value={manualAddress}
            onChange={(e) => setManualAddress(e.target.value)}
            onKeyDown={(e) => e.key === "Enter" && handleManualAdd()}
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

      {/* Controls row: Category filter + Sort */}
      <div className="flex flex-col sm:flex-row sm:items-center gap-3">
        {/* Category pills */}
        <div className="flex items-center gap-1.5 flex-wrap flex-1">
          {CATEGORIES.map((cat) => (
            <button
              key={cat.key}
              type="button"
              onClick={() => handleCategoryChange(cat.key)}
              className={`pill ${cat.key === activeCategory ? "active" : ""}`}
            >
              {cat.label}
            </button>
          ))}
        </div>

        {/* Sort dropdown */}
        <div className="flex items-center gap-2">
          <span className="text-[10px] font-mono text-[var(--mute)] uppercase">
            Sort by
          </span>
          <select
            value={sortBy}
            onChange={(e) => handleSortChange(e.target.value as LeaderboardSortBy)}
            className="px-3 py-1.5 rounded-lg bg-[var(--ink-3)] border border-[var(--line)] text-[var(--text)] text-xs font-mono focus:outline-none focus:border-[var(--lime)]/50 cursor-pointer"
          >
            {SORT_OPTIONS.map((opt) => (
              <option key={opt.key} value={opt.key}>
                {opt.label}
              </option>
            ))}
          </select>
        </div>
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
              ? `No active traders in ${CATEGORIES.find(c => c.key === activeCategory)?.label ?? activeCategory}. Try "All".`
              : "Trigger a sync to populate the leaderboard, or enter a trader address above."}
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
                {loadingMore
                  ? "Loading..."
                  : `Load More (${total - traders.length} remaining)`}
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
