"use client";

import { useRouter } from "next/navigation";
import { useState, useEffect, useRef } from "react";
import useOnboarding from "../hooks/useOnboarding";
import { useWallet } from "../providers/WalletContext";

export default function OnboardingWizard() {
  const router = useRouter();
  const { state, handleStep1, handleStep2, handleStep3, updateField } = useOnboarding();
  const { eoaAddress, safeAddress, magicAvailable, isConnecting } = useWallet();
  const [emailInput, setEmailInput] = useState("");
  const hasTriggeredStep2 = useRef(false);

  // Auto-proceed to step 2 setup when wallet is connected
  useEffect(() => {
    if (state.currentStep === 1) {
      // Reset flag and email input when going back to step 1
      hasTriggeredStep2.current = false;
      setEmailInput("");
    }

    if (
      state.currentStep === 2 &&
      eoaAddress &&
      safeAddress &&
      !state.isLoading &&
      !state.error &&
      !hasTriggeredStep2.current
    ) {
      // Wallet is ready, automatically proceed with setup
      hasTriggeredStep2.current = true;
      const timer = setTimeout(() => {
        handleStep2();
      }, 500); // Small delay to ensure wallet state is fully set
      return () => clearTimeout(timer);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [state.currentStep, eoaAddress, safeAddress, state.isLoading, state.error]);

  const handleEmailSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!emailInput.trim()) return;
    await handleStep1(emailInput);
  };

  const handleStartTrading = async () => {
    try {
      const relationshipId = await handleStep3();
      if (relationshipId) {
        router.push("/dashboard");
      }
    } catch (err) {
      // Error is handled in state
    }
  };

  return (
    <div className="wizard">
      <div className="wizard-progress">
        <div className={`wizard-step ${state.currentStep >= 1 ? "active" : ""}`}>
          <span className="wizard-step-number">1</span>
          <span className="wizard-step-label">Create Account</span>
        </div>
        <div className={`wizard-step ${state.currentStep >= 2 ? "active" : ""}`}>
          <span className="wizard-step-number">2</span>
          <span className="wizard-step-label">Setup Account</span>
        </div>
        <div className={`wizard-step ${state.currentStep >= 3 ? "active" : ""}`}>
          <span className="wizard-step-number">3</span>
          <span className="wizard-step-label">Configure</span>
        </div>
      </div>

      <div className="wizard-content">
        {state.currentStep === 1 && (
          <div className="wizard-step-content">
            <h2>Create Your Account</h2>
            <p className="muted">Enter your email to get started</p>
            {!magicAvailable && (
              <div className="error" style={{ marginBottom: "16px" }}>
                Magic Link is not configured. Please set NEXT_PUBLIC_MAGIC_API_KEY in your .env.local file.
              </div>
            )}
            {state.error && <p className="error">{state.error}</p>}
            {(state.isLoading || isConnecting) && (
              <div className="loading-info">
                <p className="muted">
                  We've sent a Magic Link to <strong>{emailInput}</strong>. Check your email and click the link to continue.
                </p>
                <p className="muted" style={{ fontSize: "12px", marginTop: "8px" }}>
                  The link will automatically log you in when you click it.
                </p>
                <p className="muted" style={{ fontSize: "12px", marginTop: "4px" }}>
                  This page will update automatically once you've clicked the link.
                </p>
              </div>
            )}
            <form onSubmit={handleEmailSubmit}>
              <div className="field">
                <label htmlFor="email">Email</label>
                <input
                  id="email"
                  type="email"
                  value={emailInput}
                  onChange={(e) => setEmailInput(e.target.value)}
                  placeholder="you@example.com"
                  required
                  disabled={state.isLoading || isConnecting || !magicAvailable}
                />
              </div>
              <button
                type="submit"
                className="button"
                disabled={state.isLoading || isConnecting || !emailInput.trim() || !magicAvailable}
              >
                {state.isLoading || isConnecting ? "Opening Magic Link..." : "Continue"}
              </button>
            </form>
          </div>
        )}

        {state.currentStep === 2 && (
          <div className="wizard-step-content">
            <h2>Setting Up Your Trading Account</h2>
            {!eoaAddress || !safeAddress ? (
              <>
                <p className="muted">Waiting for wallet connection...</p>
                <div className="loading-spinner">Connecting your wallet...</div>
                <p className="muted" style={{ fontSize: "12px", marginTop: "16px" }}>
                  This should only take a few seconds. If it's taking longer, try refreshing the page.
                </p>
              </>
            ) : state.isLoading ? (
              <>
                <p className="muted">Creating your trading account...</p>
                <div className="loading-spinner">Setting up your account...</div>
                <p className="muted" style={{ fontSize: "12px", marginTop: "16px" }}>
                  This may take 10-30 seconds. Please don't close this page.
                </p>
              </>
            ) : (
              <>
                <p className="muted">Account setup complete!</p>
                <div className="loading-spinner">Almost done...</div>
                {/* Debug info - show wallet addresses */}
                <div style={{ 
                  marginTop: "24px", 
                  padding: "16px", 
                  background: "#f5f5f5", 
                  borderRadius: "8px",
                  fontSize: "12px",
                  fontFamily: "monospace"
                }}>
                  <div style={{ marginBottom: "8px", fontWeight: "bold" }}>Wallet Information:</div>
                  <div style={{ marginBottom: "4px" }}>
                    <strong>Your Wallet:</strong> {eoaAddress}
                  </div>
                  <div style={{ marginBottom: "4px" }}>
                    <strong>Safe Address:</strong> {safeAddress}
                  </div>
                  <div style={{ marginTop: "8px", fontSize: "11px", color: "#666" }}>
                    <a 
                      href={`https://polygonscan.com/address/${eoaAddress}`} 
                      target="_blank" 
                      rel="noopener noreferrer"
                      style={{ color: "#0066cc", textDecoration: "underline" }}
                    >
                      View wallet on PolygonScan →
                    </a>
                  </div>
                </div>
              </>
            )}
            {state.error && <p className="error">{state.error}</p>}
          </div>
        )}

        {state.currentStep === 3 && (
          <div className="wizard-step-content">
            <h2>Configure Your Trading</h2>
            <p className="muted">Set your risk limits and choose a trader to follow</p>
            {state.error && <p className="error">{state.error}</p>}

            <div className="field">
              <label htmlFor="leader">Choose a trader to follow</label>
              <select
                id="leader"
                value={state.selectedLeaderId}
                onChange={(e) => updateField("selectedLeaderId", e.target.value)}
                disabled={state.isLoading || state.leaders.length === 0}
              >
                {state.leaders.length === 0 ? (
                  <option value="">Loading traders...</option>
                ) : (
                  state.leaders.map((leader) => (
                    <option key={leader.id} value={leader.id}>
                      {leader.display_name || leader.leader_proxy_addr}
                    </option>
                  ))
                )}
              </select>
            </div>

            <div className="field">
              <label htmlFor="allocation">How much to allocate? (USDC)</label>
              <input
                id="allocation"
                type="number"
                value={state.allocation}
                onChange={(e) => updateField("allocation", e.target.value)}
                placeholder="250"
                disabled={state.isLoading}
              />
            </div>

            <div className="field">
              <label htmlFor="maxPerTrade">Max per trade (USDC)</label>
              <input
                id="maxPerTrade"
                type="number"
                value={state.maxPerTrade}
                onChange={(e) => updateField("maxPerTrade", e.target.value)}
                placeholder="100"
                disabled={state.isLoading}
              />
            </div>

            <div className="field">
              <label htmlFor="maxTotalExposure">Max total exposure (USDC)</label>
              <input
                id="maxTotalExposure"
                type="number"
                value={state.maxTotalExposure}
                onChange={(e) => updateField("maxTotalExposure", e.target.value)}
                placeholder="1000"
                disabled={state.isLoading}
              />
            </div>

            <div className="field">
              <label htmlFor="dailyLossLimit">Daily loss limit (USDC)</label>
              <input
                id="dailyLossLimit"
                type="number"
                value={state.dailyLossLimit}
                onChange={(e) => updateField("dailyLossLimit", e.target.value)}
                placeholder="50"
                disabled={state.isLoading}
              />
            </div>

            <button
              className="button"
              onClick={handleStartTrading}
              disabled={state.isLoading || !state.selectedLeaderId}
            >
              {state.isLoading ? "Starting..." : "Start Trading"}
            </button>
          </div>
        )}
      </div>
    </div>
  );
}
