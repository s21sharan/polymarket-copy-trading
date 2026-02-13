"use client";

import { useEffect, useState, useCallback } from "react";
import Link from "next/link";
import {
  listMockAccounts,
  createMockAccount,
  deleteMockAccount,
  getMockConfig,
  updateMockConfig,
  getAdminLeaders,
  type MockAccountSummary,
  type SimulationConfig,
  type Leader,
} from "@/lib/api";

type Tab = "accounts" | "config";

export default function MockAdminPage() {
  const [tab, setTab] = useState<Tab>("accounts");
  const [accounts, setAccounts] = useState<MockAccountSummary[]>([]);
  const [leaders, setLeaders] = useState<Leader[]>([]);
  const [config, setConfig] = useState<SimulationConfig | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  // Create dialog state
  const [showCreate, setShowCreate] = useState(false);
  const [createName, setCreateName] = useState("");
  const [createUsdc, setCreateUsdc] = useState("10000");
  const [creating, setCreating] = useState(false);

  const refresh = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const [accts, ldrs] = await Promise.all([listMockAccounts(), getAdminLeaders()]);
      setAccounts(accts);
      setLeaders(ldrs);
    } catch (e: any) {
      setError(e.message || "Failed to load");
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    refresh();
  }, [refresh]);

  useEffect(() => {
    if (tab === "config" && !config) {
      getMockConfig()
        .then(setConfig)
        .catch((e) => setError(e.message));
    }
  }, [tab, config]);

  const handleCreate = async () => {
    const usdc = parseFloat(createUsdc);
    if (isNaN(usdc) || usdc < 0) return;
    setCreating(true);
    try {
      await createMockAccount({
        display_name: createName || undefined,
        initial_usdc: usdc,
      });
      setShowCreate(false);
      setCreateName("");
      setCreateUsdc("10000");
      await refresh();
    } catch (e: any) {
      setError(e.message);
    } finally {
      setCreating(false);
    }
  };

  const handleDelete = async (walletId: string) => {
    if (!confirm("Delete this mock account? This cannot be undone.")) return;
    try {
      await deleteMockAccount(walletId);
      await refresh();
    } catch (e: any) {
      setError(e.message);
    }
  };

  const handleSaveConfig = async () => {
    if (!config) return;
    try {
      const updated = await updateMockConfig(config);
      setConfig(updated);
      setError(null);
    } catch (e: any) {
      setError(e.message);
    }
  };

  return (
    <main className="max-w-4xl mx-auto py-8 px-4">
      <div className="mb-8">
        <h1 className="text-2xl font-bold text-[#fafafa]">Mock Trading Admin</h1>
        <p className="text-[#737373] text-sm mt-1">
          Create and manage mock copy trading accounts for testing
        </p>
      </div>

      {error && (
        <div className="mb-4 p-3 rounded-lg bg-[#2d1515] border border-[#ef4444]/30 text-[#ef4444] text-sm">
          {error}
          <button onClick={() => setError(null)} className="ml-2 underline">
            dismiss
          </button>
        </div>
      )}

      {/* Tabs */}
      <div className="flex gap-1 mb-6 border-b border-[#262626]">
        {(["accounts", "config"] as Tab[]).map((t) => (
          <button
            key={t}
            onClick={() => setTab(t)}
            className={`px-4 py-2 text-sm font-medium border-b-2 transition-colors ${
              tab === t
                ? "border-[#22c55e] text-[#fafafa]"
                : "border-transparent text-[#737373] hover:text-[#a3a3a3]"
            }`}
          >
            {t === "accounts" ? "Accounts" : "Simulation Config"}
          </button>
        ))}
      </div>

      {/* Accounts Tab */}
      {tab === "accounts" && (
        <div>
          <div className="flex items-center justify-between mb-4">
            <p className="text-[#a3a3a3] text-sm">
              {accounts.length} mock account{accounts.length !== 1 ? "s" : ""}
            </p>
            <button
              onClick={() => setShowCreate(true)}
              className="h-9 px-4 rounded-lg bg-[#22c55e] text-[#0a0a0a] font-semibold text-sm hover:bg-[#1ea34e] transition-colors"
            >
              Create Account
            </button>
          </div>

          {loading ? (
            <div className="space-y-3">
              {[1, 2, 3].map((i) => (
                <div
                  key={i}
                  className="h-20 bg-[#141414] rounded-xl border border-[#262626] animate-pulse"
                />
              ))}
            </div>
          ) : accounts.length === 0 ? (
            <div className="text-center py-12 text-[#737373]">
              <p className="text-base mb-2">No mock accounts</p>
              <p className="text-sm">
                Create one to start testing copy trading without real funds.
              </p>
            </div>
          ) : (
            <div className="space-y-3">
              {accounts.map((acct) => (
                <Link
                  key={acct.wallet_id}
                  href={`/admin/mock/${acct.wallet_id}`}
                  className="block rounded-xl border border-[#262626] bg-[#141414] p-4 hover:border-[#404040] transition-colors"
                >
                  <div className="flex items-center justify-between">
                    <div>
                      <p className="text-[#fafafa] font-medium text-sm">
                        {acct.display_name || acct.wallet_address}
                      </p>
                      <p className="text-[#737373] text-xs mt-1">
                        {acct.relationship_count} relationship{acct.relationship_count !== 1 ? "s" : ""} ·{" "}
                        {acct.position_count} position{acct.position_count !== 1 ? "s" : ""}
                      </p>
                    </div>
                    <div className="text-right">
                      <p className="text-[#fafafa] font-semibold text-sm tabular-nums">
                        ${parseFloat(acct.usdc_balance).toLocaleString(undefined, { minimumFractionDigits: 2, maximumFractionDigits: 2 })}
                      </p>
                      <p className="text-[#737373] text-xs mt-0.5">USDC</p>
                    </div>
                  </div>
                  <div className="flex items-center justify-between mt-3">
                    <p className="text-[#525252] text-xs font-mono truncate max-w-[200px]">
                      {acct.wallet_address}
                    </p>
                    <button
                      onClick={(e) => {
                        e.preventDefault();
                        e.stopPropagation();
                        handleDelete(acct.wallet_id);
                      }}
                      className="text-[#ef4444] text-xs hover:underline"
                    >
                      Delete
                    </button>
                  </div>
                </Link>
              ))}
            </div>
          )}

          {/* Create Dialog */}
          {showCreate && (
            <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/60">
              <div className="bg-[#1a1a1a] border border-[#262626] rounded-2xl p-6 w-full max-w-md">
                <h2 className="text-lg font-semibold text-[#fafafa] mb-4">
                  Create Mock Account
                </h2>
                <div className="space-y-4">
                  <div>
                    <label className="block text-sm text-[#a3a3a3] mb-1">
                      Display Name (optional)
                    </label>
                    <input
                      type="text"
                      value={createName}
                      onChange={(e) => setCreateName(e.target.value)}
                      placeholder="e.g. Test Bot A"
                      className="w-full h-10 px-3 rounded-lg bg-[#0a0a0a] border border-[#262626] text-[#fafafa] text-sm placeholder-[#525252] focus:border-[#22c55e] focus:outline-none"
                    />
                  </div>
                  <div>
                    <label className="block text-sm text-[#a3a3a3] mb-1">
                      Initial USDC Balance
                    </label>
                    <input
                      type="number"
                      value={createUsdc}
                      onChange={(e) => setCreateUsdc(e.target.value)}
                      placeholder="10000"
                      min="0"
                      step="100"
                      className="w-full h-10 px-3 rounded-lg bg-[#0a0a0a] border border-[#262626] text-[#fafafa] text-sm placeholder-[#525252] focus:border-[#22c55e] focus:outline-none"
                    />
                  </div>
                </div>
                <div className="flex gap-3 mt-6">
                  <button
                    onClick={() => setShowCreate(false)}
                    className="flex-1 h-10 rounded-lg border border-[#404040] text-[#a3a3a3] text-sm font-medium hover:bg-[#262626] transition-colors"
                  >
                    Cancel
                  </button>
                  <button
                    onClick={handleCreate}
                    disabled={creating}
                    className="flex-1 h-10 rounded-lg bg-[#22c55e] text-[#0a0a0a] font-semibold text-sm hover:bg-[#1ea34e] transition-colors disabled:opacity-50"
                  >
                    {creating ? "Creating..." : "Create"}
                  </button>
                </div>
              </div>
            </div>
          )}
        </div>
      )}

      {/* Config Tab */}
      {tab === "config" && (
        <div>
          {!config ? (
            <div className="animate-pulse space-y-4">
              {[1, 2, 3, 4].map((i) => (
                <div key={i} className="h-12 bg-[#141414] rounded-lg" />
              ))}
            </div>
          ) : (
            <div className="space-y-6">
              <div className="rounded-xl border border-[#262626] bg-[#141414] p-5">
                <h3 className="text-[#fafafa] font-semibold text-sm mb-4">
                  Slippage & Market Impact
                </h3>
                <div className="grid grid-cols-2 gap-4">
                  <ConfigField
                    label="Base Slippage (bps)"
                    value={config.base_slippage_bps}
                    onChange={(v) =>
                      setConfig({ ...config, base_slippage_bps: v })
                    }
                  />
                  <ConfigField
                    label="Impact per $1000 (bps)"
                    value={config.impact_per_1000_usdc_bps}
                    onChange={(v) =>
                      setConfig({ ...config, impact_per_1000_usdc_bps: v })
                    }
                  />
                  <ConfigField
                    label="Liquidity Depth (USDC)"
                    value={parseFloat(config.liquidity_depth_usdc)}
                    onChange={(v) =>
                      setConfig({
                        ...config,
                        liquidity_depth_usdc: v.toString(),
                      })
                    }
                  />
                  <ConfigField
                    label="Fee Rate (bps)"
                    value={config.fee_rate_bps}
                    onChange={(v) => setConfig({ ...config, fee_rate_bps: v })}
                  />
                </div>
              </div>

              <div className="rounded-xl border border-[#262626] bg-[#141414] p-5">
                <h3 className="text-[#fafafa] font-semibold text-sm mb-4">
                  Fill Timing
                </h3>
                <div className="grid grid-cols-2 gap-4">
                  <ConfigField
                    label="Min Delay (ms)"
                    value={config.min_fill_delay_ms}
                    onChange={(v) =>
                      setConfig({ ...config, min_fill_delay_ms: v })
                    }
                  />
                  <ConfigField
                    label="Max Delay (ms)"
                    value={config.max_fill_delay_ms}
                    onChange={(v) =>
                      setConfig({ ...config, max_fill_delay_ms: v })
                    }
                  />
                  <ConfigField
                    label="Min Chunks"
                    value={config.min_chunks}
                    onChange={(v) => setConfig({ ...config, min_chunks: v })}
                  />
                  <ConfigField
                    label="Max Chunks"
                    value={config.max_chunks}
                    onChange={(v) => setConfig({ ...config, max_chunks: v })}
                  />
                </div>
              </div>

              <button
                onClick={handleSaveConfig}
                className="h-10 px-6 rounded-lg bg-[#22c55e] text-[#0a0a0a] font-semibold text-sm hover:bg-[#1ea34e] transition-colors"
              >
                Save Config
              </button>
            </div>
          )}
        </div>
      )}
    </main>
  );
}

function ConfigField({
  label,
  value,
  onChange,
}: {
  label: string;
  value: number;
  onChange: (v: number) => void;
}) {
  return (
    <div>
      <label className="block text-xs text-[#737373] mb-1">{label}</label>
      <input
        type="number"
        value={value}
        onChange={(e) => onChange(parseFloat(e.target.value) || 0)}
        className="w-full h-9 px-3 rounded-lg bg-[#0a0a0a] border border-[#262626] text-[#fafafa] text-sm tabular-nums focus:border-[#22c55e] focus:outline-none"
      />
    </div>
  );
}
