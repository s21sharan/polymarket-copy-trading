"use client";

import { useEffect, useState, useRef } from "react";
import { useRouter, usePathname } from "next/navigation";
import { useWallet } from "@/providers/WalletContext";
import usePortfolio from "@/hooks/usePortfolio";
import useUsdcBalance from "@/hooks/useUsdcBalance";
import PortfolioHero from "@/components/PortfolioHero";
import PositionsList from "@/components/PositionsList";
import OrderHistory from "@/components/OrderHistory";
import Avatar from "@/components/polyvest/Avatar";
import Sparkline from "@/components/polyvest/Sparkline";
import { getRelationshipStatus, getRelationships, getOrCreateLeaderByAddress } from "@/lib/api";

function Section({
  title,
  kicker,
  children,
  right,
}: {
  title: string;
  kicker?: string;
  children: React.ReactNode;
  right?: React.ReactNode;
}) {
  return (
    <section style={{ marginTop: 32 }}>
      <div style={{ display: "flex", alignItems: "baseline", justifyContent: "space-between", marginBottom: 14 }}>
        <div>
          {kicker && (
            <div className="mono" style={{ fontSize: 10, color: "var(--lime-dim)", letterSpacing: ".18em", marginBottom: 6 }}>
              {kicker}
            </div>
          )}
          <h2 className="serif" style={{ fontSize: 28, margin: 0, letterSpacing: "-0.015em" }}>{title}</h2>
        </div>
        {right}
      </div>
      {children}
    </section>
  );
}

export default function DashboardOverviewPage() {
  const router = useRouter();
  const pathname = usePathname();
  const { eoaAddress, safeAddress, isRestoring } = useWallet();
  const [relationshipId, setRelationshipId] = useState<string>();
  const [hasRelationship, setHasRelationship] = useState<boolean | null>(null);
  const [isChecking, setIsChecking] = useState(true);
  const [leaderAddress, setLeaderAddress] = useState("");
  const [leaderError, setLeaderError] = useState("");
  const hasRedirectedRef = useRef(false);

  const { portfolio, isLoading: portfolioLoading } = usePortfolio(relationshipId);
  const { balance: safeUsdcBalance } = useUsdcBalance(safeAddress);
  const { balance: sessionKeyUsdcBalance } = useUsdcBalance(portfolio?.session_key_address ?? undefined);

  useEffect(() => {
    if (isRestoring) return;
    if (pathname !== "/dashboard") return;
    if (hasRedirectedRef.current) return;
    if (!eoaAddress || !safeAddress) return;

    const checkRelationship = async () => {
      setIsChecking(true);

      // 1. Try localStorage first
      const storedRelationshipId = localStorage.getItem("relationshipId");
      if (storedRelationshipId) {
        try {
          await getRelationshipStatus(storedRelationshipId);
          setRelationshipId(storedRelationshipId);
          setHasRelationship(true);
          setIsChecking(false);
          return;
        } catch {
          localStorage.removeItem("relationshipId");
        }
      }

      // 2. Fall back: query API for relationships by wallet
      try {
        const relationships = await getRelationships(safeAddress!);
        if (relationships.length > 0) {
          // Pick the first active relationship, or just the first one
          const active = relationships.find((r) => r.status === "ACTIVE") ?? relationships[0];
          localStorage.setItem("relationshipId", active.id);
          setRelationshipId(active.id);
          setHasRelationship(true);
          setIsChecking(false);
          return;
        }
      } catch {
        // API not available — fall through to empty state
      }

      setHasRelationship(false);
      setIsChecking(false);
    };
    checkRelationship();
  }, [eoaAddress, safeAddress, isRestoring, pathname]);

  const handleAddLeader = async () => {
    if (!leaderAddress.trim()) return;
    setLeaderError("");
    try {
      await getOrCreateLeaderByAddress(leaderAddress.trim());
      router.push("/dashboard/trade");
    } catch (e: any) {
      setLeaderError(e.message || "Failed to add leader");
    }
  };

  // Loading skeleton
  if (isChecking) {
    return (
      <div className="space-y-8">
        <div className="app-frame p-8 animate-pulse">
          <div className="h-4 w-24 bg-[var(--ink-3)] rounded mb-3" />
          <div className="h-14 w-48 bg-[var(--ink-3)] rounded" />
          <div className="h-32 w-full bg-[var(--ink-3)] rounded mt-4" />
        </div>
      </div>
    );
  }

  // Empty state — no relationship
  if (hasRelationship === false) {
    return (
      <div className="space-y-8">
        <div className="app-frame p-10 text-center dotbg">
          <h2 className="text-3xl sm:text-4xl text-[var(--text)] mb-3" style={{ fontFamily: "var(--font-instrument)" }}>
            Start copying a trader
          </h2>
          <p className="text-[var(--mute)] text-base mb-8 max-w-md mx-auto">
            Enter a Polymarket leader address to begin mirroring their trades automatically.
          </p>
          <div className="max-w-md mx-auto flex flex-col gap-3">
            <div className="flex gap-2">
              <input
                type="text"
                placeholder="0x... leader proxy address"
                value={leaderAddress}
                onChange={(e) => setLeaderAddress(e.target.value)}
                className="flex-1 px-4 py-3 rounded-xl bg-[var(--ink-3)] border border-[var(--line)] text-[var(--text)] text-sm font-mono placeholder:text-[var(--mute)] focus:outline-none focus:border-[var(--lime)]/50"
              />
              <button type="button" onClick={handleAddLeader} className="btn-lime px-6">Go</button>
            </div>
            {leaderError && <p className="text-[var(--danger)] text-xs">{leaderError}</p>}
          </div>
          <div className="flex flex-col sm:flex-row items-center justify-center gap-3 mt-6">
            <button type="button" onClick={() => router.push("/dashboard/leaders")} className="btn-ghost">Browse Leaders</button>
            <button type="button" onClick={() => router.push("/dashboard/trade")} className="btn-ghost">Copy Setup</button>
          </div>
        </div>
      </div>
    );
  }

  // ── Main dashboard (Classic layout) ──
  const summary = portfolio?.summary ?? null;
  const positions = portfolio?.positions ?? [];
  const orders = portfolio?.orders ?? [];
  const riskPct = summary && summary.allocation_usdc > 0
    ? Math.min((summary.total_value / summary.allocation_usdc) * 100, 100)
    : 0;

  return (
    <div>
      {/* Top row: 1.7fr hero + 1fr sidebar */}
      <div style={{ display: "grid", gridTemplateColumns: "1.7fr 1fr", gap: 20 }}>
        {/* Left: Portfolio Hero */}
        <PortfolioHero
          summary={summary}
          usdcBalance={(parseFloat(safeUsdcBalance || "0") + parseFloat(sessionKeyUsdcBalance || "0")).toFixed(2)}
          sessionKeyAddress={portfolio?.session_key_address ?? null}
          relationshipId={relationshipId}
        />

        {/* Right: Risk + Leader */}
        <div style={{ display: "flex", flexDirection: "column", gap: 20 }}>
          {/* Risk meter */}
          <div className="app-frame" style={{ padding: 22 }}>
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 14 }}>
              <div className="serif" style={{ fontSize: 22 }}>Portfolio risk</div>
              <span className="mono" style={{ fontSize: 11, color: "#9AA09A" }}>UPDATED JUST NOW</span>
            </div>
            <div style={{ height: 10, background: "#2a2a27", borderRadius: 999, overflow: "hidden", position: "relative" }}>
              <div style={{ position: "absolute", inset: 0, width: `${riskPct}%`, background: "var(--lime)", borderRadius: 999 }} />
            </div>
            <div style={{ display: "flex", justifyContent: "space-between", marginTop: 8, fontSize: 11, color: "#9AA09A", fontFamily: "'JetBrains Mono',monospace" }}>
              <span>LOW</span><span>MODERATE</span><span>HIGH</span>
            </div>
            <div className="mono" style={{ fontSize: 11, color: "#9AA09A", marginTop: 16, letterSpacing: ".08em" }}>
              SESSION KEY · {portfolio?.session_key_address ? "ACTIVE" : "NOT SET"}
            </div>
          </div>

          {/* Leader card */}
          <div className="app-frame" style={{ padding: 22 }}>
            <div style={{ display: "flex", alignItems: "center", gap: 12 }}>
              <Avatar seed={relationshipId || "leader"} size={48} />
              <div>
                <div style={{ fontSize: 14, fontWeight: 600 }}>Your Leader</div>
                <div className="mono" style={{ fontSize: 11, color: "#9AA09A" }}>Active</div>
              </div>
            </div>
            <div style={{ marginTop: 16, display: "grid", gridTemplateColumns: "1fr 1fr", gap: 10 }}>
              {[
                { label: "POSITIONS", value: String(summary?.position_count ?? 0) },
                { label: "ALLOCATION", value: `$${summary?.allocation_usdc?.toLocaleString() ?? "0"}` },
                { label: "VALUE", value: `$${summary?.total_value?.toLocaleString(undefined, { maximumFractionDigits: 0 }) ?? "0"}` },
                { label: "P&L", value: summary ? `${summary.total_pnl >= 0 ? "+" : ""}$${Math.abs(summary.total_pnl).toFixed(0)}` : "--" },
              ].map((m) => (
                <div key={m.label} style={{ padding: "10px 12px", border: "1px solid #242320", borderRadius: 10, background: "#0f0f0e" }}>
                  <div style={{ fontSize: 9, color: "#9AA09A", letterSpacing: ".1em", fontFamily: "'JetBrains Mono'", textTransform: "uppercase" }}>{m.label}</div>
                  <div className="serif tabular" style={{ fontSize: 20, color: "#F4F4EF", marginTop: 4 }}>{m.value}</div>
                </div>
              ))}
            </div>
            <button
              type="button"
              className="btn-ghost"
              style={{ marginTop: 14, width: "100%", justifyContent: "center" }}
              onClick={() => router.push("/dashboard/trade")}
            >
              Adjust copy settings
            </button>
          </div>
        </div>
      </div>

      {/* Live Mirrors */}
      <Section
        title="Live mirrors"
        kicker={`[ POSITIONS · ${positions.length} OPEN ]`}
      >
        <PositionsList positions={positions} orders={orders} summary={summary} />
      </Section>

      {/* Trade Activity */}
      <Section title="Trade activity" kicker="[ ACTIVITY FEED ]">
        <OrderHistory orders={orders} />
      </Section>
    </div>
  );
}
