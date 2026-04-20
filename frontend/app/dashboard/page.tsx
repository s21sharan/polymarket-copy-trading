"use client";

import { useEffect, useState, useRef } from "react";
import { useRouter, usePathname } from "next/navigation";
import { useWallet } from "@/providers/WalletContext";
import PortfolioHero from "@/components/PortfolioHero";
import PositionsList from "@/components/PositionsList";
import OrderHistory from "@/components/OrderHistory";
import KPI from "@/components/polyvest/KPI";
import Avatar from "@/components/polyvest/Avatar";
import Sparkline from "@/components/polyvest/Sparkline";
import { getRelationshipStatus, getOrCreateLeaderByAddress } from "@/lib/api";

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

  useEffect(() => {
    if (isRestoring) return;
    if (pathname !== "/dashboard") return;
    if (hasRedirectedRef.current) return;
    if (!eoaAddress || !safeAddress) return;

    const checkRelationship = async () => {
      setIsChecking(true);
      const storedRelationshipId = localStorage.getItem("relationshipId");
      if (storedRelationshipId) {
        try {
          await getRelationshipStatus(storedRelationshipId);
          setRelationshipId(storedRelationshipId);
          setHasRelationship(true);
        } catch {
          localStorage.removeItem("relationshipId");
          setHasRelationship(false);
        }
      } else {
        setHasRelationship(false);
      }
      setIsChecking(false);
    };
    checkRelationship();
  }, [eoaAddress, safeAddress, isRestoring, pathname]);

  const handleAddLeader = async () => {
    if (!leaderAddress.trim()) return;
    setLeaderError("");
    try {
      const leader = await getOrCreateLeaderByAddress(leaderAddress.trim());
      router.push("/dashboard/trade");
    } catch (e: any) {
      setLeaderError(e.message || "Failed to add leader");
    }
  };

  if (isChecking) {
    return (
      <div className="space-y-8">
        <div className="app-frame p-8 animate-pulse">
          <div className="h-4 w-24 bg-[var(--ink-3)] rounded mb-3" />
          <div className="h-14 w-48 bg-[var(--ink-3)] rounded" />
          <div className="h-32 w-full bg-[var(--ink-3)] rounded mt-4" />
        </div>
        <div className="grid grid-cols-2 sm:grid-cols-4 gap-3">
          {[1, 2, 3, 4].map((i) => (
            <div key={i} className="app-frame p-5 animate-pulse">
              <div className="h-3 w-16 bg-[var(--ink-3)] rounded mb-3" />
              <div className="h-7 w-20 bg-[var(--ink-3)] rounded" />
            </div>
          ))}
        </div>
      </div>
    );
  }

  if (hasRelationship === false) {
    return (
      <div className="space-y-8">
        {/* Empty state hero */}
        <div className="app-frame p-10 text-center dotbg">
          <h2
            className="text-3xl sm:text-4xl text-[var(--text)] mb-3"
            style={{ fontFamily: "var(--font-instrument)" }}
          >
            Start copying a trader
          </h2>
          <p className="text-[var(--mute)] text-base mb-8 max-w-md mx-auto">
            Enter a Polymarket leader address to begin mirroring their trades automatically.
          </p>

          {/* Leader address input */}
          <div className="max-w-md mx-auto flex flex-col gap-3">
            <div className="flex gap-2">
              <input
                type="text"
                placeholder="0x... leader proxy address"
                value={leaderAddress}
                onChange={(e) => setLeaderAddress(e.target.value)}
                className="flex-1 px-4 py-3 rounded-xl bg-[var(--ink-3)] border border-[var(--line)] text-[var(--text)] text-sm font-mono placeholder:text-[var(--mute)] focus:outline-none focus:border-[var(--lime)]/50"
              />
              <button
                type="button"
                onClick={handleAddLeader}
                className="btn-lime px-6"
              >
                Go
              </button>
            </div>
            {leaderError && (
              <p className="text-[var(--danger)] text-xs">{leaderError}</p>
            )}
          </div>

          <div className="flex flex-col sm:flex-row items-center justify-center gap-3 mt-6">
            <button
              type="button"
              onClick={() => router.push("/dashboard/leaders")}
              className="btn-ghost"
            >
              Browse Leaders
            </button>
            <button
              type="button"
              onClick={() => router.push("/dashboard/trade")}
              className="btn-ghost"
            >
              Copy Setup
            </button>
          </div>
        </div>
      </div>
    );
  }

  return (
    <div className="space-y-8">
      {/* Portfolio Hero */}
      <PortfolioHero relationshipId={relationshipId} />

      {/* KPI Row */}
      <div className="grid grid-cols-2 sm:grid-cols-4 gap-3">
        <KPI label="Realized P&L" value="$0.00" change="+0%" positive />
        <KPI label="Unrealized" value="$0.00" change="0%" positive />
        <KPI label="Projected" value="--" />
        <KPI label="Net change" value="$0.00" change="--" />
      </div>

      {/* Two column layout: Positions + Sidebar */}
      <div className="grid grid-cols-1 lg:grid-cols-3 gap-6">
        {/* Main content */}
        <div className="lg:col-span-2 space-y-8">
          {/* Live Mirrors */}
          <div>
            <div className="flex items-center justify-between mb-4">
              <h3 className="text-lg text-[var(--text)] font-medium">Live Mirrors</h3>
              <span className="text-xs font-mono text-[var(--mute)]">Positions</span>
            </div>
            <PositionsList />
          </div>

          {/* Trade Activity */}
          <div>
            <div className="flex items-center justify-between mb-4">
              <h3 className="text-lg text-[var(--text)] font-medium">Trade Activity</h3>
              <span className="text-xs font-mono text-[var(--mute)]">Recent orders</span>
            </div>
            <OrderHistory />
          </div>
        </div>

        {/* Right sidebar */}
        <div className="space-y-4">
          {/* Risk meter placeholder */}
          <div className="app-frame p-5">
            <span className="text-xs font-mono text-[var(--mute)] uppercase tracking-wider block mb-3">
              Portfolio Risk
            </span>
            <div className="h-2 rounded-full bg-[var(--ink-3)] overflow-hidden mb-2">
              <div className="h-full w-1/4 rounded-full bg-[var(--lime)]" />
            </div>
            <span className="text-xs text-[var(--mute)]">Low exposure</span>
          </div>

          {/* Leader card */}
          <div className="tc p-5">
            <div className="flex items-center gap-3 mb-4">
              <Avatar seed={relationshipId || "leader"} size={36} />
              <div>
                <p className="text-sm text-[var(--text)] font-medium">Your Leader</p>
                <p className="text-xs font-mono text-[var(--mute)]">Active</p>
              </div>
            </div>
            <Sparkline seed={relationshipId || "leader"} w={200} h={50} />
            <button
              type="button"
              onClick={() => router.push("/dashboard/trade")}
              className="btn-ghost text-xs mt-4 w-full"
            >
              Adjust copy settings
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
