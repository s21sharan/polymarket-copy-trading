"use client";

import { useState, useCallback } from "react";
import { QRCodeSVG } from "qrcode.react";
import { useWallet } from "@/providers/WalletContext";
import useUsdcBalance from "@/hooks/useUsdcBalance";

function StatCard({ title, sub }: { title: string; sub: string }) {
  return (
    <div className="tc" style={{ padding: "24px" }}>
      <div
        className="serif tabular"
        style={{ fontSize: 42, color: "var(--lime)", lineHeight: 1 }}
      >
        {title}
      </div>
      <div
        className="mono"
        style={{
          fontSize: 11,
          color: "#9AA09A",
          marginTop: 10,
          letterSpacing: ".1em",
        }}
      >
        {sub}
      </div>
    </div>
  );
}

export default function DepositPage() {
  const { safeAddress } = useWallet();
  const { balance, isLoading: balanceLoading } = useUsdcBalance(safeAddress);
  const [method, setMethod] = useState<"card" | "wallet">("wallet");
  const [amt, setAmt] = useState("500");
  const [cardLoading, setCardLoading] = useState(false);
  const [cardError, setCardError] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);

  const payWithCard = useCallback(async () => {
    if (!safeAddress) return;
    setCardError(null);
    setCardLoading(true);
    try {
      const base =
        typeof window !== "undefined" ? window.location.origin : "";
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
    } catch {
      setCardError("Something went wrong.");
    } finally {
      setCardLoading(false);
    }
  }, [safeAddress]);

  const copyAddress = useCallback(async () => {
    if (!safeAddress) return;
    try {
      await navigator.clipboard.writeText(safeAddress);
      setCopied(true);
      setTimeout(() => setCopied(false), 2000);
    } catch {
      // ignore
    }
  }, [safeAddress]);

  return (
    <div style={{ maxWidth: 1080, margin: "0 auto" }}>
      <div className="app-frame" style={{ padding: "48px 40px" }}>
        {/* Header */}
        <div
          className="mono"
          style={{
            fontSize: 11,
            color: "var(--lime-dim)",
            letterSpacing: ".22em",
          }}
        >
          [ DEPOSIT &middot; USDC ON POLYGON ]
        </div>
        <h1
          className="serif"
          style={{
            fontSize: "clamp(48px, 6vw, 84px)",
            margin: "14px 0 0",
            lineHeight: 0.95,
            letterSpacing: "-0.03em",
          }}
        >
          Add <span className="hl">funds</span>.<br />
          Start <i>mirroring</i>.
        </h1>
        <p style={{ color: "#9AA09A", marginTop: 14, fontSize: 16, maxWidth: 540 }}>
          {!balanceLoading && balance !== undefined && (
            <span>Current balance: <span style={{ color: "var(--lime)" }} className="serif">${balance}</span> USDC. </span>
          )}
          Pick how you want to deposit.
        </p>

        {/* Method selector */}
        <div style={{ marginTop: 32 }}>
          <div
            className="mono"
            style={{
              fontSize: 11,
              color: "#9AA09A",
              letterSpacing: ".1em",
              marginBottom: 10,
            }}
          >
            METHOD
          </div>
          <div
            style={{
              display: "grid",
              gridTemplateColumns: "1fr 1fr",
              gap: 10,
            }}
          >
            {[
              {
                k: "wallet" as const,
                t: "Send from wallet",
                s: "Send USDC on Polygon to your address",
              },
              {
                k: "card" as const,
                t: "Buy with card",
                s: "Via MoonPay \u00b7 instant",
              },
            ].map((m) => (
              <button
                key={m.k}
                onClick={() => setMethod(m.k)}
                style={{
                  padding: "18px 18px",
                  background: method === m.k ? "#1a1a18" : "#0f0f0e",
                  border:
                    "1px solid " +
                    (method === m.k ? "var(--lime)" : "#2a2a27"),
                  borderRadius: 14,
                  textAlign: "left",
                  cursor: "pointer",
                  color: "inherit",
                }}
              >
                <div style={{ fontSize: 14, fontWeight: 600 }}>{m.t}</div>
                <div
                  className="mono"
                  style={{ fontSize: 11, color: "#9AA09A", marginTop: 4 }}
                >
                  {m.s}
                </div>
              </button>
            ))}
          </div>
        </div>

        {/* Wallet method: QR + full address */}
        {method === "wallet" && (
          <div
            style={{
              marginTop: 32,
              display: "grid",
              gridTemplateColumns: "auto 1fr",
              gap: 40,
              alignItems: "center",
            }}
          >
            {/* QR code */}
            <div style={{ position: "relative" }}>
              <div
                style={{
                  padding: 24,
                  background: "#fff",
                  borderRadius: 22,
                  border: "8px solid var(--lime)",
                }}
              >
                {safeAddress ? (
                  <QRCodeSVG
                    value={safeAddress}
                    size={200}
                    level="M"
                    bgColor="#ffffff"
                    fgColor="#000000"
                  />
                ) : (
                  <div
                    style={{
                      width: 200,
                      height: 200,
                      display: "flex",
                      alignItems: "center",
                      justifyContent: "center",
                      color: "#9AA09A",
                      fontSize: 13,
                    }}
                  >
                    No wallet connected
                  </div>
                )}
              </div>
            </div>

            {/* Address + instructions */}
            <div>
              <div
                className="mono"
                style={{
                  fontSize: 11,
                  color: "#9AA09A",
                  letterSpacing: ".1em",
                  textTransform: "uppercase",
                  marginBottom: 10,
                }}
              >
                Send USDC on Polygon to this address
              </div>
              <div
                style={{
                  padding: "18px 20px",
                  background: "#0a0a0a",
                  border: "1px solid #2a2a27",
                  borderRadius: 14,
                }}
              >
                <div
                  className="mono"
                  style={{
                    fontSize: 14,
                    color: "#cfd1cb",
                    wordBreak: "break-all",
                    lineHeight: 1.6,
                  }}
                >
                  {safeAddress || "Not connected"}
                </div>
              </div>
              <button
                onClick={copyAddress}
                className="btn-ghost"
                style={{
                  marginTop: 12,
                  padding: "10px 20px",
                  fontSize: 13,
                }}
              >
                {copied ? "Copied!" : "Copy address"}
              </button>
              <div
                className="mono"
                style={{
                  fontSize: 11,
                  color: "#9AA09A",
                  marginTop: 16,
                  letterSpacing: ".08em",
                }}
              >
                Only send <span style={{ color: "#cfd1cb" }}>USDC</span> on{" "}
                <span style={{ color: "#cfd1cb" }}>Polygon</span>. Other tokens
                or chains will be lost.
              </div>
            </div>
          </div>
        )}

        {/* Card method: amount input + MoonPay button */}
        {method === "card" && (
          <div style={{ marginTop: 32 }}>
            <div
              style={{
                padding: "24px 24px",
                background: "#0a0a0a",
                border: "1px solid #2a2a27",
                borderRadius: 18,
              }}
            >
              <div
                className="mono"
                style={{
                  fontSize: 11,
                  color: "#9AA09A",
                  letterSpacing: ".1em",
                  textTransform: "uppercase",
                }}
              >
                Amount
              </div>
              <div
                style={{
                  display: "flex",
                  alignItems: "center",
                  gap: 6,
                  marginTop: 4,
                }}
              >
                <span
                  className="serif"
                  style={{ fontSize: 92, lineHeight: 1, color: "#9AA09A" }}
                >
                  $
                </span>
                <input
                  value={amt}
                  onChange={(e) =>
                    setAmt(e.target.value.replace(/[^0-9]/g, ""))
                  }
                  style={{
                    background: "transparent",
                    border: "none",
                    outline: "none",
                    color: "var(--lime)",
                    fontSize: 92,
                    fontFamily:
                      "var(--font-instrument), 'Instrument Serif', serif",
                    letterSpacing: "-0.03em",
                    width: "100%",
                    fontVariantNumeric: "tabular-nums",
                  }}
                />
              </div>
              <div style={{ display: "flex", gap: 8, marginTop: 16 }}>
                {["100", "500", "1000", "2500"].map((p) => (
                  <button
                    key={p}
                    onClick={() => setAmt(p)}
                    className={amt === p ? "btn-lime" : "btn-ghost"}
                    style={{ padding: "8px 16px" }}
                  >
                    ${p}
                  </button>
                ))}
              </div>
            </div>

            {cardError && (
              <div
                style={{
                  marginTop: 12,
                  fontSize: 13,
                  color: "var(--danger)",
                }}
              >
                {cardError}
              </div>
            )}

            <button
              className="btn-lime"
              style={{
                marginTop: 24,
                height: 56,
                padding: "0 30px",
                fontSize: 15,
                width: "100%",
                justifyContent: "center",
              }}
              onClick={payWithCard}
              disabled={cardLoading || !amt}
            >
              {cardLoading
                ? "Opening MoonPay..."
                : `Buy $${amt || "0"} USDC with card \u2192`}
            </button>
          </div>
        )}
      </div>

      {/* Stat cards */}
      <div
        style={{
          display: "grid",
          gridTemplateColumns: "repeat(3, 1fr)",
          gap: 14,
          marginTop: 20,
        }}
      >
        <StatCard title="~15 sec" sub="AVG CONFIRM TIME" />
        <StatCard title="$0.02" sub="MEDIAN GAS FEE" />
        <StatCard title="0%" sub="POLYVEST DEPOSIT FEE" />
      </div>
    </div>
  );
}
