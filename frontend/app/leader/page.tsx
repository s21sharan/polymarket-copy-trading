"use client";

import { useState, useEffect } from "react";
import TopNav from "../../components/TopNav";
import LeaderTransactions from "../../components/LeaderTransactions";
import { getLeaders, type Leader } from "../../lib/api";

export default function LeaderPage() {
  const [leaders, setLeaders] = useState<Leader[]>([]);
  const [selectedLeaderId, setSelectedLeaderId] = useState<string>("");
  const [error, setError] = useState<string>();
  const [isLoading, setIsLoading] = useState(true);

  useEffect(() => {
    // Load leaders in background - don't block navigation
    loadLeaders().catch(console.error);
  }, []);

  const loadLeaders = async () => {
    setIsLoading(true);
    try {
      const leadersList = await getLeaders();
      setLeaders(leadersList);
      if (leadersList.length > 0) {
        setSelectedLeaderId(leadersList[0].id);
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to load leaders");
    } finally {
      setIsLoading(false);
    }
  };

  const selectedLeader = leaders.find((l) => l.id === selectedLeaderId);

  return (
    <main className="container">
      <header className="header">
        <div className="brand">
          <h1>Leader Activity</h1>
        </div>
        <TopNav />
      </header>

      <section className="grid">
        <div className="card">
          <h2>Select Leader</h2>
          {error && <p className="error">{error}</p>}

          <div className="field">
            <label htmlFor="leader">Leader</label>
            <select
              id="leader"
              value={selectedLeaderId}
              onChange={(e) => setSelectedLeaderId(e.target.value)}
              disabled={isLoading || leaders.length === 0}
            >
              {leaders.length === 0 ? (
                <option value="">
                  {isLoading ? "Loading leaders..." : "No leaders available"}
                </option>
              ) : (
                leaders.map((leader) => (
                  <option key={leader.id} value={leader.id}>
                    {leader.display_name || leader.leader_proxy_addr.slice(0, 10) + "..."}
                  </option>
                ))
              )}
            </select>
          </div>

          {selectedLeader && (
            <div className="status-line">
              <span>Wallet</span>
              <span className="muted">{selectedLeader.leader_proxy_addr}</span>
            </div>
          )}
        </div>

        {selectedLeaderId && <LeaderTransactions leaderId={selectedLeaderId} />}
      </section>
    </main>
  );
}
