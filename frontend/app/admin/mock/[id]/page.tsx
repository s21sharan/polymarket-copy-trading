"use client";

import { useEffect, useState, useCallback } from "react";
import { useParams, useRouter } from "next/navigation";
import Link from "next/link";
import {
  getMockAccount,
  updateMockBalance,
  createMockRelationship,
  deleteRelationshipViaMockApi,
  getMockPerformance,
  getAdminLeaders,
  type MockAccountDetail,
  type MockPerformance,
  type Leader,
} from "@/lib/api";

type Tab = "overview" | "performance";

export default function MockAccountDetailPage() {
  const params = useParams();
  const router = useRouter();
  const walletId = params.id as string;

  const [tab, setTab] = useState<Tab>("overview");
  const [account, setAccount] = useState<MockAccountDetail | null>(null);
  const [performance, setPerformance] = useState<MockPerformance | null>(null);
  const [leaders, setLeaders] = useState<Leader[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  // Fund dialog
  const [showFund, setShowFund] = useState(false);
  const [fundAmount, setFundAmount] = useState("");

  // Relationship dialog
  const [showRelDialog, setShowRelDialog] = useState(false);
  const [relLeaderId, setRelLeaderId] = useState("");
  const [relAllocation, setRelAllocation] = useState("5000");
  const [relRefUsdc, setRelRefUsdc] = useState("");
  const [creatingRel, setCreatingRel] = useState(false);
  const [deletingRelId, setDeletingRelId] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const [acct, ldrs] = await Promise.all([
        getMockAccount(walletId),
        getAdminLeaders(),
      ]);
      setAccount(acct);
      setLeaders(ldrs);
    } catch (e: any) {
      setError(e.message || "Failed to load");
    } finally {
      setLoading(false);
    }
  }, [walletId]);

  useEffect(() => {
    refresh();
  }, [refresh]);

  useEffect(() => {
    if (tab === "performance" && !performance) {
      getMockPerformance(walletId)
        .then(setPerformance)
        .catch((e) => setError(e.message));
    }
  }, [tab, performance, walletId]);

  const handleFund = async () => {
    const amount = parseFloat(fundAmount);
    if (isNaN(amount) || amount < 0) return;
    try {
      await updateMockBalance(walletId, amount);
      setShowFund(false);
      setFundAmount("");
      await refresh();
    } catch (e: any) {
      setError(e.message);
    }
  };

  const handleDeleteRelationship = async (relationshipId: string) => {
    if (!account || !confirm("Remove this copy relationship? Orders and positions for this leader will no longer be copied.")) return;
    setDeletingRelId(relationshipId);
    try {
      await deleteRelationshipViaMockApi(relationshipId, account.wallet_address);
      await refresh();
    } catch (e: any) {
      setError(e.message || "Failed to delete relationship");
    } finally {
      setDeletingRelId(null);
    }
  };

  const handleCreateRelationship = async () => {
    if (!relLeaderId) return;
    const allocation = parseFloat(relAllocation);
    if (isNaN(allocation) || allocation <= 0) return;
    setCreatingRel(true);
    try {
      await createMockRelationship(walletId, {
        leader_id: relLeaderId,
        allocation_usdc: allocation,
        leader_reference_usdc: relRefUsdc
          ? parseFloat(relRefUsdc)
          : undefined,
      });
      setShowRelDialog(false);
      setRelLeaderId("");
      setRelAllocation("5000");
      setRelRefUsdc("");
      await refresh();
    } catch (e: any) {
      setError(e.message);
    } finally {
      setCreatingRel(false);
    }
  };

  if (loading) {
    return (
      <main className="max-w-4xl mx-auto py-8 px-4">
        <div className="animate-pulse space-y-6">
          <div className="h-6 w-48 bg-[#262626] rounded" />
          <div className="h-24 bg-[#141414] rounded-xl border border-[#262626]" />
          <div className="h-64 bg-[#141414] rounded-xl border border-[#262626]" />
        </div>
      </main>
    );
  }

  if (!account) {
    return (
      <main className="max-w-4xl mx-auto py-8 px-4">
        <p className="text-[#ef4444]">Account not found</p>
        <Link href="/admin/mock" className="text-[#22c55e] text-sm hover:underline mt-2 inline-block">
          Back to accounts
        </Link>
      </main>
    );
  }

  const pnl = parseFloat(account.usdc_balance) - parseFloat(account.initial_balance);

  return (
    <main className="max-w-4xl mx-auto py-8 px-4">
      {/* Breadcrumb */}
      <div className="mb-6">
        <Link
          href="/admin/mock"
          className="text-[#737373] text-sm hover:text-[#a3a3a3] transition-colors"
        >
          Mock Accounts
        </Link>
        <span className="text-[#525252] mx-2">/</span>
        <span className="text-[#fafafa] text-sm">
          {account.display_name || account.wallet_address}
        </span>
      </div>

      {error && (
        <div className="mb-4 p-3 rounded-lg bg-[#2d1515] border border-[#ef4444]/30 text-[#ef4444] text-sm">
          {error}
          <button onClick={() => setError(null)} className="ml-2 underline">
            dismiss
          </button>
        </div>
      )}

      {/* Header */}
      <div className="rounded-xl border border-[#262626] bg-[#141414] p-5 mb-6">
        <div className="flex items-center justify-between">
          <div>
            <h1 className="text-xl font-bold text-[#fafafa]">
              {account.display_name || "Mock Account"}
            </h1>
            <p className="text-[#525252] text-xs font-mono mt-1">
              {account.wallet_address}
            </p>
          </div>
          <div className="flex gap-2">
            <button
              onClick={() => setShowFund(true)}
              className="h-9 px-4 rounded-lg border border-[#404040] text-[#fafafa] text-sm font-medium hover:bg-[#262626] transition-colors"
            >
              Set Balance
            </button>
            <button
              onClick={() => setShowRelDialog(true)}
              className="h-9 px-4 rounded-lg bg-[#22c55e] text-[#0a0a0a] font-semibold text-sm hover:bg-[#1ea34e] transition-colors"
            >
              Add Relationship
            </button>
          </div>
        </div>
        <div className="grid grid-cols-3 gap-6 mt-5 pt-4 border-t border-[#262626]">
          <div>
            <p className="text-[#737373] text-xs">USDC Balance</p>
            <p className="text-[#fafafa] font-semibold text-lg tabular-nums mt-0.5">
              ${parseFloat(account.usdc_balance).toLocaleString(undefined, { minimumFractionDigits: 2, maximumFractionDigits: 2 })}
            </p>
          </div>
          <div>
            <p className="text-[#737373] text-xs">Initial Balance</p>
            <p className="text-[#a3a3a3] font-medium text-lg tabular-nums mt-0.5">
              ${parseFloat(account.initial_balance).toLocaleString(undefined, { minimumFractionDigits: 2, maximumFractionDigits: 2 })}
            </p>
          </div>
          <div>
            <p className="text-[#737373] text-xs">P&L</p>
            <p
              className={`font-semibold text-lg tabular-nums mt-0.5 ${
                pnl >= 0 ? "text-[#22c55e]" : "text-[#ef4444]"
              }`}
            >
              {pnl >= 0 ? "+" : ""}${pnl.toLocaleString(undefined, { minimumFractionDigits: 2, maximumFractionDigits: 2 })}
            </p>
          </div>
        </div>
      </div>

      {/* Tabs */}
      <div className="flex gap-1 mb-6 border-b border-[#262626]">
        {(["overview", "performance"] as Tab[]).map((t) => (
          <button
            key={t}
            onClick={() => setTab(t)}
            className={`px-4 py-2 text-sm font-medium border-b-2 transition-colors ${
              tab === t
                ? "border-[#22c55e] text-[#fafafa]"
                : "border-transparent text-[#737373] hover:text-[#a3a3a3]"
            }`}
          >
            {t === "overview" ? "Overview" : "Performance"}
          </button>
        ))}
      </div>

      {tab === "overview" && (
        <div className="space-y-6">
          {/* Relationships */}
          <section>
            <h2 className="text-[#fafafa] font-semibold text-base mb-3">
              Relationships
            </h2>
            {account.relationships.length === 0 ? (
              <p className="text-[#737373] text-sm">
                No relationships yet. Click "Add Relationship" above.
              </p>
            ) : (
              <div className="space-y-2">
                {account.relationships.map((rel) => (
                  <div
                    key={rel.id}
                    className="rounded-xl border border-[#262626] bg-[#141414] p-4 flex items-center justify-between"
                  >
                    <div>
                      <p className="text-[#fafafa] text-sm font-medium">
                        {rel.leader_display_name || rel.leader_proxy_addr}
                      </p>
                      <p className="text-[#525252] text-xs font-mono mt-0.5 truncate max-w-[300px]">
                        {rel.leader_proxy_addr}
                      </p>
                    </div>
                    <div className="flex items-center gap-3">
                      <div className="text-right">
                        <span
                          className={`text-xs font-semibold ${
                            rel.status === "ACTIVE"
                              ? "text-[#22c55e]"
                              : "text-[#f59e0b]"
                          }`}
                        >
                          {rel.status}
                        </span>
                        <p className="text-[#a3a3a3] text-xs mt-0.5">
                          ${parseFloat(rel.allocation_usdc).toLocaleString()} allocated
                        </p>
                      </div>
                      <button
                        type="button"
                        onClick={() => handleDeleteRelationship(rel.id)}
                        disabled={deletingRelId === rel.id}
                        className="text-xs text-[#a3a3a3] hover:text-[#ef4444] disabled:opacity-50 px-2 py-1 rounded border border-[#262626] hover:border-[#ef4444] transition-colors"
                      >
                        {deletingRelId === rel.id ? "Removing…" : "Remove"}
                      </button>
                    </div>
                  </div>
                ))}
              </div>
            )}
          </section>

          {/* Positions */}
          <section>
            <h2 className="text-[#fafafa] font-semibold text-base mb-3">
              Positions
            </h2>
            {account.positions.length === 0 ? (
              <p className="text-[#737373] text-sm">No positions yet</p>
            ) : (
              <div className="rounded-xl border border-[#262626] overflow-hidden bg-[#141414]">
                {account.positions.map((pos, i) => (
                  <div
                    key={`${pos.token_id}-${i}`}
                    className="flex items-center justify-between py-3 px-4 border-b border-[#262626] last:border-b-0"
                  >
                    <div className="min-w-0">
                      <p className="text-[#fafafa] text-sm font-mono truncate">
                        {pos.token_id.substring(0, 20)}...
                      </p>
                      <p className="text-[#737373] text-xs mt-0.5">
                        {pos.outcome || "?"} · Market: {pos.market_id || "?"}
                      </p>
                    </div>
                    <p className="text-[#fafafa] font-semibold text-sm tabular-nums">
                      {parseFloat(pos.balance).toFixed(4)}
                    </p>
                  </div>
                ))}
              </div>
            )}
          </section>
        </div>
      )}

      {tab === "performance" && (
        <div>
          {!performance ? (
            <div className="animate-pulse space-y-4">
              {[1, 2, 3].map((i) => (
                <div key={i} className="h-16 bg-[#141414] rounded-xl border border-[#262626]" />
              ))}
            </div>
          ) : (
            <div className="space-y-6">
              {/* Stats */}
              <div className="grid grid-cols-4 gap-4">
                <StatCard label="P&L" value={`$${parseFloat(performance.pnl).toFixed(2)}`} color={parseFloat(performance.pnl) >= 0 ? "green" : "red"} />
                <StatCard label="Total Orders" value={performance.total_orders.toString()} />
                <StatCard label="Filled Orders" value={performance.filled_orders.toString()} />
                <StatCard label="Total Fills" value={performance.total_fills.toString()} />
              </div>

              {/* Recent Fills */}
              <section>
                <h2 className="text-[#fafafa] font-semibold text-base mb-3">
                  Recent Fills
                </h2>
                {performance.recent_fills.length === 0 ? (
                  <p className="text-[#737373] text-sm">No fills yet</p>
                ) : (
                  <div className="rounded-xl border border-[#262626] overflow-hidden bg-[#141414]">
                    {performance.recent_fills.map((fill, i) => (
                      <div
                        key={`${fill.exchange_order_id}-${i}`}
                        className="flex items-center justify-between py-3 px-4 border-b border-[#262626] last:border-b-0"
                      >
                        <div className="min-w-0">
                          <p className="text-[#fafafa] text-sm">
                            <span
                              className={
                                fill.side === "BUY"
                                  ? "text-[#22c55e]"
                                  : "text-[#ef4444]"
                              }
                            >
                              {fill.side}
                            </span>{" "}
                            {parseFloat(fill.filled_size).toFixed(4)} @{" "}
                            ${parseFloat(fill.avg_price).toFixed(4)}
                          </p>
                          <p className="text-[#525252] text-xs mt-0.5 font-mono truncate max-w-[200px]">
                            {fill.exchange_order_id}
                          </p>
                        </div>
                        <div className="text-right">
                          <p className="text-[#a3a3a3] text-xs">
                            Fee: ${parseFloat(fill.fee_paid).toFixed(4)}
                          </p>
                          <p className="text-[#525252] text-xs mt-0.5">
                            {new Date(fill.fill_time).toLocaleString()}
                          </p>
                        </div>
                      </div>
                    ))}
                  </div>
                )}
              </section>
            </div>
          )}
        </div>
      )}

      {/* Fund Dialog */}
      {showFund && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/60">
          <div className="bg-[#1a1a1a] border border-[#262626] rounded-2xl p-6 w-full max-w-sm">
            <h2 className="text-lg font-semibold text-[#fafafa] mb-4">
              Set USDC Balance
            </h2>
            <p className="text-[#737373] text-sm mb-3">
              Current: ${parseFloat(account.usdc_balance).toFixed(2)}
            </p>
            <input
              type="number"
              value={fundAmount}
              onChange={(e) => setFundAmount(e.target.value)}
              placeholder="New balance"
              min="0"
              step="100"
              className="w-full h-10 px-3 rounded-lg bg-[#0a0a0a] border border-[#262626] text-[#fafafa] text-sm placeholder-[#525252] focus:border-[#22c55e] focus:outline-none"
            />
            <div className="flex gap-3 mt-4">
              <button
                onClick={() => setShowFund(false)}
                className="flex-1 h-10 rounded-lg border border-[#404040] text-[#a3a3a3] text-sm font-medium hover:bg-[#262626] transition-colors"
              >
                Cancel
              </button>
              <button
                onClick={handleFund}
                className="flex-1 h-10 rounded-lg bg-[#22c55e] text-[#0a0a0a] font-semibold text-sm hover:bg-[#1ea34e] transition-colors"
              >
                Set Balance
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Relationship Dialog */}
      {showRelDialog && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/60">
          <div className="bg-[#1a1a1a] border border-[#262626] rounded-2xl p-6 w-full max-w-md">
            <h2 className="text-lg font-semibold text-[#fafafa] mb-4">
              Add Copy Relationship
            </h2>
            <div className="space-y-4">
              <div>
                <label className="block text-sm text-[#a3a3a3] mb-1">
                  Leader
                </label>
                <select
                  value={relLeaderId}
                  onChange={(e) => setRelLeaderId(e.target.value)}
                  className="w-full h-10 px-3 rounded-lg bg-[#0a0a0a] border border-[#262626] text-[#fafafa] text-sm focus:border-[#22c55e] focus:outline-none"
                >
                  <option value="">Select a leader...</option>
                  {leaders.map((l) => (
                    <option key={l.id} value={l.id}>
                      {l.display_name || l.leader_proxy_addr}
                    </option>
                  ))}
                </select>
                {!loading && leaders.length === 0 && (
                  <p className="text-xs text-[#a3a3a3] mt-1">
                    No leaders in database. Add leaders (e.g. via chain_watcher or seed data) and ensure the API is connected to the same DB.
                  </p>
                )}
              </div>
              <div>
                <label className="block text-sm text-[#a3a3a3] mb-1">
                  Allocation USDC
                </label>
                <input
                  type="number"
                  value={relAllocation}
                  onChange={(e) => setRelAllocation(e.target.value)}
                  min="1"
                  step="100"
                  className="w-full h-10 px-3 rounded-lg bg-[#0a0a0a] border border-[#262626] text-[#fafafa] text-sm focus:border-[#22c55e] focus:outline-none"
                />
              </div>
              <div>
                <label className="block text-sm text-[#a3a3a3] mb-1">
                  Leader Reference USDC (optional)
                </label>
                <input
                  type="number"
                  value={relRefUsdc}
                  onChange={(e) => setRelRefUsdc(e.target.value)}
                  placeholder="e.g. 100000"
                  min="1"
                  className="w-full h-10 px-3 rounded-lg bg-[#0a0a0a] border border-[#262626] text-[#fafafa] text-sm placeholder-[#525252] focus:border-[#22c55e] focus:outline-none"
                />
              </div>
            </div>
            <div className="flex gap-3 mt-6">
              <button
                onClick={() => setShowRelDialog(false)}
                className="flex-1 h-10 rounded-lg border border-[#404040] text-[#a3a3a3] text-sm font-medium hover:bg-[#262626] transition-colors"
              >
                Cancel
              </button>
              <button
                onClick={handleCreateRelationship}
                disabled={creatingRel || !relLeaderId}
                className="flex-1 h-10 rounded-lg bg-[#22c55e] text-[#0a0a0a] font-semibold text-sm hover:bg-[#1ea34e] transition-colors disabled:opacity-50"
              >
                {creatingRel ? "Creating..." : "Create & Activate"}
              </button>
            </div>
          </div>
        </div>
      )}
    </main>
  );
}

function StatCard({
  label,
  value,
  color,
}: {
  label: string;
  value: string;
  color?: "green" | "red";
}) {
  const colorClass =
    color === "green"
      ? "text-[#22c55e]"
      : color === "red"
      ? "text-[#ef4444]"
      : "text-[#fafafa]";
  return (
    <div className="rounded-xl border border-[#262626] bg-[#141414] p-4">
      <p className="text-[#737373] text-xs">{label}</p>
      <p className={`${colorClass} font-semibold text-lg tabular-nums mt-1`}>
        {value}
      </p>
    </div>
  );
}
