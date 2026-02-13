"use client";

import { useRouter } from "next/navigation";
import { useState, useEffect, useRef } from "react";
import useOnboarding from "../hooks/useOnboarding";
import { useWallet } from "../providers/WalletContext";
import useUsdcBalance from "../hooks/useUsdcBalance";
import { QRCodeSVG } from "qrcode.react";

interface OnboardingWizardProps {
  skipEmailStep?: boolean;
}

export default function OnboardingWizard({ skipEmailStep = false }: OnboardingWizardProps) {
  const router = useRouter();
  const { state, handleStep1, handleStep2, handleStep3Complete, setStep } = useOnboarding();
  const { eoaAddress, safeAddress, magicAvailable, isConnecting } = useWallet();
  const { balance, isLoading: balanceLoading, refresh } = useUsdcBalance(safeAddress);
  const [emailInput, setEmailInput] = useState("");
  const [copied, setCopied] = useState(false);
  const hasTriggeredStep2 = useRef(false);
  const hasInitialized = useRef(false);

  // Skip step 1 if skipEmailStep is true and we haven't initialized yet
  useEffect(() => {
    if (skipEmailStep && !hasInitialized.current && eoaAddress && safeAddress) {
      hasInitialized.current = true;
      // Skip directly to step 2 since wallet is already connected
      setStep(2);
    }
  }, [skipEmailStep, eoaAddress, safeAddress, setStep]);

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

  const copyAddress = async () => {
    if (!safeAddress) return;
    try {
      await navigator.clipboard.writeText(safeAddress);
      setCopied(true);
      setTimeout(() => setCopied(false), 2000);
    } catch (err) {
      console.error("Failed to copy address:", err);
    }
  };

  return (
    <div className="wizard">
      {!skipEmailStep && (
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
            <span className="wizard-step-label">Fund Account</span>
          </div>
        </div>
      )}
      {skipEmailStep && (
        <div className="wizard-progress">
          <div className={`wizard-step ${state.currentStep >= 2 ? "active" : ""}`}>
            <span className="wizard-step-number">1</span>
            <span className="wizard-step-label">Setup Account</span>
          </div>
          <div className={`wizard-step ${state.currentStep >= 3 ? "active" : ""}`}>
            <span className="wizard-step-number">2</span>
            <span className="wizard-step-label">Fund Account</span>
          </div>
        </div>
      )}

      <div className="wizard-content">
        {state.currentStep === 1 && (
          <div className="wizard-step-content">
            <h2 className="font-display">Create Your Account</h2>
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
            <h2 className="font-display">Setting Up Your Trading Account</h2>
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
                <p className="muted" style={{ fontSize: "14px", marginTop: "8px" }}>
                  Your trading account is ready. Continue to fund your wallet.
                </p>
              </>
            )}
            {state.error && <p className="error">{state.error}</p>}
          </div>
        )}

        {state.currentStep === 3 && (
          <div className="wizard-step-content">
            <h2 className="font-display">Fund Your Account</h2>
            <p className="muted">Deposit USDC to your Safe wallet to start trading</p>
            
            <div className="fund-wallet-container">
              <div className="fund-wallet-balance">
                <span className="fund-wallet-balance-label">Current Balance</span>
                <div className="fund-wallet-balance-amount">
                  {balanceLoading ? "..." : `$${balance}`}
                  <span className="fund-wallet-balance-currency">USDC</span>
                </div>
              </div>

              <div className="deposit-selectors">
                <div className="deposit-selector">
                  <label>Supported token</label>
                  <div className="deposit-select">
                    <span className="deposit-select-icon">
                      <svg width="20" height="20" viewBox="0 0 24 24" fill="none">
                        <circle cx="12" cy="12" r="10" fill="#2775CA" />
                        <path d="M12 6v12M8 10h8M8 14h8" stroke="white" strokeWidth="1.5" />
                      </svg>
                    </span>
                    <span>USDC</span>
                  </div>
                </div>
                <div className="deposit-selector">
                  <label>Supported chain</label>
                  <div className="deposit-select">
                    <span className="deposit-select-icon">
                      <svg width="20" height="20" viewBox="0 0 24 24" fill="none">
                        <circle cx="12" cy="12" r="10" fill="#8247E5" />
                        <path d="M12 7l4 5-4 5-4-5z" fill="white" />
                      </svg>
                    </span>
                    <span>Polygon</span>
                  </div>
                </div>
              </div>

              <div className="deposit-qr-container">
                {safeAddress ? (
                  <QRCodeSVG
                    value={safeAddress}
                    size={180}
                    level="M"
                    bgColor="transparent"
                    fgColor="#f5f7fb"
                    imageSettings={{
                      src: "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24'%3E%3Ccircle cx='12' cy='12' r='10' fill='%238247E5'/%3E%3Cpath d='M12 7l4 5-4 5-4-5z' fill='white'/%3E%3C/svg%3E",
                      height: 32,
                      width: 32,
                      excavate: true,
                    }}
                  />
                ) : (
                  <div className="deposit-qr-placeholder">
                    <p className="muted">No wallet connected</p>
                  </div>
                )}
              </div>

              <div className="deposit-address-section">
                <div className="deposit-address-header">
                  <span>Your deposit address</span>
                  <button className="deposit-info-btn" title="Send USDC on Polygon to this address">
                    <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2">
                      <circle cx="12" cy="12" r="10" />
                      <path d="M12 16v-4M12 8h.01" />
                    </svg>
                  </button>
                </div>
                <div className="deposit-address-box">
                  <span className="deposit-address mono">
                    {safeAddress || "Not connected"}
                  </span>
                  <button
                    className="deposit-copy-btn"
                    onClick={copyAddress}
                    disabled={!safeAddress}
                  >
                    {copied ? (
                      <>
                        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2">
                          <path d="M20 6L9 17l-5-5" />
                        </svg>
                        Copied!
                      </>
                    ) : (
                      <>
                        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2">
                          <rect x="9" y="9" width="13" height="13" rx="2" />
                          <path d="M5 15H4a2 2 0 01-2-2V4a2 2 0 012-2h9a2 2 0 012 2v1" />
                        </svg>
                        Copy address
                      </>
                    )}
                  </button>
                </div>
              </div>

              <div className="fund-wallet-info">
                <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2">
                  <circle cx="12" cy="12" r="10" />
                  <path d="M12 16v-4M12 8h.01" />
                </svg>
                <span>Send only <strong>USDC</strong> on <strong>Polygon</strong> network to this address</span>
              </div>

              <div className="fund-wallet-actions">
                <button
                  className="button"
                  onClick={refresh}
                  disabled={balanceLoading}
                  style={{ marginBottom: "12px" }}
                >
                  {balanceLoading ? "Refreshing..." : "Refresh Balance"}
                </button>
                <button
                  className="button"
                  onClick={() => {
                    handleStep3Complete();
                    router.push("/dashboard");
                  }}
                  disabled={balanceLoading}
                >
                  Go to Dashboard
                </button>
              </div>
            </div>
          </div>
        )}

      </div>
    </div>
  );
}
