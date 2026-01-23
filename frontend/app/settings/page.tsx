"use client";

import { useState, useEffect } from "react";
import { useRouter } from "next/navigation";
import { useWallet } from "../../providers/WalletContext";
import TopNav from "../../components/TopNav";
import { getRelationshipStatus, getLeaders, type Leader } from "../../lib/api";

export default function SettingsPage() {
  const router = useRouter();
  const { safeAddress } = useWallet();
  const [relationshipId, setRelationshipId] = useState<string>();
  const [leaders, setLeaders] = useState<Leader[]>([]);
  const [selectedLeaderId, setSelectedLeaderId] = useState<string>("");
  const [allocation, setAllocation] = useState("250");
  const [maxPerTrade, setMaxPerTrade] = useState("100");
  const [maxTotalExposure, setMaxTotalExposure] = useState("1000");
  const [dailyLossLimit, setDailyLossLimit] = useState("50");
  const [isActive, setIsActive] = useState(false);
  const [isLoading, setIsLoading] = useState(false);
  const [error, setError] = useState<string>();

  useEffect(() => {
    if (!safeAddress) {
      router.push("/onboard");
      return;
    }

    // Load data asynchronously without blocking render
    const storedRelationshipId = localStorage.getItem("relationshipId");
    if (storedRelationshipId) {
      setRelationshipId(storedRelationshipId);
      // Don't await - let it load in background
      loadRelationshipStatus(storedRelationshipId).catch(console.error);
    }

    // Load leaders in background
    loadLeaders().catch(console.error);
  }, [safeAddress, router]);

  const loadRelationshipStatus = async (relId: string) => {
    try {
      setIsLoading(true);
      const status = await getRelationshipStatus(relId);
      setIsActive(status.relationship.status === "ACTIVE");
      setAllocation(status.relationship.allocation_usdc);
      setMaxPerTrade(status.relationship.max_per_market_usdc);
      setMaxTotalExposure(status.relationship.max_total_exposure_usdc);
      setDailyLossLimit(status.relationship.max_daily_loss_usdc);
    } catch (err) {
      console.error("Failed to load relationship status:", err);
      setError(err instanceof Error ? err.message : "Failed to load relationship status");
    } finally {
      setIsLoading(false);
    }
  };

  const loadLeaders = async () => {
    try {
      setIsLoading(true);
      const leadersList = await getLeaders();
      setLeaders(leadersList);
      if (leadersList.length > 0) {
        setSelectedLeaderId(leadersList[0].id);
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to load traders");
    } finally {
      setIsLoading(false);
    }
  };

  const handleSave = async () => {
    // TODO: Implement update relationship API call
    setError("Update functionality coming soon");
  };

  const handleToggleActive = async () => {
    // TODO: Implement pause/resume relationship API call
    setIsActive(!isActive);
  };

  return (
    <main className="container">
      <header className="header">
        <div className="brand">
          <h1>Settings</h1>
        </div>
        <TopNav />
      </header>

      <section className="grid">
        <div className="card">
          <h2>Risk Limits</h2>
          {error && <p className="error">{error}</p>}

          <div className="field">
            <label htmlFor="leader">Trader to follow</label>
            <select
              id="leader"
              value={selectedLeaderId}
              onChange={(e) => setSelectedLeaderId(e.target.value)}
              disabled={isLoading || leaders.length === 0}
            >
              {leaders.length === 0 ? (
                <option value="">Loading traders...</option>
              ) : (
                leaders.map((leader) => (
                  <option key={leader.id} value={leader.id}>
                    {leader.display_name || "Trader"}
                  </option>
                ))
              )}
            </select>
          </div>

          <div className="field">
            <label htmlFor="allocation">How much to allocate? (USDC)</label>
            <input
              id="allocation"
              type="number"
              value={allocation}
              onChange={(e) => setAllocation(e.target.value)}
              placeholder="250"
              disabled={isLoading}
            />
          </div>

          <div className="field">
            <label htmlFor="maxPerTrade">Max per trade (USDC)</label>
            <input
              id="maxPerTrade"
              type="number"
              value={maxPerTrade}
              onChange={(e) => setMaxPerTrade(e.target.value)}
              placeholder="100"
              disabled={isLoading}
            />
          </div>

          <div className="field">
            <label htmlFor="maxTotalExposure">Max total exposure (USDC)</label>
            <input
              id="maxTotalExposure"
              type="number"
              value={maxTotalExposure}
              onChange={(e) => setMaxTotalExposure(e.target.value)}
              placeholder="1000"
              disabled={isLoading}
            />
          </div>

          <div className="field">
            <label htmlFor="dailyLossLimit">Daily loss limit (USDC)</label>
            <input
              id="dailyLossLimit"
              type="number"
              value={dailyLossLimit}
              onChange={(e) => setDailyLossLimit(e.target.value)}
              placeholder="50"
              disabled={isLoading}
            />
          </div>

          <button className="button" onClick={handleSave} disabled={isLoading}>
            Save Settings
          </button>
        </div>

        <div className="card">
          <h2>Copy Trading</h2>
          <p className="muted">
            Pause or resume copy trading
          </p>
          <div className="status-line">
            <span>Status</span>
            <span className={isActive ? "status-active" : "status-inactive"}>
              {isActive ? "Active" : "Paused"}
            </span>
          </div>
          <button
            className="button"
            onClick={handleToggleActive}
            disabled={isLoading}
          >
            {isActive ? "Pause Trading" : "Resume Trading"}
          </button>
        </div>
      </section>
    </main>
  );
}
