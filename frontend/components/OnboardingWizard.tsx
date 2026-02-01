"use client";

import { useRouter } from "next/navigation";
import { useState, useEffect, useRef } from "react";
import useOnboarding from "../hooks/useOnboarding";
import { useWallet } from "../providers/WalletContext";
import useUsdcBalance from "../hooks/useUsdcBalance";
import { QRCodeSVG } from "qrcode.react";

export default function OnboardingWizard() {
  const router = useRouter();
  const { state, handleStep1, handleStep2, handleStep3, handleStep4, updateField, checkModuleStatus, getModuleAddress, enableModule, setStep, clearModuleBlock } = useOnboarding();
  const { eoaAddress, safeAddress, magicAvailable, isConnecting } = useWallet();
  const { balance, isLoading: balanceLoading, refresh } = useUsdcBalance(safeAddress);
  const [emailInput, setEmailInput] = useState("");
  const [copied, setCopied] = useState(false);
  const hasTriggeredStep2 = useRef(false);
  const hasCheckedStep4Module = useRef(false);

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

  // When entering step 4, if module is already enabled, go straight to dashboard
  useEffect(() => {
    if (state.currentStep !== 4) {
      hasCheckedStep4Module.current = false;
      return;
    }
    if (!safeAddress) return;
    if (hasCheckedStep4Module.current) return;
    hasCheckedStep4Module.current = true;
    let cancelled = false;
    (async () => {
      try {
        const isEnabled = await checkModuleStatus();
        if (!cancelled && isEnabled) {
          clearModuleBlock();
          router.push("/dashboard");
        }
      } catch {
        // Keep showing step 4
      } finally {
        if (!cancelled) hasCheckedStep4Module.current = false;
      }
    })();
    return () => { cancelled = true; };
  }, [state.currentStep, safeAddress, checkModuleStatus, clearModuleBlock, router]);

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
        <div className={`wizard-step ${state.currentStep >= 4 ? "active" : ""}`}>
          <span className="wizard-step-number">4</span>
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
            <h2>Fund Your Account</h2>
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
                  onClick={handleStep3}
                  disabled={balanceLoading}
                >
                  Continue
                </button>
              </div>
            </div>
          </div>
        )}

        {state.currentStep === 4 && (
          <div className="wizard-step-content">
            <h2>Enable SessionKeyModule</h2>
            <p className="muted">Enable the module on your Safe wallet, then you'll go to the dashboard</p>
            
            {(state.moduleNotEnabled !== false) ? (
              <div style={{ 
                padding: "20px", 
                background: "#fff3cd", 
                borderRadius: "8px", 
                marginBottom: "20px",
                border: "1px solid #ffc107",
                color: "#856404"
              }}>
                <p style={{ margin: "0 0 16px 0", fontWeight: "bold", fontSize: "16px", color: "#856404" }}>
                  ⚠️ Enable SessionKeyModule on Your Safe
                </p>
                <p style={{ margin: "0 0 16px 0", fontSize: "14px", lineHeight: "1.6", color: "#856404" }}>
                  Before you can start trading, you need to enable the SessionKeyModule on your Safe wallet. 
                  We'll try to enable it automatically, but if that fails due to rate limits or Safe configuration, 
                  you can enable it manually via Safe UI.
                </p>
                {state.error && (
                  <div style={{ 
                    padding: "16px", 
                    background: state.error.includes("SAFE_NOT_DEPLOYED") ? "#f8d7da" : "#fff3cd",
                    borderRadius: "8px", 
                    marginBottom: "20px",
                    border: state.error.includes("SAFE_NOT_DEPLOYED") ? "1px solid #f5c6cb" : "1px solid #ffc107",
                    color: state.error.includes("SAFE_NOT_DEPLOYED") ? "#721c24" : "#856404"
                  }}>
                    <p style={{ margin: "0 0 12px 0", fontSize: "14px", fontWeight: "600" }}>
                      {state.error.includes("SAFE_NOT_DEPLOYED") ? "⚠️ Safe Wallet Not Deployed" : "⚠️ Manual Module Enablement Required"}
                    </p>
                    {state.error.includes("SAFE_NOT_DEPLOYED") ? (
                      <div>
                        <p style={{ margin: "0 0 12px 0", fontSize: "13px" }}>
                          Your Safe wallet needs to be deployed first. Click the button below to go back to Step 2 and complete the account setup.
                        </p>
                        <button
                          onClick={() => {
                            setStep(2);
                          }}
                          style={{
                            padding: "8px 16px",
                            background: "#721c24",
                            color: "white",
                            border: "none",
                            borderRadius: "6px",
                            cursor: "pointer",
                            fontSize: "12px",
                            fontWeight: "600"
                          }}
                        >
                          Go to Step 2: Setup Account
                        </button>
                      </div>
                    ) : state.error.includes("PROGRAMMATIC_ENABLE_FAILED") || state.error.includes("MANUAL_ENABLE_REQUIRED") || state.error.includes("Safe UI") || state.error.includes("app.safe.global") || state.error.includes("GS031") ? (
                      <div>
                        {state.error.includes("PROGRAMMATIC_ENABLE_FAILED") && state.error.includes("npm install") ? (
                          <>
                            <p style={{ margin: "0 0 16px 0", fontSize: "13px", lineHeight: "1.6", fontWeight: "600" }}>
                              ⚠️ Safe SDK Packages Need to be Installed
                            </p>
                            <p style={{ margin: "0 0 16px 0", fontSize: "13px", lineHeight: "1.6" }}>
                              To enable the module programmatically, Safe SDK packages need to be installed:
                            </p>
                            <div style={{ 
                              padding: "12px", 
                              background: "#f8f9fa", 
                              borderRadius: "6px", 
                              marginBottom: "16px",
                              border: "1px solid #dee2e6"
                            }}>
                              <code style={{ 
                                fontSize: "13px", 
                                fontFamily: "monospace",
                                color: "#212529"
                              }}>
                                cd frontend && npm install
                              </code>
                              <button
                                onClick={() => {
                                  navigator.clipboard.writeText("cd frontend && npm install");
                                }}
                                style={{
                                  marginLeft: "8px",
                                  padding: "4px 8px",
                                  background: "#6c757d",
                                  color: "white",
                                  border: "none",
                                  borderRadius: "4px",
                                  cursor: "pointer",
                                  fontSize: "11px"
                                }}
                              >
                                Copy
                              </button>
                            </div>
                            <p style={{ margin: "0 0 16px 0", fontSize: "13px", lineHeight: "1.6" }}>
                              After installing, refresh this page and try again. The module will be enabled automatically.
                            </p>
                          </>
                        ) : (
                          <>
                            <p style={{ margin: "0 0 16px 0", fontSize: "13px", lineHeight: "1.6", fontWeight: "600" }}>
                              ⚠️ Magic Link wallets cannot be directly connected to Safe UI.
                            </p>
                            <p style={{ margin: "0 0 16px 0", fontSize: "13px", lineHeight: "1.6" }}>
                              You have two options to enable the module:
                            </p>
                          </>
                        )}
                        {!(state.error.includes("PROGRAMMATIC_ENABLE_FAILED") && state.error.includes("npm install")) && (
                          <>
                            <div style={{ marginBottom: "20px", padding: "12px", background: "#e7f3ff", borderRadius: "6px", border: "1px solid #b3d9ff" }}>
                              <p style={{ margin: "0 0 8px 0", fontSize: "13px", fontWeight: "600", color: "#004085" }}>
                                OPTION 1: Use Safe Mobile App (Easiest)
                              </p>
                              <ol style={{ margin: "0 0 0 20px", paddingLeft: "0", fontSize: "12px", lineHeight: "1.8", color: "#004085" }}>
                                <li>Download the <strong>Safe mobile app</strong> (iOS/Android)</li>
                                <li>Open the app and select "Import existing Safe"</li>
                                <li>Enter your Safe address: <code style={{ fontSize: "11px" }}>{safeAddress}</code></li>
                                <li>Go to Settings → Modules → Add Module</li>
                                <li>Enter this module address:</li>
                              </ol>
                              <div style={{ 
                                padding: "8px", 
                                background: "#ffffff", 
                                borderRadius: "4px", 
                                margin: "8px 0",
                                border: "1px solid #b3d9ff"
                              }}>
                                <code style={{ 
                                  fontSize: "12px", 
                                  fontFamily: "monospace", 
                                  wordBreak: "break-all",
                                  color: "#004085"
                                }}>
                                  {getModuleAddress()}
                                </code>
                                <button
                                  onClick={() => {
                                    navigator.clipboard.writeText(getModuleAddress());
                                  }}
                                  style={{
                                    marginLeft: "8px",
                                    padding: "2px 6px",
                                    background: "#007bff",
                                    color: "white",
                                    border: "none",
                                    borderRadius: "3px",
                                    cursor: "pointer",
                                    fontSize: "10px"
                                  }}
                                >
                                  Copy
                                </button>
                              </div>
                              <ol start={6} style={{ margin: "8px 0 0 20px", paddingLeft: "0", fontSize: "12px", lineHeight: "1.8", color: "#004085" }}>
                                <li>Confirm the transaction in the app</li>
                                <li>Come back here and click "Check if Module is Enabled"</li>
                              </ol>
                            </div>

                            <div style={{ marginBottom: "16px", padding: "12px", background: "#fff3cd", borderRadius: "6px", border: "1px solid #ffc107" }}>
                              <p style={{ margin: "0 0 8px 0", fontSize: "13px", fontWeight: "600", color: "#856404" }}>
                                OPTION 2: Use Safe Web UI with Different Wallet
                              </p>
                              <p style={{ margin: "0 0 8px 0", fontSize: "12px", lineHeight: "1.6", color: "#856404" }}>
                                If you have MetaMask or another wallet that can connect to Safe UI:
                              </p>
                              <ol style={{ margin: "0 0 0 20px", paddingLeft: "0", fontSize: "12px", lineHeight: "1.8", color: "#856404" }}>
                                <li>Click "Open Safe UI" below</li>
                                <li>Connect with MetaMask or another supported wallet</li>
                                <li>Go to Settings → Modules → Add Module</li>
                                <li>Enter the module address above</li>
                                <li>Confirm the transaction</li>
                              </ol>
                              <div style={{ marginTop: "12px" }}>
                                <a
                                  href={`https://app.safe.global/${safeAddress}/settings/modules`}
                                  target="_blank"
                                  rel="noopener noreferrer"
                                  className="button"
                                  style={{ 
                                    display: "inline-block",
                                    padding: "8px 16px",
                                    background: "#007bff",
                                    color: "white",
                                    border: "none",
                                    borderRadius: "6px",
                                    cursor: "pointer",
                                    fontSize: "13px",
                                    fontWeight: "600",
                                    textDecoration: "none"
                                  }}
                                >
                                  Open Safe UI →
                                </a>
                              </div>
                            </div>
                          </>
                        )}
                      </div>
                    ) : (
                      <p style={{ margin: "0", fontSize: "13px", whiteSpace: "pre-line" }}>
                        {state.error}
                      </p>
                    )}
                  </div>
                )}

                <div style={{ display: "flex", gap: "12px", flexWrap: "wrap" }}>
                  <button
                    className="button"
                    onClick={async () => {
                      try {
                        const enabled = await enableModule();
                        if (enabled) {
                          clearModuleBlock();
                          // Module is enabled, now proceed with step 4 (configure relationship)
                          try {
                            const relationshipId = await handleStep4();
                            if (relationshipId) {
                              router.push("/dashboard");
                            }
                          } catch (err) {
                            // Error will be shown in state.error
                            console.error("Failed to configure relationship:", err);
                          }
                        }
                      } catch (err) {
                        // Error will be shown in state.error
                        console.error("Failed to enable module:", err);
                      }
                    }}
                    disabled={state.isLoading}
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
                    {state.isLoading ? "Enabling Module..." : "Enable Module Automatically"}
                  </button>
                  {(state.error?.includes("PROGRAMMATIC_ENABLE_FAILED") || state.error?.includes("MANUAL_ENABLE_REQUIRED") || state.error?.includes("GS031") || state.error?.includes("Safe UI") || state.error?.includes("app.safe.global")) && (
                    <button
                      className="button"
                      onClick={async () => {
                        try {
                          const isEnabled = await checkModuleStatus();
                          if (isEnabled) {
                            clearModuleBlock();
                            // Module is enabled, now proceed with step 4 (configure relationship)
                            try {
                              const relationshipId = await handleStep4();
                              if (relationshipId) {
                                router.push("/dashboard");
                              }
                            } catch (err) {
                              // Error will be shown in state.error
                              console.error("Failed to configure relationship:", err);
                            }
                          } else {
                            updateField("error", "Module is still not enabled. Please enable it in Safe UI first, then check again.");
                          }
                        } catch (err) {
                          console.error("Failed to check module status:", err);
                        }
                      }}
                      disabled={state.isLoading}
                      style={{ 
                        flex: "1", 
                        minWidth: "200px",
                        background: "#28a745",
                        color: "white",
                        border: "none",
                        fontSize: "16px",
                        padding: "12px 24px"
                      }}
                    >
                      {state.isLoading ? "Checking..." : "Check if Module is Enabled"}
                    </button>
                  )}
                </div>
                <p style={{ margin: "12px 0 0 0", fontSize: "12px", color: "#856404", fontStyle: "italic" }}>
                  {state.error?.includes("PROGRAMMATIC_ENABLE_FAILED") || state.error?.includes("MANUAL_ENABLE_REQUIRED") || state.error?.includes("GS031") || state.error?.includes("Safe UI") || state.error?.includes("app.safe.global")
                    ? state.error?.includes("PROGRAMMATIC_ENABLE_FAILED") && state.error?.includes("npm install")
                      ? "Safe SDK packages need to be installed. Run 'npm install' in the frontend directory, then try again."
                      : "After enabling the module, click 'Check if Module is Enabled' to go to the dashboard."
                    : "This will send a transaction from your wallet to enable the module. You'll need to approve it in your Magic Link wallet."}
                </p>
              </div>
            ) : (
              <div style={{ display: "flex", gap: "12px", flexWrap: "wrap" }}>
                <button
                  className="button"
                  onClick={async () => {
                    try {
                      const relationshipId = await handleStep4();
                      if (relationshipId) {
                        router.push("/dashboard");
                      }
                    } catch (err) {
                      // Error will be shown in state.error
                      console.error("Failed to configure relationship:", err);
                    }
                  }}
                  disabled={state.isLoading}
                  style={{ 
                    flex: "1", 
                    minWidth: "200px",
                    background: "#28a745",
                    color: "white",
                    border: "none",
                    fontSize: "16px",
                    padding: "12px 24px"
                  }}
                >
                  {state.isLoading ? "Configuring..." : "Continue to Configure"}
                </button>
              </div>
            )}
          </div>
        )}
      </div>
    </div>
  );
}
