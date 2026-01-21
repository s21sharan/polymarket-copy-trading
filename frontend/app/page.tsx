"use client";

import { useState } from "react";
import TopNav from "../components/TopNav";
import RelationshipSetup from "../components/RelationshipSetup";
import SessionKeyManager from "../components/SessionKeyManager";
import { useWallet } from "../providers/WalletContext";
import { useTrading } from "../providers/TradingContext";
import { createSessionKey } from "../lib/api";
import type { CreateSessionKeyResponse } from "../lib/api";

const sampleOrders = [
  { id: "pm-10924", market: "Fed rate", side: "BUY", size: "20.0" },
  { id: "pm-10925", market: "BTC > 80k", side: "SELL", size: "12.5" },
];

export default function HomePage() {
  const {
    eoaAddress,
    safeAddress,
    magicAvailable,
    isConnecting,
    connect,
    disconnect,
  } = useWallet();
  const {
    currentStep,
    isInitializing,
    isReady,
    error,
    initialize,
    sessionKeyId,
    sessionKeyAddress,
  } = useTrading();

  const [sessionKeyAuthorized, setSessionKeyAuthorized] = useState(false);
  const [relationshipId, setRelationshipId] = useState<string>();
  const [sessionKey, setSessionKey] = useState<CreateSessionKeyResponse>();

  const connected = Boolean(eoaAddress);

  const handleCreateSessionKeyForRelationship = async (relId: string) => {
    if (!safeAddress) return;
    try {
      const key = await createSessionKey({
        follower_wallet_address: safeAddress,
        relationship_id: relId,
        expiry_days: 7,
      });
      setSessionKey(key);
    } catch (err) {
      console.error("Failed to create session key for relationship:", err);
    }
  };

  const handleSessionKeyCreated = (key: CreateSessionKeyResponse) => {
    setSessionKey(key);
  };

  return (
    <main className="container">
      <header className="header">
        <div className="brand">
          <span className="badge">Magic Safe • Polymarket Builder</span>
          <h1>Copy trader control room</h1>
          <span className="muted">
            Minimal oversight for follower accounts, risk limits, and live orders.
          </span>
        </div>
        <TopNav />
      </header>

      <section className="grid">
        <div className="card">
          <h2>Authentication</h2>
          <p className="muted">
            Sign in with Magic Link to provision the embedded wallet and safe.
          </p>
          <div className="status-line">
            <span>Magic availability</span>
            <span>{magicAvailable ? "Configured" : "Missing API key"}</span>
          </div>
          <div className="status-line">
            <span>EOA</span>
            <span>{eoaAddress ?? "Not connected"}</span>
          </div>
          <div className="status-line">
            <span>Safe</span>
            <span>{safeAddress ?? "Pending"}</span>
          </div>
          <div className="inline">
            {connected ? (
              <button className="button secondary" onClick={disconnect}>
                Disconnect
              </button>
            ) : (
              <button
                className="button"
                onClick={connect}
                disabled={!magicAvailable || isConnecting}
              >
                {isConnecting ? "Connecting..." : "Connect Magic"}
              </button>
            )}
            <button
              className="button secondary"
              onClick={initialize}
              disabled={!connected || isInitializing}
            >
              {isInitializing ? "Initializing..." : "Initialize trading"}
            </button>
          </div>
          <p className="muted">
            Current step: {currentStep}
            {isReady ? " • ready" : ""}
          </p>
          {error ? <p className="muted">{error}</p> : null}
        </div>

        {connected && (
          <>
            <SessionKeyManager
              initialSessionKey={sessionKey}
              onSessionKeyCreated={handleSessionKeyCreated}
              onSessionKeyAuthorized={() => {
                setSessionKeyAuthorized(true);
              }}
            />

            <RelationshipSetup
              sessionKeyId={sessionKey?.session_key_id}
              sessionKeyAuthorized={sessionKeyAuthorized}
              onRelationshipCreated={(id: string) => {
                setRelationshipId(id);
              }}
              onRelationshipActivated={() => {
                console.log("Relationship activated:", relationshipId);
              }}
              onCreateSessionKey={handleCreateSessionKeyForRelationship}
            />
          </>
        )}

        {relationshipId && (
          <div className="card">
            <h2>Relationship Status</h2>
            <p className="muted">Active copy trading relationship.</p>
            <div className="status-line">
              <span>Relationship ID</span>
              <span className="mono">{relationshipId}</span>
            </div>
            <div className="status-line">
              <span>Status</span>
              <span className="tag">Active</span>
            </div>
          </div>
        )}

        <div className="card">
          <h2>Orders</h2>
          <p className="muted">Live orders routed from leader activity.</p>
          {sampleOrders.map((order) => (
            <div className="status-line" key={order.id}>
              <span>{order.market}</span>
              <span>
                {order.side} • {order.size}
              </span>
            </div>
          ))}
          <button className="button secondary">View full ledger</button>
        </div>
      </section>

      <footer className="footer">
        Copy trading is live only when relationship status is active and risk
        thresholds are satisfied.
      </footer>
    </main>
  );
}
