"use client";

import TopNav from "../../components/TopNav";

export default function SettingsPage() {
  return (
    <main className="container">
      <header className="header">
        <div className="brand">
          <span className="badge">Risk constraints</span>
          <h1>Follower settings</h1>
          <span className="muted">
            Configure exposure limits aligned with backend risk controls.
          </span>
        </div>
        <TopNav />
      </header>

      <section className="grid">
        <div className="card">
          <h2>Exposure caps</h2>
          <div className="field">
            <label htmlFor="per-market">Max per market (USDC)</label>
            <input id="per-market" placeholder="100" />
          </div>
          <div className="field">
            <label htmlFor="total-exposure">Max total exposure (USDC)</label>
            <input id="total-exposure" placeholder="1000" />
          </div>
          <div className="field">
            <label htmlFor="daily-loss">Max daily loss (USDC)</label>
            <input id="daily-loss" placeholder="50" />
          </div>
          <div className="field">
            <label htmlFor="min-liquidity">Min liquidity per market (USDC)</label>
            <input id="min-liquidity" placeholder="500" />
          </div>
          <button className="button">Save settings</button>
        </div>

        <div className="card">
          <h2>Automation</h2>
          <p className="muted">
            Pause or resume copy trading without disconnecting your wallet.
          </p>
          <div className="inline">
            <button className="button secondary">Pause relationship</button>
            <button className="button">Resume relationship</button>
          </div>
          <div className="status-line">
            <span>Status</span>
            <span className="tag">Paused</span>
          </div>
        </div>
      </section>
    </main>
  );
}
