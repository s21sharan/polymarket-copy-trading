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
  const { balance, isLoading: balanceLoading, error: balanceError, refresh } = useUsdcBalance(safeAddress);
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
      <DialogContent className="max-w-md bg-[#141414] border-[#262626] text-[#fafafa] p-4 gap-3 max-h-[90vh] overflow-y-auto">
        <DialogHeader className="gap-1 pr-8">
          <DialogTitle className="text-[#fafafa] font-semibold text-base">Deposit</DialogTitle>
          <p className="text-[#737373] text-xs">Balance</p>
          <p className="text-[#fafafa] text-xl font-semibold tabular-nums -mt-0.5">
            {balanceLoading ? "—" : `$${balance}`}
          </p>
          {balanceError && (
            <p className="text-[#ef4444] text-xs">{balanceError}</p>
          )}
          {!balanceLoading && !balanceError && balance === "0.00" && (
            <p className="text-[#a3a3a3] text-xs">Send USDC on Polygon to the address below.</p>
          )}
        </DialogHeader>

        <div className="flex items-center gap-2 text-xs text-[#737373]">
          <span className="flex items-center gap-1.5 rounded border border-[#262626] bg-[#0a0a0a] px-2 py-1">
            <span className="size-4 rounded-full bg-[#2775CA] flex items-center justify-center text-white text-[10px] font-bold">$</span>
            USDC
          </span>
          <span className="flex items-center gap-1.5 rounded border border-[#262626] bg-[#0a0a0a] px-2 py-1">
            <span className="size-4 rounded-full bg-[#8247E5]" /> Polygon
          </span>
        </div>

        <div className="flex justify-center rounded-lg border border-[#262626] bg-[#0a0a0a] p-3">
          {depositPageUrl ? (
            <QRCodeSVG
              value={depositPageUrl}
              size={120}
              level="M"
              bgColor="transparent"
              fgColor="#fafafa"
              imageSettings={{
                src: "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24'%3E%3Ccircle cx='12' cy='12' r='10' fill='%238247E5'/%3E%3Cpath d='M12 7l4 5-4 5-4-5z' fill='white'/%3E%3C/svg%3E",
                height: 24,
                width: 24,
                excavate: true,
              }}
            />
          ) : (
            <p className="text-[#737373] text-xs py-4">No wallet connected</p>
          )}
        </div>

        <div className="rounded-lg border border-[#262626] overflow-hidden bg-[#0a0a0a]">
          <p className="px-2.5 py-2 font-mono text-[11px] break-all text-[#fafafa] leading-tight">
            {safeAddress || "Not connected"}
          </p>
          <button
            type="button"
            onClick={copyAddress}
            disabled={!safeAddress}
            className="w-full py-2 border-t border-[#262626] text-[var(--lime)] font-medium text-xs hover:bg-[#141414] transition-colors disabled:opacity-50 disabled:pointer-events-none"
          >
            {copied ? "Copied" : "Copy address"}
          </button>
        </div>

        <div className="grid grid-cols-2 gap-2">
          <button
            type="button"
            onClick={payWithCard}
            disabled={!safeAddress || cardLoading}
            className="h-10 rounded-full bg-[var(--lime)] text-[#0a0a0a] font-semibold text-sm hover:bg-[var(--lime-dim)] transition-colors disabled:opacity-50 disabled:pointer-events-none"
          >
            {cardLoading ? "…" : "Buy with card"}
          </button>
          <button
            type="button"
            onClick={refresh}
            disabled={balanceLoading}
            className="h-10 rounded-full border border-[#404040] text-[#fafafa] font-medium text-sm hover:bg-[#262626] transition-colors disabled:opacity-50"
          >
            {balanceLoading ? "…" : "Refresh"}
          </button>
        </div>
        {cardError && <p className="text-[#ef4444] text-xs text-center -mt-1">{cardError}</p>}
      </DialogContent>
    </Dialog>
  );
}
