"use client";

import usePortfolio from "../hooks/usePortfolio";
import { getLeaders, type Leader } from "../lib/api";
import { useState, useEffect } from "react";

interface CopyTradingStatusProps {
  relationshipId?: string;
}

export default function CopyTradingStatus({ relationshipId }: CopyTradingStatusProps) {
  const { portfolio } = usePortfolio(relationshipId);
  const [leader, setLeader] = useState<Leader | null>(null);

  useEffect(() => {
    const loadLeader = async () => {
      try {
        const leaders = await getLeaders();
        // TODO: Get actual leader from relationship
        if (leaders.length > 0) {
          setLeader(leaders[0]);
        }
      } catch (err) {
        console.error("Failed to load leader:", err);
      }
    };
    loadLeader();
  }, []);

  if (!portfolio) {
    return null;
  }

  return (
    <div className="card">
      <h2>Copy Trading Status</h2>
      <div className="status-line">
        <span>Status</span>
        <span className={portfolio.active ? "status-active" : "status-inactive"}>
          {portfolio.active ? "Active" : "Paused"}
        </span>
      </div>
      {leader && (
        <div className="status-line">
          <span>Following</span>
          <span>{leader.display_name || "Trader"}</span>
        </div>
      )}
    </div>
  );
}
