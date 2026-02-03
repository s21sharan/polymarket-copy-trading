"use client";

import { useState, useCallback } from "react";
import { QRCodeSVG } from "qrcode.react";
import { useWallet } from "../providers/WalletContext";
import useUsdcBalance from "../hooks/useUsdcBalance";
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";

function getAppUrl(): string {
  if (typeof window !== "undefined") return window.location.origin;
  return process.env.NEXT_PUBLIC_APP_URL ?? "";
}

interface DepositModalProps {
  isOpen: boolean;
  onClose: () => void;
}

export default function DepositModal({ isOpen, onClose }: DepositModalProps) {
  const { safeAddress } = useWallet();
  const { balance, isLoading: balanceLoading, refresh } = useUsdcBalance(safeAddress);
  const [copied, setCopied] = useState(false);
  const [cardLoading, setCardLoading] = useState(false);
  const [cardError, setCardError] = useState<string | null>(null);

  const appUrl = getAppUrl();
  const depositPageUrl =
    safeAddress && appUrl
      ? `${appUrl}/deposit?address=${encodeURIComponent(safeAddress)}`
      : "";

  const copyAddress = useCallback(async () => {
    if (!safeAddress) return;
    try {
      await navigator.clipboard.writeText(safeAddress);
      setCopied(true);
      setTimeout(() => setCopied(false), 2000);
    } catch (err) {
      console.error("Failed to copy address:", err);
    }
  }, [safeAddress]);

  const payWithCard = useCallback(async () => {
    if (!safeAddress) return;
    setCardError(null);
    setCardLoading(true);
    try {
      const base = typeof window !== "undefined" ? window.location.origin : "";
      const res = await fetch(
        `${base}/api/deposit/moonpay-url?address=${encodeURIComponent(safeAddress)}`
      );
      const data = await res.json();
      if (!res.ok) {
        setCardError(data.error ?? "Could not open card payment.");
        return;
      }
      if (data.url) {
        window.open(data.url, "_blank", "noopener,noreferrer");
      } else {
        setCardError("Invalid response.");
      }
    } catch (e) {
      setCardError("Something went wrong.");
    } finally {
      setCardLoading(false);
    }
  }, [safeAddress]);

  return (
    <Dialog open={isOpen} onOpenChange={(open) => !open && onClose()}>
      <DialogContent className="max-w-md bg-[#141414] border-[#262626] text-[#fafafa]">
        <DialogHeader>
          <DialogTitle className="text-[#fafafa] font-semibold text-lg">Deposit</DialogTitle>
          <p className="text-[#737373] text-sm mt-1">
            Balance: {balanceLoading ? "—" : `$${balance}`}
          </p>
        </DialogHeader>

        <div className="grid grid-cols-2 gap-3 py-2">
          <div>
            <p className="text-[#737373] text-xs mb-1">Token</p>
            <div className="flex items-center gap-2 rounded-lg border border-[#262626] bg-[#0a0a0a] px-3 py-2 text-sm text-[#fafafa]">
              <span className="size-5 rounded-full bg-[#2775CA] flex items-center justify-center text-white text-xs font-bold">$</span>
              USDC
            </div>
          </div>
          <div>
            <p className="text-[#737373] text-xs mb-1">Network</p>
            <div className="flex items-center gap-2 rounded-lg border border-[#262626] bg-[#0a0a0a] px-3 py-2 text-sm text-[#fafafa]">
              <span className="size-5 rounded-full bg-[#8247E5]" />
              Polygon
            </div>
          </div>
        </div>

        <div className="flex justify-center rounded-xl border border-[#262626] bg-[#0a0a0a] p-4">
          {depositPageUrl ? (
            <QRCodeSVG
              value={depositPageUrl}
              size={180}
              level="M"
              bgColor="transparent"
              fgColor="#fafafa"
              imageSettings={{
                src: "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24'%3E%3Ccircle cx='12' cy='12' r='10' fill='%238247E5'/%3E%3Cpath d='M12 7l4 5-4 5-4-5z' fill='white'/%3E%3C/svg%3E",
                height: 32,
                width: 32,
                excavate: true,
              }}
            />
          ) : (
            <p className="text-[#737373] text-sm py-8">No wallet connected</p>
          )}
        </div>
        <p className="text-[#737373] text-xs text-center">
          Scan to open deposit page · Pay with card or send USDC
        </p>

        <div>
          <p className="text-[#a3a3a3] text-xs font-medium mb-2">Deposit address</p>
          <div className="rounded-lg border border-[#262626] overflow-hidden bg-[#0a0a0a]">
            <p className="p-3 font-mono text-xs break-all text-[#fafafa]">
              {safeAddress || "Not connected"}
            </p>
            <button
              type="button"
              onClick={copyAddress}
              disabled={!safeAddress}
              className="w-full py-3 border-t border-[#262626] text-[#22c55e] font-medium text-sm hover:bg-[#141414] transition-colors disabled:opacity-50 disabled:pointer-events-none"
            >
              {copied ? "Copied" : "Copy address"}
            </button>
          </div>
        </div>

        <button
          type="button"
          onClick={payWithCard}
          disabled={!safeAddress || cardLoading}
          className="w-full h-11 rounded-full bg-[#22c55e] text-[#0a0a0a] font-semibold text-sm hover:bg-[#1ea34e] transition-colors disabled:opacity-50 disabled:pointer-events-none"
        >
          {cardLoading ? "Opening…" : "Buy with card"}
        </button>
        {cardError && (
          <p className="text-[#ef4444] text-xs text-center">{cardError}</p>
        )}

        <p className="text-[#737373] text-xs">
          Send only USDC on Polygon to this address.
        </p>

        <button
          type="button"
          onClick={refresh}
          disabled={balanceLoading}
          className="w-full h-11 rounded-full border border-[#404040] text-[#fafafa] font-medium text-sm hover:bg-[#262626] transition-colors disabled:opacity-50"
        >
          {balanceLoading ? "Refreshing…" : "Refresh balance"}
        </button>
      </DialogContent>
    </Dialog>
  );
}
