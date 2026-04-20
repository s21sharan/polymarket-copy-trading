"use client";

import { useState, useEffect } from "react";
import { useWallet } from "../providers/WalletContext";
import {
  createRelationship,
  activateRelationship,
  getLeaders,
  getOrCreateLeaderByAddress,
  getLeaderQuality,
  type Leader,
  type LeaderQualityReport,
} from "../lib/api";
import HighFrequencyWarningDialog from "./HighFrequencyWarningDialog";

interface RelationshipSetupProps {
  /** Required: session key must be created and authorized on-chain before creating a relationship. */
  sessionKeyId: string | null;
  sessionKeyAuthorized: boolean;
  onRelationshipCreated?: (relationshipId: string) => void;
  onRelationshipActivated?: () => void;
}

const inputClass =
  "w-full h-11 px-3 rounded-lg bg-[#0a0a0a] border border-[#262626] text-[#fafafa] text-sm placeholder:text-[#737373] focus:outline-none focus:ring-2 focus:ring-[#404040]";
const labelClass = "block text-[#a3a3a3] text-xs font-medium mb-1.5";

export default function RelationshipSetup({
  sessionKeyId,
  sessionKeyAuthorized,
  onRelationshipCreated,
  onRelationshipActivated,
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
  const [pastedLeaderAddress, setPastedLeaderAddress] = useState("");
  const [isResolvingAddress, setIsResolvingAddress] = useState(false);
  const [hfReport, setHfReport] = useState<LeaderQualityReport | null>(null);
  const [showHfWarning, setShowHfWarning] = useState(false);
  const [pendingLeader, setPendingLeader] = useState<Leader | null>(null);
  const [pendingCreateAfterHfConfirm, setPendingCreateAfterHfConfirm] = useState(false);

  useEffect(() => {
    loadLeaders();
  }, []);

  const loadLeaders = async () => {
    try {
      const leadersList = await getLeaders();
      setLeaders(leadersList);
      if (leadersList.length > 0) setSelectedLeaderId(leadersList[0].id);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to load leaders");
    }
  };

  const doCreateRelationship = async () => {
    if (!safeAddress || !sessionKeyId || !selectedLeaderId) return;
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
        session_key_id: sessionKeyId,
      });
      setRelationshipId(result.relationship_id);
      onRelationshipCreated?.(result.relationship_id);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to create relationship");
    } finally {
      setIsCreating(false);
    }
  };

  const handleCreateRelationship = async () => {
    if (!safeAddress) {
      setError("Wallet not connected");
      return;
    }
    if (!sessionKeyId) {
      setError("Session key is required. Create and authorize a session key first.");
      return;
    }
    if (!selectedLeaderId) {
      setError("Please select a leader");
      return;
    }
    setIsCreating(true);
    setError(undefined);
    try {
      const report = await getLeaderQuality(selectedLeaderId);
      if (report.high_frequency) {
        setHfReport(report);
        setPendingCreateAfterHfConfirm(true);
        setShowHfWarning(true);
        return;
      }
    } catch {
      // If quality check fails (e.g. no deltas yet), proceed without warning
    } finally {
      setIsCreating(false);
    }
    await doCreateRelationship();
  };

  const canCreateRelationship = Boolean(sessionKeyId && sessionKeyAuthorized && selectedLeaderId);

  const acceptLeader = async (leader: Leader) => {
    setSelectedLeaderId(leader.id);
    setPastedLeaderAddress("");
    setPendingLeader(null);
    await loadLeaders();
  };

  const handleUsePastedAddress = async () => {
    const addr = pastedLeaderAddress.trim();
    if (!addr) {
      setError("Enter a leader wallet address");
      return;
    }
    setIsResolvingAddress(true);
    setError(undefined);
    try {
      const leader = await getOrCreateLeaderByAddress(addr);
      // Check leader quality for high-frequency trading
      try {
        const report = await getLeaderQuality(leader.id);
        if (report.high_frequency) {
          setHfReport(report);
          setPendingLeader(leader);
          setShowHfWarning(true);
          return; // Wait for user decision
        }
      } catch {
        // If quality check fails (e.g. no deltas yet), proceed without warning
      }
      await acceptLeader(leader);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to add leader by address");
    } finally {
      setIsResolvingAddress(false);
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
    <section className="rounded-xl border border-[#262626] bg-[#141414] p-5 space-y-5">
      <h2 className="text-[#fafafa] font-semibold text-sm">Relationship</h2>
      <p className="text-[#737373] text-xs">Create and activate a copy relationship with a leader.</p>

      {error && <p className="text-[#ef4444] text-sm">{error}</p>}

      <div>
        <label htmlFor="leader" className={labelClass}>Leader</label>
        <select
          id="leader"
          value={selectedLeaderId}
          onChange={(e) => setSelectedLeaderId(e.target.value)}
          disabled={isCreating || isActivating}
          className={inputClass}
        >
          {leaders.length === 0 ? (
            <option value="">No leaders yet — paste an address below</option>
          ) : (
            leaders.map((leader) => (
              <option key={leader.id} value={leader.id}>
                {leader.display_name || leader.leader_proxy_addr}
              </option>
            ))
          )}
        </select>
      </div>
      <div>
        <label htmlFor="pasteLeader" className={labelClass}>Or paste leader wallet address</label>
        <div className="flex gap-2">
          <input
            id="pasteLeader"
            type="text"
            placeholder="0x..."
            value={pastedLeaderAddress}
            onChange={(e) => setPastedLeaderAddress(e.target.value)}
            disabled={isCreating || isActivating || isResolvingAddress}
            className={inputClass}
          />
          <button
            type="button"
            onClick={handleUsePastedAddress}
            disabled={isCreating || isActivating || isResolvingAddress || !pastedLeaderAddress.trim()}
            className="h-11 px-4 rounded-lg border border-[#404040] text-[#fafafa] text-sm font-medium hover:bg-[#262626] whitespace-nowrap disabled:opacity-50 disabled:pointer-events-none"
          >
            {isResolvingAddress ? "Checking…" : "Check this address"}
          </button>
        </div>
        <p className="text-[#737373] text-xs mt-1">
          Paste any leader wallet/proxy address; it will be added to the list if not already present.
        </p>
      </div>

      <div className="grid gap-4 sm:grid-cols-2">
        <div>
          <label htmlFor="allocation" className={labelClass}>Allocation (USDC)</label>
          <input id="allocation" type="number" placeholder="250" value={allocation} onChange={(e) => setAllocation(e.target.value)} disabled={isCreating || isActivating} className={inputClass} />
        </div>
        <div>
          <label htmlFor="slippage" className={labelClass}>Max slippage (bps)</label>
          <input id="slippage" type="number" placeholder="75" value={maxSlippage} onChange={(e) => setMaxSlippage(e.target.value)} disabled={isCreating || isActivating} className={inputClass} />
        </div>
      </div>

      <div>
        <label htmlFor="maxPerMarket" className={labelClass}>Max per market (USDC)</label>
        <input id="maxPerMarket" type="number" placeholder="100" value={maxPerMarket} onChange={(e) => setMaxPerMarket(e.target.value)} disabled={isCreating || isActivating} className={inputClass} />
      </div>
      <div>
        <label htmlFor="maxExposure" className={labelClass}>Max total exposure (USDC)</label>
        <input id="maxExposure" type="number" placeholder="1000" value={maxExposure} onChange={(e) => setMaxExposure(e.target.value)} disabled={isCreating || isActivating} className={inputClass} />
      </div>
      <div>
        <label htmlFor="maxDailyLoss" className={labelClass}>Max daily loss (USDC)</label>
        <input id="maxDailyLoss" type="number" placeholder="50" value={maxDailyLoss} onChange={(e) => setMaxDailyLoss(e.target.value)} disabled={isCreating || isActivating} className={inputClass} />
      </div>

      {!sessionKeyAuthorized && (
        <p className="text-[#f59e0b] text-xs">Authorize your session key on-chain (step above) before creating the relationship.</p>
      )}
      <div className="flex flex-wrap gap-3 pt-2">
        <button
          type="button"
          onClick={handleCreateRelationship}
          disabled={isCreating || isActivating || !canCreateRelationship}
          className="h-11 px-5 rounded-full bg-[var(--lime)] text-[#0a0a0a] font-semibold text-sm hover:bg-[var(--lime-dim)] transition-colors disabled:opacity-50 disabled:pointer-events-none"
        >
          {isCreating ? "Creating…" : "Create relationship"}
        </button>
        {relationshipId && (
          <button
            type="button"
            onClick={handleActivateRelationship}
            disabled={isActivating || !sessionKeyAuthorized}
            className="h-11 px-5 rounded-full border border-[#404040] text-[#fafafa] font-medium text-sm hover:bg-[#262626] transition-colors disabled:opacity-50 disabled:pointer-events-none"
          >
            {isActivating ? "Activating…" : "Activate"}
          </button>
        )}
      </div>

      {relationshipId && (
        <p className="text-[#737373] text-xs">
          Relationship ID: {relationshipId}
          {!sessionKeyAuthorized && (
            <span className="text-[#f59e0b] ml-1">· Authorize session key before activating</span>
          )}
        </p>
      )}
      {!sessionKeyId && (
        <p className="text-[#737373] text-xs">Create and authorize a session key in the steps above first.</p>
      )}

      {hfReport && (
        <HighFrequencyWarningDialog
          open={showHfWarning}
          report={hfReport}
          onCancel={() => {
            setShowHfWarning(false);
            setPendingLeader(null);
            setHfReport(null);
            setIsResolvingAddress(false);
          }}
          onCopyAnyway={async () => {
            setShowHfWarning(false);
            setHfReport(null);
            if (pendingCreateAfterHfConfirm) {
              setPendingCreateAfterHfConfirm(false);
              await doCreateRelationship();
            } else if (pendingLeader) {
              await acceptLeader(pendingLeader);
              setPendingLeader(null);
            }
            setIsResolvingAddress(false);
          }}
        />
      )}
    </section>
  );
}
