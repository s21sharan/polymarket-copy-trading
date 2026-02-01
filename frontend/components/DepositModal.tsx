"use client";

import { useState, useCallback } from "react";
import { QRCodeSVG } from "qrcode.react";
import { useWallet } from "../providers/WalletContext";
import useUsdcBalance from "../hooks/useUsdcBalance";

interface DepositModalProps {
  isOpen: boolean;
  onClose: () => void;
}

export default function DepositModal({ isOpen, onClose }: DepositModalProps) {
  const { safeAddress } = useWallet();
  const { balance, isLoading: balanceLoading, refresh } = useUsdcBalance(safeAddress);
  const [copied, setCopied] = useState(false);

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

  const handleBackdropClick = useCallback(
    (e: React.MouseEvent) => {
      if (e.target === e.currentTarget) {
        onClose();
      }
    },
    [onClose]
  );

  if (!isOpen) return null;

  return (
    <div className="modal-backdrop" onClick={handleBackdropClick}>
      <div className="modal-content deposit-modal">
        <div className="modal-header">
          <button className="modal-back" onClick={onClose} aria-label="Close">
            <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2">
              <path d="M19 12H5M12 19l-7-7 7-7" />
            </svg>
          </button>
          <div className="modal-title">
            <h2>Transfer Crypto</h2>
            <span className="modal-subtitle">
              Balance: ${balanceLoading ? "..." : balance}
            </span>
          </div>
          <button className="modal-close" onClick={onClose} aria-label="Close">
            <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2">
              <path d="M18 6L6 18M6 6l12 12" />
            </svg>
          </button>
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

        <div className="deposit-info">
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2">
            <circle cx="12" cy="12" r="10" />
            <path d="M12 16v-4M12 8h.01" />
          </svg>
          <span>Send only <strong>USDC</strong> on <strong>Polygon</strong> network to this address</span>
        </div>

        <button className="deposit-refresh-btn" onClick={refresh} disabled={balanceLoading}>
          {balanceLoading ? "Refreshing..." : "Refresh Balance"}
        </button>
      </div>
    </div>
  );
}
