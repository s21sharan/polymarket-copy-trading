"use client";

import { useState, useEffect, useCallback } from "react";
import {
  getRelationships,
  activateRelationship,
  pauseRelationship,
  updateRelationship,
  deleteRelationship,
  repairSessionKeyPolicy,
  type RelationshipListItem,
  type UpdateRelationshipRequest,
} from "@/lib/api";
import { useWallet } from "@/providers/WalletContext";
import { useTrading } from "@/providers/TradingContext";
import useFundSessionKey from "@/hooks/useFundSessionKey";

const inputClass =
  "w-full h-10 px-3 rounded-lg bg-[#0a0a0a] border border-[#262626] text-[#fafafa] text-sm placeholder:text-[#737373] focus:outline-none focus:ring-2 focus:ring-[#404040]";
const labelClass = "block text-[#a3a3a3] text-xs font-medium mb-1.5";

export default function RelationshipsList() {
  const { safeAddress } = useWallet();
  const { relayClient } = useTrading();
  const { isFunding, error: fundError, fundSessionKey } = useFundSessionKey(relayClient);
  const [list, setList] = useState<RelationshipListItem[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string>();
  const [actingId, setActingId] = useState<string | null>(null);
  const [editId, setEditId] = useState<string | null>(null);
  const [editForm, setEditForm] = useState<UpdateRelationshipRequest>({});
  const [lastActivateFailedId, setLastActivateFailedId] = useState<string | null>(null);
  const [deleteConfirmId, setDeleteConfirmId] = useState<string | null>(null);
  const [repairingKeyId, setRepairingKeyId] = useState<string | null>(null);
  const [fundRelId, setFundRelId] = useState<string | null>(null);
  const [fundAmount, setFundAmount] = useState<string>("5");

  const fetchList = useCallback(async () => {
    if (!safeAddress) return;
    setLoading(true);
    setError(undefined);
    try {
      const data = await getRelationships(safeAddress);
      setList(data);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to load relationships");
    } finally {
      setLoading(false);
    }
  }, [safeAddress]);

  useEffect(() => {
    fetchList();
  }, [fetchList]);

  const handleActivate = async (relationshipId: string, skipVerification = false) => {
    setActingId(relationshipId);
    setError(undefined);
    setLastActivateFailedId(null);
    try {
      await activateRelationship(relationshipId, skipVerification);
      setError(undefined);
      setLastActivateFailedId(null);
      await fetchList();
    } catch (err) {
      const msg = err instanceof Error ? err.message : "Failed to activate";
      setError(msg);
      if (!skipVerification && (msg.includes("Smart wallet") || msg.includes("reverted") || msg.includes("502"))) {
        setLastActivateFailedId(relationshipId);
      }
    } finally {
      setActingId(null);
    }
  };

  const handlePause = async (relationshipId: string) => {
    setActingId(relationshipId);
    setError(undefined);
    try {
      await pauseRelationship(relationshipId);
      await fetchList();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to pause");
    } finally {
      setActingId(null);
    }
  };

  const handleStartEdit = (rel: RelationshipListItem) => {
    setEditId(rel.id);
    setEditForm({
      allocation_usdc: parseFloat(rel.allocation_usdc),
      max_per_market_usdc: parseFloat(rel.max_per_market_usdc),
      max_total_exposure_usdc: parseFloat(rel.max_total_exposure_usdc),
      max_daily_loss_usdc: parseFloat(rel.max_daily_loss_usdc),
      max_slippage_bps: rel.max_slippage_bps,
    });
  };

  const handleSaveEdit = async () => {
    if (!editId) return;
    setActingId(editId);
    setError(undefined);
    try {
      await updateRelationship(editId, editForm);
      setEditId(null);
      await fetchList();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to update");
    } finally {
      setActingId(null);
    }
  };

  const handleCancelEdit = () => {
    setEditId(null);
    setEditForm({});
  };

  const handleDeleteClick = (relationshipId: string) => {
    setDeleteConfirmId(relationshipId);
  };

  const handleDeleteConfirm = async () => {
    if (!deleteConfirmId || !safeAddress) return;
    setActingId(deleteConfirmId);
    setError(undefined);
    try {
      await deleteRelationship(deleteConfirmId, safeAddress);
      setDeleteConfirmId(null);
      await fetchList();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to delete");
    } finally {
      setActingId(null);
    }
  };

  const handleDeleteCancel = () => {
    setDeleteConfirmId(null);
  };

  const handleRepairSessionKey = async (sessionKeyId: string) => {
    setRepairingKeyId(sessionKeyId);
    setError(undefined);
    try {
      await repairSessionKeyPolicy(sessionKeyId);
      setError(undefined);
      await fetchList();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to repair session key");
    } finally {
      setRepairingKeyId(null);
    }
  };

  const handleFundSessionKey = async (rel: RelationshipListItem) => {
    if (!rel.session_key_id || !rel.session_key_address) return;
    setFundRelId(rel.id);
    setError(undefined);
    try {
      await fundSessionKey({
        sessionKeyId: rel.session_key_id,
        sessionKeyAddress: rel.session_key_address,
        amountUsdc: fundAmount,
      });
      setFundRelId(null);
      await fetchList();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to fund session key");
    } finally {
      setFundRelId(null);
    }
  };

  if (loading) {
    return (
      <div className="rounded-xl border border-[#262626] bg-[#141414] p-6">
        <p className="text-[#737373] text-sm">Loading relationships…</p>
      </div>
    );
  }

  if (error) {
    return (
      <div className="rounded-xl border border-[#262626] bg-[#141414] p-6">
        <p className="text-[#ef4444] text-sm mb-3">{error}</p>
        <div className="flex flex-wrap gap-2">
          <button
            type="button"
            onClick={fetchList}
            className="h-10 px-4 rounded-full border border-[#404040] text-[#fafafa] text-sm font-medium hover:bg-[#262626]"
          >
            Retry
          </button>
          {lastActivateFailedId && (
            <button
              type="button"
              onClick={() => handleActivate(lastActivateFailedId, true)}
              disabled={actingId !== null}
              className="h-10 px-4 rounded-full border border-[#404040] text-[#a3a3a3] text-sm font-medium hover:bg-[#262626] hover:text-[#fafafa] disabled:opacity-50"
            >
              Activate without on-chain verification
            </button>
          )}
        </div>
      </div>
    );
  }

  if (list.length === 0) {
    return (
      <div className="rounded-xl border border-[#262626] bg-[#141414] p-8 text-center">
        <p className="text-[#737373] text-sm">No relationships yet.</p>
        <p className="text-[#525252] text-xs mt-1">Create one in the New tab.</p>
      </div>
    );
  }

  return (
    <div className="space-y-4">
      <div className="rounded-xl border border-[#262626] overflow-hidden bg-[#141414] divide-y divide-[#262626]">
        {list.map((rel) => (
          <div key={rel.id} className="p-4">
            {editId === rel.id ? (
              <div className="space-y-4">
                <div className="grid gap-4 sm:grid-cols-2">
                  <div>
                    <label className={labelClass}>Allocation (USDC)</label>
                    <input
                      type="number"
                      value={editForm.allocation_usdc ?? ""}
                      onChange={(e) =>
                        setEditForm((f) => ({ ...f, allocation_usdc: parseFloat(e.target.value) || undefined }))
                      }
                      className={inputClass}
                    />
                  </div>
                  <div>
                    <label className={labelClass}>Max slippage (bps)</label>
                    <input
                      type="number"
                      value={editForm.max_slippage_bps ?? ""}
                      onChange={(e) =>
                        setEditForm((f) => ({ ...f, max_slippage_bps: parseInt(e.target.value, 10) || undefined }))
                      }
                      className={inputClass}
                    />
                  </div>
                </div>
                <div>
                  <label className={labelClass}>Max per market (USDC)</label>
                  <input
                    type="number"
                    value={editForm.max_per_market_usdc ?? ""}
                    onChange={(e) =>
                      setEditForm((f) => ({
                        ...f,
                        max_per_market_usdc: parseFloat(e.target.value) || undefined,
                      }))
                    }
                    className={inputClass}
                  />
                </div>
                <div>
                  <label className={labelClass}>Max total exposure (USDC)</label>
                  <input
                    type="number"
                    value={editForm.max_total_exposure_usdc ?? ""}
                    onChange={(e) =>
                      setEditForm((f) => ({
                        ...f,
                        max_total_exposure_usdc: parseFloat(e.target.value) || undefined,
                      }))
                    }
                    className={inputClass}
                  />
                </div>
                <div>
                  <label className={labelClass}>Max daily loss (USDC)</label>
                  <input
                    type="number"
                    value={editForm.max_daily_loss_usdc ?? ""}
                    onChange={(e) =>
                      setEditForm((f) => ({
                        ...f,
                        max_daily_loss_usdc: parseFloat(e.target.value) || undefined,
                      }))
                    }
                    className={inputClass}
                  />
                </div>
                <div className="flex gap-2 pt-2">
                  <button
                    type="button"
                    onClick={handleSaveEdit}
                    disabled={actingId === rel.id}
                    className="h-10 px-4 rounded-full bg-[#22c55e] text-[#0a0a0a] font-semibold text-sm hover:bg-[#1ea34e] disabled:opacity-50"
                  >
                    {actingId === rel.id ? "Saving…" : "Save"}
                  </button>
                  <button
                    type="button"
                    onClick={handleCancelEdit}
                    disabled={actingId === rel.id}
                    className="h-10 px-4 rounded-full border border-[#404040] text-[#fafafa] text-sm font-medium hover:bg-[#262626] disabled:opacity-50"
                  >
                    Cancel
                  </button>
                </div>
              </div>
            ) : (
              <>
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="min-w-0">
                    <p className="text-[#fafafa] font-medium text-sm">
                      {rel.leader_display_name || "Leader"}
                    </p>
                    <p className="text-[#737373] text-xs font-mono truncate mt-0.5">
                      {rel.leader_proxy_addr}
                    </p>
                  </div>
                  <span
                    className={
                      rel.status === "ACTIVE"
                        ? "text-[#22c55e] text-xs font-semibold"
                        : "text-[#737373] text-xs"
                    }
                  >
                    {rel.status}
                  </span>
                </div>
                <div className="mt-2 flex flex-wrap gap-x-4 gap-y-1 text-[#a3a3a3] text-xs">
                  <span>Allocation: ${rel.allocation_usdc}</span>
                  <span>Per market: ${rel.max_per_market_usdc}</span>
                  <span>Exposure: ${rel.max_total_exposure_usdc}</span>
                </div>
                <div className="mt-3 flex flex-wrap gap-2">
                  {rel.status === "ACTIVE" ? (
                    <button
                      type="button"
                      onClick={() => handlePause(rel.id)}
                      disabled={actingId !== null}
                      className="h-9 px-3 rounded-full border border-[#404040] text-[#fafafa] text-xs font-medium hover:bg-[#262626] disabled:opacity-50"
                    >
                      {actingId === rel.id ? "Pausing…" : "Pause"}
                    </button>
                  ) : (
                    <button
                      type="button"
                      onClick={() => handleActivate(rel.id)}
                      disabled={actingId !== null}
                      className="h-9 px-3 rounded-full bg-[#22c55e] text-[#0a0a0a] text-xs font-semibold hover:bg-[#1ea34e] disabled:opacity-50"
                    >
                      {actingId === rel.id ? "Activating…" : "Activate"}
                    </button>
                  )}
                  {deleteConfirmId === rel.id ? (
                    <span className="flex items-center gap-1">
                      <button
                        type="button"
                        onClick={handleDeleteConfirm}
                        disabled={actingId !== null}
                        className="h-9 px-3 rounded-full bg-[#dc2626] text-white text-xs font-medium hover:bg-[#b91c1c] disabled:opacity-50"
                      >
                        {actingId === rel.id ? "Deleting…" : "Confirm delete"}
                      </button>
                      <button
                        type="button"
                        onClick={handleDeleteCancel}
                        disabled={actingId !== null}
                        className="h-9 px-3 rounded-full border border-[#404040] text-[#a3a3a3] text-xs font-medium hover:bg-[#262626] hover:text-[#fafafa] disabled:opacity-50"
                      >
                        Cancel
                      </button>
                    </span>
                  ) : (
                    <button
                      type="button"
                      onClick={() => handleDeleteClick(rel.id)}
                      disabled={actingId !== null}
                      className="h-9 px-3 rounded-full border border-[#404040] text-[#ef4444] text-xs font-medium hover:bg-[#262626] hover:text-[#fafafa] disabled:opacity-50"
                    >
                      Delete
                    </button>
                  )}
                  <button
                    type="button"
                    onClick={() => handleStartEdit(rel)}
                    disabled={actingId !== null || deleteConfirmId === rel.id}
                    className="h-9 px-3 rounded-full border border-[#404040] text-[#a3a3a3] text-xs font-medium hover:bg-[#262626] hover:text-[#fafafa] disabled:opacity-50"
                  >
                    Edit
                  </button>
                  {rel.session_key_id && (
                    <button
                      type="button"
                      onClick={() => handleRepairSessionKey(rel.session_key_id!)}
                      disabled={actingId !== null || repairingKeyId !== null}
                      title="Fix 'Policy hash mismatch' by syncing this key's policy from the relationship"
                      className="h-9 px-3 rounded-full border border-[#404040] text-[#f59e0b] text-xs font-medium hover:bg-[#262626] hover:text-[#fbbf24] disabled:opacity-50"
                    >
                      {repairingKeyId === rel.session_key_id ? "Repairing…" : "Repair session key"}
                    </button>
                  )}
                </div>
                {rel.session_key_id && rel.session_key_address && (
                  <div className="mt-3 pt-3 border-t border-[#262626] flex flex-wrap items-center gap-2">
                    <span className="text-[#a3a3a3] text-xs font-medium">Fund session key:</span>
                    <input
                      type="number"
                      min="0"
                      step="0.01"
                      placeholder="5"
                      value={fundAmount}
                      onChange={(e) => setFundAmount(e.target.value)}
                      disabled={isFunding}
                      className="w-24 h-9 px-2 rounded-lg bg-[#0a0a0a] border border-[#262626] text-[#fafafa] text-xs placeholder:text-[#737373] focus:outline-none focus:ring-2 focus:ring-[#404040] disabled:opacity-50"
                    />
                    <span className="text-[#737373] text-xs">USDC</span>
                    <button
                      type="button"
                      onClick={() => handleFundSessionKey(rel)}
                      disabled={isFunding || !relayClient || !fundAmount || parseFloat(fundAmount) <= 0}
                      title="Transfer USDC from your Safe to this session key. Native USDC will be auto-swapped to USDC.e if needed."
                      className="h-9 px-3 rounded-full bg-[#3b82f6] text-white text-xs font-medium hover:bg-[#2563eb] disabled:opacity-50 disabled:pointer-events-none"
                    >
                      {fundRelId === rel.id && isFunding ? "Funding…" : "Fund & approve"}
                    </button>
                    {!relayClient && (
                      <span className="text-[#737373] text-xs">Connect wallet and complete trading setup to fund.</span>
                    )}
                    <span className="text-[#525252] text-xs w-full">Accepts native USDC (auto-swaps to USDC.e if needed).</span>
                  </div>
                )}
              </>
            )}
          </div>
        ))}
      </div>
    </div>
  );
}
