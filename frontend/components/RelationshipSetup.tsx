"use client";

import { useState, useEffect } from "react";
import { useWallet } from "../providers/WalletContext";
import {
  createRelationship,
  activateRelationship,
  getLeaders,
  type Leader,
} from "../lib/api";

interface RelationshipSetupProps {
  sessionKeyId?: string;
  sessionKeyAuthorized?: boolean;
  onRelationshipCreated?: (relationshipId: string) => void;
  onRelationshipActivated?: () => void;
  onCreateSessionKey?: (relationshipId: string) => Promise<void>;
}

export default function RelationshipSetup({
  sessionKeyId,
  sessionKeyAuthorized = false,
  onRelationshipCreated,
  onRelationshipActivated,
  onCreateSessionKey,
}: RelationshipSetupProps) {
  const { safeAddress } = useWallet();
  const [leaders, setLeaders] = useState<Leader[]>([]);
  const [selectedLeaderId, setSelectedLeaderId] = useState<string>("");
  const [allocation, setAllocation] = useState<string>("250");
  const [maxPerMarket, setMaxPerMarket] = useState<string>("100");
  const [maxExposure, setMaxExposure] = useState<string>("1000");
  const [maxDailyLoss, setMaxDailyLoss] = useState<string>("50");
  const [maxSlippage, setMaxSlippage] = useState<string>("75");
  const [relationshipId, setRelationshipId] = useState<string>();
  const [isCreating, setIsCreating] = useState(false);
  const [isActivating, setIsActivating] = useState(false);
  const [error, setError] = useState<string>();

  useEffect(() => {
    loadLeaders();
  }, []);

  const loadLeaders = async () => {
    try {
      const leadersList = await getLeaders();
      setLeaders(leadersList);
      if (leadersList.length > 0) {
        setSelectedLeaderId(leadersList[0].id);
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to load leaders");
    }
  };

  const handleCreateRelationship = async () => {
    if (!safeAddress) {
      setError("Wallet not connected");
      return;
    }

    if (!selectedLeaderId) {
      setError("Please select a leader");
      return;
    }

    setIsCreating(true);
    setError(undefined);

    try {
      const result = await createRelationship({
        follower_wallet: safeAddress,
        leader_id: selectedLeaderId,
        allocation_usdc: parseFloat(allocation),
        max_per_market_usdc: parseFloat(maxPerMarket),
        max_total_exposure_usdc: parseFloat(maxExposure),
        max_daily_loss_usdc: parseFloat(maxDailyLoss),
        max_slippage_bps: parseInt(maxSlippage),
      });

      setRelationshipId(result.relationship_id);
      onRelationshipCreated?.(result.relationship_id);
      
      // If session key doesn't exist yet, create it with relationship_id
      if (!sessionKeyId && onCreateSessionKey) {
        await onCreateSessionKey(result.relationship_id);
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to create relationship");
    } finally {
      setIsCreating(false);
    }
  };

  const handleActivateRelationship = async () => {
    if (!relationshipId) {
      setError("No relationship to activate");
      return;
    }

    setIsActivating(true);
    setError(undefined);

    try {
      await activateRelationship(relationshipId, false);
      onRelationshipActivated?.();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to activate relationship");
    } finally {
      setIsActivating(false);
    }
  };

  return (
    <div className="card">
      <h2>Relationship Setup</h2>
      <p className="muted">
        Create and activate a copy trading relationship with a leader.
      </p>

      {error && <p className="error">{error}</p>}

      <div className="field">
        <label htmlFor="leader">Leader</label>
        <select
          id="leader"
          value={selectedLeaderId}
          onChange={(e) => setSelectedLeaderId(e.target.value)}
          disabled={isCreating || isActivating}
        >
          {leaders.length === 0 ? (
            <option value="">Loading leaders...</option>
          ) : (
            leaders.map((leader) => (
              <option key={leader.id} value={leader.id}>
                {leader.display_name || leader.leader_proxy_addr}
              </option>
            ))
          )}
        </select>
      </div>

      <div className="inline">
        <div className="field" style={{ flex: 1 }}>
          <label htmlFor="allocation">Allocation (USDC)</label>
          <input
            id="allocation"
            type="number"
            value={allocation}
            onChange={(e) => setAllocation(e.target.value)}
            placeholder="250"
            disabled={isCreating || isActivating}
          />
        </div>
        <div className="field" style={{ flex: 1 }}>
          <label htmlFor="slippage">Max slippage (bps)</label>
          <input
            id="slippage"
            type="number"
            value={maxSlippage}
            onChange={(e) => setMaxSlippage(e.target.value)}
            placeholder="75"
            disabled={isCreating || isActivating}
          />
        </div>
      </div>

      <div className="field">
        <label htmlFor="maxPerMarket">Max per market (USDC)</label>
        <input
          id="maxPerMarket"
          type="number"
          value={maxPerMarket}
          onChange={(e) => setMaxPerMarket(e.target.value)}
          placeholder="100"
          disabled={isCreating || isActivating}
        />
      </div>

      <div className="field">
        <label htmlFor="maxExposure">Max total exposure (USDC)</label>
        <input
          id="maxExposure"
          type="number"
          value={maxExposure}
          onChange={(e) => setMaxExposure(e.target.value)}
          placeholder="1000"
          disabled={isCreating || isActivating}
        />
      </div>

      <div className="field">
        <label htmlFor="maxDailyLoss">Max daily loss (USDC)</label>
        <input
          id="maxDailyLoss"
          type="number"
          value={maxDailyLoss}
          onChange={(e) => setMaxDailyLoss(e.target.value)}
          placeholder="50"
          disabled={isCreating || isActivating}
        />
      </div>

      <div className="inline">
        <button
          className="button"
          onClick={handleCreateRelationship}
          disabled={isCreating || isActivating || !selectedLeaderId}
        >
          {isCreating ? "Creating..." : "Create Relationship"}
        </button>
        {relationshipId && (
          <button
            className="button secondary"
            onClick={handleActivateRelationship}
            disabled={isActivating || !sessionKeyAuthorized}
          >
            {isActivating ? "Activating..." : "Activate Relationship"}
          </button>
        )}
      </div>

      {relationshipId && (
        <p className="muted">
          Relationship ID: {relationshipId}
          {!sessionKeyAuthorized && (
            <span className="warning">
              {" "}
              • Session key must be authorized before activation
            </span>
          )}
        </p>
      )}
    </div>
  );
}
