"use client";

import TopNav from "../components/TopNav";
import { useWallet } from "../providers/WalletContext";
import { useTrading } from "../providers/TradingContext";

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
  const { currentStep, isInitializing, isReady, error, initialize } = useTrading();

  const connected = Boolean(eoaAddress);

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

        <div className="card">
          <h2>Relationship status</h2>
          <p className="muted">
            Active copy relationships and leader configurations.
          </p>
          <div className="status-line">
            <span>Leader</span>
            <span className="tag">No active leader</span>
          </div>
          <div className="status-line">
            <span>Allocation</span>
            <span>$0.00</span>
          </div>
          <div className="status-line">
            <span>Max daily loss</span>
            <span>$0.00</span>
          </div>
          <h3>Activate a relationship</h3>
          <div className="field">
            <label htmlFor="leader">Leader address</label>
            <input id="leader" placeholder="0xLeaderWallet" />
          </div>
          <div className="inline">
            <div className="field" style={{ flex: 1 }}>
              <label htmlFor="allocation">Allocation (USDC)</label>
              <input id="allocation" placeholder="250" />
            </div>
            <div className="field" style={{ flex: 1 }}>
              <label htmlFor="slippage">Max slippage (bps)</label>
              <input id="slippage" placeholder="75" />
            </div>
          </div>
          <button className="button">Activate copy</button>
        </div>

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
