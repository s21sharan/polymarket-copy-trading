"use client";

import { useState, useEffect, useCallback } from "react";
import useSessionKeyAuthorization from "../hooks/useSessionKeyAuthorization";
import useFundSessionKey from "../hooks/useFundSessionKey";
import { useTrading } from "../providers/TradingContext";
import { type CreateSessionKeyResponse } from "../lib/api";
import { useWallet } from "../providers/WalletContext";

interface SessionKeyManagerProps {
  initialSessionKey?: CreateSessionKeyResponse;
  /** If set and &gt; 0, after authorizing we transfer this much USDC to the session key. */
  allocationUsdc?: string;
  onSessionKeyCreated?: (sessionKey: CreateSessionKeyResponse) => void;
  onSessionKeyAuthorized?: () => void;
}

export default function SessionKeyManager({
  initialSessionKey,
  allocationUsdc,
  onSessionKeyAuthorized,
}: SessionKeyManagerProps) {
  const { safeAddress, eoaAddress } = useWallet();
  const { relayClient } = useTrading();
  const { fundSessionKey, isFunding } = useFundSessionKey(relayClient);
  const {
    authorizeSessionKey,
    checkAuthorization,
    checkModuleEnabled,
    enableModule,
    getModuleAddress,
    isAuthorizing,
    isEnablingModule,
    error,
  } = useSessionKeyAuthorization();
  const [sessionKey, setSessionKey] = useState<CreateSessionKeyResponse | undefined>(initialSessionKey);
  const [isChecking, setIsChecking] = useState(false);
  const [isAuthorized, setIsAuthorized] = useState(false);
  const [moduleEnabled, setModuleEnabled] = useState<boolean | null>(null);
  const [authError, setAuthError] = useState<string>();

  useEffect(() => {
    if (initialSessionKey) setSessionKey(initialSessionKey);
  }, [initialSessionKey]);

  const refreshModuleAndAuthStatus = useCallback(async () => {
    if (!sessionKey?.public_key) return;
    setIsChecking(true);
    try {
      const [enabled, authorized] = await Promise.all([
        checkModuleEnabled(),
        checkAuthorization(sessionKey.public_key),
      ]);
      setModuleEnabled(enabled);
      setIsAuthorized(authorized);
      if (enabled) setAuthError(undefined); // clear MODULE_NOT_ENABLED so we show Authorize button
    } catch (err) {
      console.error("Failed to check module/authorization:", err);
    } finally {
      setIsChecking(false);
    }
  }, [sessionKey?.public_key, checkModuleEnabled, checkAuthorization]);

  useEffect(() => {
    if (sessionKey?.public_key) refreshModuleAndAuthStatus();
  }, [sessionKey?.public_key, refreshModuleAndAuthStatus]);

  const handleAuthorize = async () => {
    if (!sessionKey) {
      setAuthError("No session key to authorize");
      return;
    }
    setAuthError(undefined);
    try {
      const policyJson = JSON.stringify({
        max_per_market_usdc: sessionKey.policy.max_per_market_usdc,
        max_total_exposure_usdc: sessionKey.policy.max_total_exposure_usdc,
        max_daily_loss_usdc: sessionKey.policy.max_daily_loss_usdc,
        allowed_operations: sessionKey.policy.allowed_operations,
        expiry_days: sessionKey.policy.expiry_days,
      });
      const encoder = new TextEncoder();
      const data = encoder.encode(policyJson);
      const hashBuffer = await crypto.subtle.digest("SHA-256", data);
      const hashArray = Array.from(new Uint8Array(hashBuffer));
      const policyHash = "0x" + hashArray.map((b) => b.toString(16).padStart(2, "0")).join("").toLowerCase();
      const expiryTimestamp = BigInt(Math.floor(new Date(sessionKey.valid_until).getTime() / 1000));
      // When UI already shows Authorize (moduleEnabled true), skip the pre-check so flaky RPC doesn't block
      await authorizeSessionKey(sessionKey.public_key, policyHash, expiryTimestamp, {
        skipModuleCheck: moduleEnabled === true,
      });
      // If allocation was set, fund the session key now (transfer USDC + approve exchanges)
      const amount = allocationUsdc?.trim() ? parseFloat(allocationUsdc) : 0;
      if (amount > 0 && relayClient) {
        await fundSessionKey({
          sessionKeyId: sessionKey.session_key_id,
          sessionKeyAddress: sessionKey.public_key,
          amountUsdc: allocationUsdc!.trim(),
        });
      }
      setIsAuthorized(true);
      onSessionKeyAuthorized?.();
    } catch (err: unknown) {
      const msg = err instanceof Error ? err.message : String(err);
      if (msg === "MODULE_NOT_ENABLED" || msg.includes("not enabled")) {
        // Re-check on-chain before flipping UI; RPC can return stale "not enabled"
        const enabled = await checkModuleEnabled();
        if (enabled) {
          setModuleEnabled(true);
          setAuthError("Chain read was inconsistent. Click “Authorize on-chain” again.");
        } else {
          setAuthError("MODULE_NOT_ENABLED");
          setModuleEnabled(false);
        }
      } else {
        setAuthError(err instanceof Error ? err.message : "Failed to authorize session key");
      }
    }
  };

  const handleEnableModule = async () => {
    setAuthError(undefined);
    try {
      await enableModule();
      const enabled = await checkModuleEnabled();
      setModuleEnabled(enabled);
      if (enabled) setAuthError(undefined);
      await refreshModuleAndAuthStatus();
    } catch (err) {
      setAuthError(err instanceof Error ? err.message : "Failed to enable module");
    }
  };

  const btnPrimary =
    "h-11 px-5 rounded-full bg-[var(--lime)] text-[#0a0a0a] font-semibold text-sm hover:bg-[var(--lime-dim)] transition-colors disabled:opacity-50 disabled:pointer-events-none";
  const btnSecondary =
    "h-11 px-5 rounded-full border border-[#404040] text-[#fafafa] font-medium text-sm hover:bg-[#262626] transition-colors disabled:opacity-50 disabled:pointer-events-none";

  return (
    <section className="rounded-xl border border-[#262626] bg-[#141414] p-5 space-y-5">
      <h2 className="text-[#fafafa] font-semibold text-sm">Session key</h2>
      <p className="text-[#737373] text-xs">Authorize a session key for copy trading.</p>

      {(error || authError) && authError !== "MODULE_NOT_ENABLED" && (
        <p className="text-[#ef4444] text-sm">{error || authError}</p>
      )}

      {!sessionKey ? (
        <p className="text-[#737373] text-sm">Create a session key in Step 1 above first.</p>
      ) : (
        <div className="space-y-4">
          <div className="flex justify-between items-start text-sm border-b border-[#262626] pb-3">
            <span className="text-[#737373]">Address</span>
            <span className="text-[#fafafa] font-mono text-xs break-all text-right">{sessionKey.public_key}</span>
          </div>
          <div className="flex justify-between items-center text-sm border-b border-[#262626] pb-3">
            <span className="text-[#737373]">Status</span>
            <span className={isAuthorized ? "text-[var(--lime)] font-medium" : "text-[#a3a3a3]"}>
              {isChecking ? "Checking…" : isAuthorized ? "Authorized" : "Not authorized"}
            </span>
          </div>
          <div className="flex justify-between items-center text-sm border-b border-[#262626] pb-3">
            <span className="text-[#737373]">Valid until</span>
            <span className="text-[#fafafa]">{new Date(sessionKey.valid_until).toLocaleString()}</span>
          </div>
          <div className="flex justify-between items-center text-sm">
            <span className="text-[#737373]">Max per market</span>
            <span className="text-[#fafafa]">${sessionKey.policy.max_per_market_usdc} USDC</span>
          </div>

          {!isAuthorized && (
            <div className="pt-4 space-y-4">
              {moduleEnabled === false || authError === "MODULE_NOT_ENABLED" ? (
                <div className="rounded-lg border border-[#404040] bg-[#1c1c1c] p-4 space-y-4">
                  <p className="text-[#fafafa] font-medium text-sm">Enable SessionKeyModule on your Safe</p>
                  <p className="text-[#a3a3a3] text-xs">
                    Enable the module once, then authorize this session key. If you already enabled it, click the button to refresh.
                  </p>
                  {eoaAddress && (
                    <div className="rounded-lg bg-[#0a0a0a] p-3">
                      <p className="text-[#737373] text-xs mb-1">Your wallet (use in Safe UI)</p>
                      <code className="text-[#fafafa] text-xs font-mono break-all">{eoaAddress}</code>
                    </div>
                  )}
                  <div>
                    <p className="text-[#737373] text-xs mb-1">Module address</p>
                    <div className="flex gap-2 items-center">
                      <code className="flex-1 text-[#fafafa] text-xs font-mono break-all bg-[#0a0a0a] border border-[#262626] rounded-lg px-3 py-2">
                        {getModuleAddress() || "Not configured"}
                      </code>
                      <button
                        type="button"
                        onClick={() => {
                          const addr = getModuleAddress();
                          if (addr) navigator.clipboard.writeText(addr);
                        }}
                        className={btnSecondary}
                      >
                        Copy
                      </button>
                    </div>
                  </div>
                  <div className="flex flex-wrap gap-2">
                    <button
                      type="button"
                      onClick={handleEnableModule}
                      disabled={isEnablingModule || isChecking}
                      className={btnPrimary}
                    >
                      {isEnablingModule ? "Enabling…" : "Enable module"}
                    </button>
                    <button
                      type="button"
                      onClick={refreshModuleAndAuthStatus}
                      disabled={isChecking}
                      className={btnSecondary}
                    >
                      {isChecking ? "Checking…" : "Already enabled? Check again"}
                    </button>
                  </div>
                </div>
              ) : (
                <>
                  {allocationUsdc && parseFloat(allocationUsdc) > 0 && (
                    <>
                      <p className="text-[#a3a3a3] text-xs">
                        Authorizing will also transfer {allocationUsdc} USDC to this session key and approve exchanges.
                      </p>
                      {!relayClient && (
                        <p className="text-[#f59e0b] text-xs">
                          Complete trading setup so we can transfer USDC when you authorize. You can still authorize now (key will have $0 until you create a new key with funding).
                        </p>
                      )}
                    </>
                  )}
                  <button
                    type="button"
                    onClick={handleAuthorize}
                    disabled={isAuthorizing || isFunding || isChecking}
                    className={btnPrimary}
                  >
                    {isAuthorizing ? "Authorizing…" : isFunding ? "Funding…" : "Authorize on-chain"}
                  </button>
                </>
              )}
            </div>
          )}
        </div>
      )}
    </section>
  );
}
