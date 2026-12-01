"use client";

import { useState, useEffect } from "react";
import { useRouter } from "next/navigation";
import { useWallet } from "@/providers/WalletContext";
import { checkWalletExists } from "@/lib/api";

export default function StartPage() {
  const router = useRouter();
  const { connect, magicAvailable, isConnecting, safeAddress, isRestoring, eoaAddress } = useWallet();
  const [emailInput, setEmailInput] = useState("");
  const [isLoading, setIsLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [statusMessage, setStatusMessage] = useState<string | null>(null);
  const [isCheckingAccount, setIsCheckingAccount] = useState(false);

  // Check if user exists after wallet is connected
  useEffect(() => {
    // Wait for restoration to complete
    if (isRestoring) {
      setStatusMessage("Restoring session...");
      return;
    }

    // If no wallet address yet, wait — and drop the "Restoring session" banner,
    // since restoration finished without finding a logged-in user.
    if (!safeAddress || !eoaAddress) {
      setStatusMessage((m) => (m?.startsWith("Restoring session") ? null : m));
      return;
    }

    // Prevent multiple checks
    if (isCheckingAccount) {
      return;
    }

    const checkAccount = async () => {
      setIsCheckingAccount(true);
      setStatusMessage("Checking your account...");

      // Add a small delay to ensure wallet state is fully set
      await new Promise(resolve => setTimeout(resolve, 300));

      try {
        const result = await checkWalletExists(safeAddress);
        if (result.exists) {
          // Existing user - redirect to dashboard
          setStatusMessage("Redirecting to dashboard...");
          setTimeout(() => router.push("/dashboard"), 500);
        } else {
          // New user - redirect to onboarding (skip step 1)
          setStatusMessage("Setting up your account...");
          setTimeout(() => router.push("/onboard?skipEmail=true"), 500);
        }
      } catch (err) {
        console.error("Failed to check wallet existence:", err);
        // If check fails, assume new user and go to onboarding
        setStatusMessage("Setting up your account...");
        setTimeout(() => router.push("/onboard?skipEmail=true"), 500);
      }
    };

    checkAccount();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [safeAddress, eoaAddress, isRestoring, router]);

  const handleEmailSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!emailInput.trim()) return;
    if (!magicAvailable) {
      setError("Magic Link is not configured. Please check your API key.");
      return;
    }

    setIsLoading(true);
    setError(null);
    setStatusMessage(`Sending Magic Link to ${emailInput}...`);

    try {
      // Connect via Magic Link
      await connect(emailInput);
      // After connect completes, safeAddress should be set
      // The useEffect will handle routing after wallet is connected
      // Reset loading state - the useEffect will handle the redirect
      setIsLoading(false);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to connect wallet");
      setStatusMessage(null);
      setIsLoading(false);
    }
  };

  return (
    <main className="min-h-screen bg-[#0a0a0a] dot-pattern flex flex-col justify-center items-center px-4 py-24">
      <div className="max-w-md w-full space-y-8">
        <div className="text-center space-y-4">
          <h1 className="font-display text-[#fafafa] text-4xl font-semibold tracking-tight sm:text-5xl">
            Welcome back
          </h1>
          <p className="text-[#a3a3a3] text-lg">
            Enter your email to continue
          </p>
        </div>

        <div className="bg-[#141414] border border-[#262626] rounded-2xl p-8 space-y-6">
          {!magicAvailable && (
            <div className="p-4 rounded-lg bg-red-500/10 border border-red-500/20 text-red-400 text-sm">
              Magic Link is not configured. Please set NEXT_PUBLIC_MAGIC_API_KEY in your .env.local file.
            </div>
          )}

          {error && (
            <div className="p-4 rounded-lg bg-red-500/10 border border-red-500/20 text-red-400 text-sm">
              {error}
            </div>
          )}

          {statusMessage && !error && (
            <div className="p-4 rounded-lg bg-[var(--lime)]/10 border border-[var(--lime)]/20 text-[var(--lime)] text-sm">
              <div className="flex items-center gap-2">
                {isLoading && (
                  <div className="w-4 h-4 border-2 border-[var(--lime)] border-t-transparent rounded-full animate-spin" />
                )}
                <span>{statusMessage}</span>
              </div>
              {statusMessage.includes("Magic Link") && (
                <div className="mt-2 text-xs text-[var(--lime-dim)]/80">
                  Check your email and click the link to continue. This page will update automatically.
                </div>
              )}
              {statusMessage.includes("Checking") && (
                <div className="mt-2 text-xs text-[var(--lime-dim)]/80">
                  Verifying your account...
                </div>
              )}
              {statusMessage.includes("Redirecting") && (
                <div className="mt-2 text-xs text-[var(--lime-dim)]/80">
                  Taking you to your dashboard...
                </div>
              )}
              {statusMessage.includes("Setting up") && (
                <div className="mt-2 text-xs text-[var(--lime-dim)]/80">
                  Preparing your onboarding flow...
                </div>
              )}
              {statusMessage.includes("Restoring session") && (
                <div className="mt-2 text-xs text-[var(--lime-dim)]/80">
                  Please wait while we restore your session...
                </div>
              )}
            </div>
          )}

          <form onSubmit={handleEmailSubmit} className="space-y-4">
            <div>
              <label htmlFor="email" className="block text-sm font-medium text-[#a3a3a3] mb-2">
                Email
              </label>
              <input
                id="email"
                type="email"
                value={emailInput}
                onChange={(e) => setEmailInput(e.target.value)}
                placeholder="you@example.com"
                required
                disabled={isLoading || isConnecting || !magicAvailable}
                className="w-full h-12 px-4 rounded-lg bg-[#171717] border border-[#404040] text-[#fafafa] placeholder:text-[#737373] focus:outline-none focus:ring-2 focus:ring-[var(--lime)] focus:border-transparent disabled:opacity-50 disabled:cursor-not-allowed"
              />
            </div>
            <button
              type="submit"
              disabled={isLoading || isConnecting || !emailInput.trim() || !magicAvailable}
              className="w-full h-12 px-8 rounded-full bg-[var(--lime)] text-[#0a0a0a] font-semibold text-base hover:bg-[var(--lime-dim)] transition-colors disabled:opacity-50 disabled:cursor-not-allowed"
            >
              {isLoading || isConnecting ? "Connecting..." : "Continue"}
            </button>
          </form>
        </div>
      </div>
    </main>
  );
}
