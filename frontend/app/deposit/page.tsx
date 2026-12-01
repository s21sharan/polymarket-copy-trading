"use client";

import { useSearchParams } from "next/navigation";
import { useCallback, useState, Suspense } from "react";

function shortenAddress(addr: string): string {
  if (addr.length < 12) return addr;
  return `${addr.slice(0, 6)}…${addr.slice(-4)}`;
}

function DepositPageContent() {
  const searchParams = useSearchParams();
  const address = searchParams.get("address");
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const payWithCard = useCallback(async () => {
    if (!address) {
      setError("No deposit address in link.");
      return;
    }
    setError(null);
    setLoading(true);
    try {
      const base = typeof window !== "undefined" ? window.location.origin : "";
      const res = await fetch(
        `${base}/api/deposit/moonpay-url?address=${encodeURIComponent(address)}`
      );
      const data = await res.json();
      if (!res.ok) {
        setError(data.error ?? "Could not open card payment.");
        return;
      }
      if (data.url) {
        window.open(data.url, "_blank", "noopener,noreferrer");
      } else {
        setError("Invalid response.");
      }
    } catch (e) {
      setError("Something went wrong.");
    } finally {
      setLoading(false);
    }
  }, [address]);

  if (!address) {
    return (
      <main className="min-h-screen bg-[#0a0a0a] flex flex-col justify-center items-center px-4 py-24">
        <div className="max-w-md w-full text-center space-y-4">
          <h1 className="text-[#fafafa] text-xl font-semibold">Deposit</h1>
          <p className="text-[#737373] text-sm">
            Open this page from the deposit link in the app (scan the QR or use
            the share link).
          </p>
        </div>
      </main>
    );
  }

  return (
    <main className="min-h-screen bg-[#0a0a0a] flex flex-col justify-center items-center px-4 py-24">
      <div className="max-w-md w-full space-y-6">
        <h1 className="text-[#fafafa] text-xl font-semibold text-center">
          Deposit USDC
        </h1>
        <div className="rounded-xl border border-[#262626] bg-[#141414] p-4 space-y-3">
          <div>
            <p className="text-[#737373] text-xs mb-1">Send to</p>
            <p className="font-mono text-sm text-[#fafafa] break-all">
              {address}
            </p>
            <p className="text-[#737373] text-xs mt-1">
              {shortenAddress(address)} · USDC on Polygon
            </p>
          </div>
          <button
            type="button"
            onClick={payWithCard}
            disabled={loading}
            className="w-full h-12 rounded-full bg-[var(--lime)] text-[#0a0a0a] font-semibold text-sm hover:bg-[var(--lime-dim)] transition-colors disabled:opacity-60 disabled:pointer-events-none"
          >
            {loading ? "Opening…" : "Pay with card"}
          </button>
          {error && (
            <p className="text-[#ef4444] text-xs text-center">{error}</p>
          )}
        </div>
        <p className="text-[#737373] text-xs text-center">
          Card payments are powered by MoonPay. Send only USDC on Polygon to this
          address.
        </p>
      </div>
    </main>
  );
}

export default function DepositPage() {
  return (
    <Suspense fallback={null}>
      <DepositPageContent />
    </Suspense>
  );
}
