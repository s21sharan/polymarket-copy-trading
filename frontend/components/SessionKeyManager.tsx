"use client";

import { useState, useEffect } from "react";
import useSessionKeyAuthorization from "../hooks/useSessionKeyAuthorization";
import { createSessionKey, type CreateSessionKeyResponse } from "../lib/api";
import { useWallet } from "../providers/WalletContext";

interface SessionKeyManagerProps {
  initialSessionKey?: CreateSessionKeyResponse;
  onSessionKeyCreated?: (sessionKey: CreateSessionKeyResponse) => void;
  onSessionKeyAuthorized?: () => void;
}

export default function SessionKeyManager({
  initialSessionKey,
  onSessionKeyCreated,
  onSessionKeyAuthorized,
}: SessionKeyManagerProps) {
  const { safeAddress, eoaAddress } = useWallet();
  const { 
    authorizeSessionKey, 
    checkAuthorization, 
    enableModule,
    getModuleAddress,
    isAuthorizing, 
    isEnablingModule,
    error 
  } = useSessionKeyAuthorization();
  const [sessionKey, setSessionKey] = useState<CreateSessionKeyResponse | undefined>(
    initialSessionKey
  );
  const [isCreating, setIsCreating] = useState(false);
  const [isChecking, setIsChecking] = useState(false);
  const [isAuthorized, setIsAuthorized] = useState(false);
  const [authError, setAuthError] = useState<string>();

  useEffect(() => {
    if (initialSessionKey) {
      setSessionKey(initialSessionKey);
    }
  }, [initialSessionKey]);

  useEffect(() => {
    if (sessionKey?.public_key) {
      checkAuthStatus();
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [sessionKey?.public_key]);

  const checkAuthStatus = async () => {
    if (!sessionKey?.public_key) return;

    setIsChecking(true);
    try {
      const authorized = await checkAuthorization(sessionKey.public_key);
      setIsAuthorized(authorized);
    } catch (err) {
      console.error("Failed to check authorization:", err);
    } finally {
      setIsChecking(false);
    }
  };

  const handleCreateSessionKey = async () => {
    if (!safeAddress) {
      setAuthError("Wallet not connected");
      return;
    }

    setIsCreating(true);
    setAuthError(undefined);

    try {
      const key = await createSessionKey({
        follower_wallet_address: safeAddress,
        expiry_days: 7,
      });
      setSessionKey(key);
      onSessionKeyCreated?.(key);
    } catch (err) {
      setAuthError(err instanceof Error ? err.message : "Failed to create session key");
    } finally {
      setIsCreating(false);
    }
  };


  const handleAuthorize = async () => {
    if (!sessionKey) {
      setAuthError("No session key to authorize");
      return;
    }

    setAuthError(undefined);

    try {
      // Compute policy hash (should match backend computation)
      // Backend uses SHA-256 of serialized policy JSON
      const policyJson = JSON.stringify({
        max_per_market_usdc: sessionKey.policy.max_per_market_usdc,
        max_total_exposure_usdc: sessionKey.policy.max_total_exposure_usdc,
        max_daily_loss_usdc: sessionKey.policy.max_daily_loss_usdc,
        allowed_operations: sessionKey.policy.allowed_operations,
        expiry_days: sessionKey.policy.expiry_days,
      });

      // Use Web Crypto API to compute SHA-256 hash (must match backend format: 0x + lowercase hex)
      const encoder = new TextEncoder();
      const data = encoder.encode(policyJson);
      const hashBuffer = await crypto.subtle.digest("SHA-256", data);
      const hashArray = Array.from(new Uint8Array(hashBuffer));
      const policyHash = "0x" + hashArray.map((b) => b.toString(16).padStart(2, "0")).join("").toLowerCase();

      const expiryTimestamp = BigInt(
        Math.floor(new Date(sessionKey.valid_until).getTime() / 1000)
      );

      await authorizeSessionKey(sessionKey.public_key, policyHash, expiryTimestamp);
      setIsAuthorized(true);
      onSessionKeyAuthorized?.();
    } catch (err: any) {
      // Check if it's a module not enabled error
      if (err?.message === "MODULE_NOT_ENABLED" || (err?.message && err.message.includes("not enabled"))) {
        // Don't set authError here - we'll show a special UI for this
        setAuthError("MODULE_NOT_ENABLED");
      } else {
        setAuthError(err instanceof Error ? err.message : "Failed to authorize session key");
      }
    }
  };

  return (
    <div className="card">
      <h2>Session Key</h2>
      <p className="muted">
        Create and authorize a session key for offline trading.
      </p>

      {(error || authError) && (
        <p className="error">{error || authError}</p>
      )}

      {!sessionKey ? (
        <button
          className="button"
          onClick={handleCreateSessionKey}
          disabled={isCreating || !safeAddress}
        >
          {isCreating ? "Creating..." : "Create Session Key"}
        </button>
      ) : (
        <div>
          <div className="status-line">
            <span>Session Key Address</span>
            <span className="mono">{sessionKey.public_key}</span>
          </div>
          <div className="status-line">
            <span>Status</span>
            <span>
              {isChecking
                ? "Checking..."
                : isAuthorized
                ? "Authorized"
                : "Not Authorized"}
            </span>
          </div>
          <div className="status-line">
            <span>Valid Until</span>
            <span>{new Date(sessionKey.valid_until).toLocaleString()}</span>
          </div>
          <div className="status-line">
            <span>Max Per Market</span>
            <span>${sessionKey.policy.max_per_market_usdc} USDC</span>
          </div>
          <div className="status-line">
            <span>Max Total Exposure</span>
            <span>${sessionKey.policy.max_total_exposure_usdc} USDC</span>
          </div>
          <div className="status-line">
            <span>Max Daily Loss</span>
            <span>${sessionKey.policy.max_daily_loss_usdc} USDC</span>
          </div>

          {!isAuthorized && (
            <div>
              {authError === "MODULE_NOT_ENABLED" ? (
                <div style={{ 
                  padding: "20px", 
                  background: "#fff3cd", 
                  borderRadius: "8px", 
                  marginBottom: "16px",
                  border: "1px solid #ffc107",
                  color: "#856404"
                }}>
                  <p style={{ margin: "0 0 16px 0", fontWeight: "bold", fontSize: "16px", color: "#856404" }}>
                    ⚠️ Enable SessionKeyModule on Your Safe
                  </p>
                  <p style={{ margin: "0 0 16px 0", fontSize: "14px", lineHeight: "1.6", color: "#856404" }}>
                    Before you can authorize session keys, you need to enable the SessionKeyModule on your Safe wallet. 
                    We can do this automatically with one click!
                  </p>

                  {eoaAddress && (
                    <div style={{ 
                      marginBottom: "16px", 
                      padding: "12px", 
                      background: "#f8f9fa", 
                      borderRadius: "6px",
                      border: "1px solid #dee2e6"
                    }}>
                      <p style={{ margin: "0 0 8px 0", fontSize: "12px", fontWeight: "600", color: "#212529" }}>
                        Your Wallet Address (connect this in Safe UI):
                      </p>
                      <code style={{ 
                        fontSize: "11px", 
                        wordBreak: "break-all",
                        color: "#212529",
                        fontFamily: "monospace"
                      }}>
                        {eoaAddress}
                      </code>
                    </div>
                  )}
                  <div style={{ marginBottom: "16px" }}>
                    <label style={{ 
                      display: "block", 
                      marginBottom: "8px", 
                      fontSize: "13px", 
                      fontWeight: "600",
                      color: "#856404"
                    }}>
                      Module Address:
                    </label>
                    <div style={{ 
                      display: "flex", 
                      gap: "8px",
                      alignItems: "center"
                    }}>
                      <code style={{ 
                        fontSize: "12px", 
                        wordBreak: "break-all",
                        padding: "8px 12px",
                        background: "#fff",
                        border: "1px solid #dee2e6",
                        borderRadius: "4px",
                        flex: "1",
                        fontFamily: "monospace",
                        color: "#212529"
                      }}>
                        {getModuleAddress() || "Not configured"}
                      </code>
                      <button
                        onClick={() => {
                          const address = getModuleAddress();
                          if (address) {
                            navigator.clipboard.writeText(address);
                            alert("Module address copied to clipboard!");
                          }
                        }}
                        style={{
                          padding: "8px 12px",
                          background: "#6c757d",
                          color: "white",
                          border: "none",
                          borderRadius: "4px",
                          cursor: "pointer",
                          fontSize: "12px"
                        }}
                      >
                        Copy
                      </button>
                    </div>
                  </div>

                  <div style={{ display: "flex", gap: "12px", flexWrap: "wrap" }}>
                    <button
                      className="button"
                      onClick={async () => {
                        try {
                          await enableModule();
                          // Module is now enabled, check auth status and try to authorize
                          await checkAuthStatus();
                          if (sessionKey) {
                            await handleAuthorize();
                          }
                        } catch (err) {
                          setAuthError(err instanceof Error ? err.message : "Failed to enable module");
                        }
                      }}
                      disabled={isEnablingModule || isChecking}
                      style={{ 
                        flex: "1", 
                        minWidth: "200px",
                        background: "#007bff",
                        color: "white",
                        border: "none",
                        fontSize: "16px",
                        padding: "12px 24px"
                      }}
                    >
                      {isEnablingModule ? "Enabling Module..." : "Enable Module Automatically"}
                    </button>
                  </div>
                  <p style={{ margin: "12px 0 0 0", fontSize: "12px", color: "#856404", fontStyle: "italic" }}>
                    This will send a transaction from your wallet to enable the module. You'll need to approve it in your Magic Link wallet.
                  </p>
                </div>
              ) : (
                <button
                  className="button"
                  onClick={handleAuthorize}
                  disabled={isAuthorizing || isChecking}
                >
                  {isAuthorizing ? "Authorizing..." : "Authorize on-chain"}
                </button>
              )}
              {authError && authError !== "MODULE_NOT_ENABLED" && (
                <p className="error" style={{ marginTop: "12px" }}>{authError}</p>
              )}
            </div>
          )}
        </div>
      )}
    </div>
  );
}
