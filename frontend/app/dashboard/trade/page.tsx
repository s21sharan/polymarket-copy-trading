"use client";

import { useState, useEffect } from "react";
import { useRouter } from "next/navigation";
import { useWallet } from "@/providers/WalletContext";
import useSessionKeyAuthorization from "@/hooks/useSessionKeyAuthorization";
import useUsdcBalance from "@/hooks/useUsdcBalance";
import { createSessionKey, type CreateSessionKeyResponse } from "@/lib/api";
import RelationshipSetup from "@/components/RelationshipSetup";
import SessionKeyManager from "@/components/SessionKeyManager";
import RelationshipsList from "@/components/RelationshipsList";
import { cn } from "@/lib/utils";

type TradeTab = "new" | "relationships";

const inputClass =
  "w-full h-11 px-3 rounded-lg bg-[#0a0a0a] border border-[#262626] text-[#fafafa] text-sm placeholder:text-[#737373] focus:outline-none focus:ring-2 focus:ring-[#404040]";
const labelClass = "block text-[#a3a3a3] text-xs font-medium mb-1.5";

export default function TradePage() {
  const router = useRouter();
  const { safeAddress } = useWallet();
  const { balance: usdcBalance, isLoading: balanceLoading } = useUsdcBalance(safeAddress);
  const { checkAuthorization } = useSessionKeyAuthorization();
  const [tab, setTab] = useState<TradeTab>("relationships");
  const [sessionKey, setSessionKey] = useState<CreateSessionKeyResponse | null>(null);
  const [isAuthorized, setIsAuthorized] = useState(false);
  const [isCreatingKey, setIsCreatingKey] = useState(false);
  const [createKeyError, setCreateKeyError] = useState<string>();
  const [keyForm, setKeyForm] = useState({
    allocationUsdc: "",
    maxPerMarket: "100",
    maxExposure: "1000",
    maxDailyLoss: "50",
    expiryDays: "7",
  });

  useEffect(() => {
    if (!sessionKey?.public_key) return;
    checkAuthorization(sessionKey.public_key).then(setIsAuthorized);
  }, [sessionKey?.public_key, checkAuthorization]);

  const handleRelationshipCreated = (id: string) => {
    localStorage.setItem("relationshipId", id);
  };

  const handleRelationshipActivated = () => {
    setTab("relationships");
    router.push("/dashboard");
  };

  const handleCreateSessionKey = async () => {
    if (!safeAddress) return;
    setIsCreatingKey(true);
    setCreateKeyError(undefined);
    try {
      const key = await createSessionKey({
        follower_wallet_address: safeAddress,
        max_per_market_usdc: parseFloat(keyForm.maxPerMarket),
        max_total_exposure_usdc: parseFloat(keyForm.maxExposure),
        max_daily_loss_usdc: parseFloat(keyForm.maxDailyLoss),
        expiry_days: parseInt(keyForm.expiryDays, 10),
      });
      setSessionKey(key);
    } catch (err) {
      setCreateKeyError(err instanceof Error ? err.message : "Failed to create session key");
    } finally {
      setIsCreatingKey(false);
    }
  };

  return (
    <div className="space-y-6">
      <div>
        <h1 className="text-[#fafafa] font-semibold text-xl">Trade</h1>
        <p className="text-[#737373] text-sm mt-1">
          Create copy relationships or manage existing ones. Your wallet copies leaders&apos; positions when the system is running.
        </p>
      </div>

      {/* Subtabs */}
      <div className="flex gap-1 p-1 rounded-lg bg-[#141414] border border-[#262626] w-fit">
        <button
          type="button"
          onClick={() => setTab("relationships")}
          className={cn(
            "px-4 py-2 rounded-md text-sm font-medium transition-colors",
            tab === "relationships"
              ? "bg-[#262626] text-[#fafafa]"
              : "text-[#737373] hover:text-[#a3a3a3]"
          )}
        >
          My relationships
        </button>
        <button
          type="button"
          onClick={() => setTab("new")}
          className={cn(
            "px-4 py-2 rounded-md text-sm font-medium transition-colors",
            tab === "new"
              ? "bg-[#262626] text-[#fafafa]"
              : "text-[#737373] hover:text-[#a3a3a3]"
          )}
        >
          New relationship
        </button>
      </div>

      {tab === "relationships" && <RelationshipsList />}

      {tab === "new" && (
        <div className="space-y-8">
          <div className="rounded-lg border border-[#262626] bg-[#141414] p-4">
            <p className="text-[#fafafa] font-medium text-xs mb-2">New relationship flow</p>
            <ol className="text-[#a3a3a3] text-xs space-y-1 list-decimal list-inside">
              <li>Create a session key with risk limits and optional initial allocation (below).</li>
              <li>Authorize the session key on-chain; if you set an allocation, USDC is transferred then.</li>
              <li>Create the relationship with a leader and allocation; then Activate.</li>
            </ol>
            <p className="mt-2 text-[#737373] text-xs">
              Full guide: <code className="text-[#a3a3a3]">docs/TEST_TRADE_FLOW.md</code>
            </p>
          </div>

          {/* Step 1: Create session key (no relationship yet) */}
          <section className="rounded-xl border border-[#262626] bg-[#141414] p-5 space-y-4">
            <h2 className="text-[#fafafa] font-semibold text-sm">Step 1: Create session key</h2>
            <p className="text-[#737373] text-xs">
              Create a session key with risk limits. You will authorize it on-chain in the next step before creating a relationship.
            </p>
            {sessionKey ? (
              <p className="text-[var(--lime)] text-sm">Session key created. Authorize it below (and fund it); then create the relationship.</p>
            ) : (
              <>
                {createKeyError && <p className="text-[#ef4444] text-sm">{createKeyError}</p>}
                <div>
                  <label className={labelClass}>Initial allocation (USDC)</label>
                  <input
                    type="number"
                    min="0"
                    step="0.01"
                    placeholder="0"
                    value={keyForm.allocationUsdc}
                    onChange={(e) => setKeyForm((f) => ({ ...f, allocationUsdc: e.target.value }))}
                    className={inputClass}
                  />
                  <p className="text-[#737373] text-xs mt-1">
                    Amount to transfer to the session key when you authorize. Max: {balanceLoading ? "…" : `$${usdcBalance}`} (wallet balance).
                  </p>
                </div>
                <div className="grid gap-4 sm:grid-cols-2">
                  <div>
                    <label className={labelClass}>Max per market (USDC)</label>
                    <input
                      type="number"
                      value={keyForm.maxPerMarket}
                      onChange={(e) => setKeyForm((f) => ({ ...f, maxPerMarket: e.target.value }))}
                      className={inputClass}
                    />
                  </div>
                  <div>
                    <label className={labelClass}>Max total exposure (USDC)</label>
                    <input
                      type="number"
                      value={keyForm.maxExposure}
                      onChange={(e) => setKeyForm((f) => ({ ...f, maxExposure: e.target.value }))}
                      className={inputClass}
                    />
                  </div>
                </div>
                <div className="grid gap-4 sm:grid-cols-2">
                  <div>
                    <label className={labelClass}>Max daily loss (USDC)</label>
                    <input
                      type="number"
                      value={keyForm.maxDailyLoss}
                      onChange={(e) => setKeyForm((f) => ({ ...f, maxDailyLoss: e.target.value }))}
                      className={inputClass}
                    />
                  </div>
                  <div>
                    <label className={labelClass}>Expiry (days)</label>
                    <input
                      type="number"
                      value={keyForm.expiryDays}
                      onChange={(e) => setKeyForm((f) => ({ ...f, expiryDays: e.target.value }))}
                      className={inputClass}
                    />
                  </div>
                </div>
                <button
                  type="button"
                  onClick={handleCreateSessionKey}
                  disabled={isCreatingKey || !safeAddress}
                  className="h-11 px-5 rounded-full bg-[var(--lime)] text-[#0a0a0a] font-semibold text-sm hover:bg-[var(--lime-dim)] transition-colors disabled:opacity-50 disabled:pointer-events-none"
                >
                  {isCreatingKey ? "Creating…" : "Create session key"}
                </button>
              </>
            )}
          </section>

          {/* Step 2: Authorize session key on-chain (and fund if allocation > 0) */}
          {sessionKey && (
            <section aria-label="Step 2: Authorize session key">
              <SessionKeyManager
                initialSessionKey={sessionKey}
                allocationUsdc={keyForm.allocationUsdc}
                onSessionKeyAuthorized={() => setIsAuthorized(true)}
              />
            </section>
          )}

          {/* Step 3: Create relationship (only after session key is authorized) */}
          <RelationshipSetup
            sessionKeyId={sessionKey?.session_key_id ?? null}
            sessionKeyAuthorized={isAuthorized}
            onRelationshipCreated={handleRelationshipCreated}
            onRelationshipActivated={handleRelationshipActivated}
          />
        </div>
      )}
    </div>
  );
}
