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
  const { safeAddress } = useWallet();
  const { authorizeSessionKey, checkAuthorization, isAuthorizing, error } =
    useSessionKeyAuthorization();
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
    } catch (err) {
      setAuthError(err instanceof Error ? err.message : "Failed to authorize session key");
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
            <button
              className="button"
              onClick={handleAuthorize}
              disabled={isAuthorizing || isChecking}
            >
              {isAuthorizing ? "Authorizing..." : "Authorize on-chain"}
            </button>
          )}
        </div>
      )}
    </div>
  );
}
