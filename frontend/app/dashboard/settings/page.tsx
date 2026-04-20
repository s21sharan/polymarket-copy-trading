"use client";

import { useState, useEffect } from "react";
import { useWallet } from "@/providers/WalletContext";
import useUsdcBalance from "@/hooks/useUsdcBalance";

const RISK_DEFAULTS_KEY = "polymarket.copytrader.risk_defaults";

const SAFE_APP_HOME = (address: string) =>
  `https://app.safe.global/home?safe=matic:${address}`;
const POLYGONSCAN_ADDRESS = (address: string) =>
  `https://polygonscan.com/address/${address}`;
const POLYGON_BRIDGE = "https://wallet.polygon.technology/polygon/bridge/";

interface RiskDefaults {
  allocation?: string;
  maxPerTrade?: string;
  maxTotalExposure?: string;
  dailyLossLimit?: string;
}

function getRiskDefaults(): RiskDefaults {
  if (typeof window === "undefined") return {};
  try {
    const raw = localStorage.getItem(RISK_DEFAULTS_KEY);
    if (!raw) return {};
    return JSON.parse(raw) as RiskDefaults;
  } catch {
    return {};
  }
}

function setRiskDefaults(defaults: RiskDefaults) {
  if (typeof window === "undefined") return;
  try {
    localStorage.setItem(RISK_DEFAULTS_KEY, JSON.stringify(defaults));
  } catch {
    // ignore
  }
}

export default function DashboardSettingsPage() {
  const { safeAddress } = useWallet();
  const { balance, isLoading: balanceLoading, error: balanceError } = useUsdcBalance(safeAddress);
  const [defaults, setDefaults] = useState<RiskDefaults>({});
  const [saved, setSaved] = useState(false);

  useEffect(() => {
    setDefaults(getRiskDefaults());
  }, []);

  const handleSaveDefaults = () => {
    setRiskDefaults(defaults);
    setSaved(true);
    setTimeout(() => setSaved(false), 2000);
  };

  return (
    <div className="space-y-10">
      <div>
        <h1 className="text-[#fafafa] font-semibold text-xl">Account</h1>
        <p className="text-[#737373] text-sm mt-1">
          Wallet and default risk. Relationship setup is in Trade.
        </p>
      </div>

      <section className="rounded-xl border border-[#262626] bg-[#141414] p-5 space-y-5">
        <h2 className="text-[#fafafa] font-semibold text-sm">Wallet</h2>
        <div>
          <p className="text-[#737373] text-xs mb-1">Balance</p>
          <p className="text-[#fafafa] text-2xl font-semibold tabular-nums">
            {balanceLoading ? "—" : `$${balance}`}{" "}
            <span className="text-[#737373] text-sm font-normal">USDC</span>
          </p>
          {balanceError && <p className="text-[#ef4444] text-sm mt-1">{balanceError}</p>}
        </div>
        <p className="text-[#737373] text-xs">
          Use Deposit in the header to add funds. Withdraw from Safe: New transaction → Send tokens.
        </p>
        <div className="pt-2 space-y-2">
          <p className="text-[#a3a3a3] text-xs font-medium">External links</p>
          <ul className="space-y-2 text-sm">
            {safeAddress && (
              <>
                <li>
                  <a href={SAFE_APP_HOME(safeAddress)} target="_blank" rel="noopener noreferrer" className="text-[var(--lime)] hover:underline">
                    Safe Wallet
                  </a>
                </li>
                <li>
                  <a href={POLYGONSCAN_ADDRESS(safeAddress)} target="_blank" rel="noopener noreferrer" className="text-[var(--lime)] hover:underline">
                    PolygonScan
                  </a>
                </li>
              </>
            )}
            <li>
              <a href={POLYGON_BRIDGE} target="_blank" rel="noopener noreferrer" className="text-[var(--lime)] hover:underline">
                Bridge to Polygon
              </a>
            </li>
          </ul>
        </div>
      </section>

      <section className="rounded-xl border border-[#262626] bg-[#141414] p-5 space-y-5">
        <h2 className="text-[#fafafa] font-semibold text-sm">Default risk limits</h2>
        <p className="text-[#737373] text-xs">
          Used when creating a new relationship in Trade.
        </p>
        <div className="grid gap-4 sm:grid-cols-2">
          <div>
            <label htmlFor="default-allocation" className="block text-[#a3a3a3] text-xs font-medium mb-1.5">Allocation (USDC)</label>
            <input
              id="default-allocation"
              type="number"
              placeholder="250"
              value={defaults.allocation ?? ""}
              onChange={(e) => setDefaults((d) => ({ ...d, allocation: e.target.value }))}
              className="w-full h-11 px-3 rounded-lg bg-[#0a0a0a] border border-[#262626] text-[#fafafa] text-sm placeholder:text-[#737373] focus:outline-none focus:ring-2 focus:ring-[#404040]"
            />
          </div>
          <div>
            <label htmlFor="default-max-per-trade" className="block text-[#a3a3a3] text-xs font-medium mb-1.5">Max per trade (USDC)</label>
            <input
              id="default-max-per-trade"
              type="number"
              placeholder="100"
              value={defaults.maxPerTrade ?? ""}
              onChange={(e) => setDefaults((d) => ({ ...d, maxPerTrade: e.target.value }))}
              className="w-full h-11 px-3 rounded-lg bg-[#0a0a0a] border border-[#262626] text-[#fafafa] text-sm placeholder:text-[#737373] focus:outline-none focus:ring-2 focus:ring-[#404040]"
            />
          </div>
          <div>
            <label htmlFor="default-max-exposure" className="block text-[#a3a3a3] text-xs font-medium mb-1.5">Max exposure (USDC)</label>
            <input
              id="default-max-exposure"
              type="number"
              placeholder="1000"
              value={defaults.maxTotalExposure ?? ""}
              onChange={(e) => setDefaults((d) => ({ ...d, maxTotalExposure: e.target.value }))}
              className="w-full h-11 px-3 rounded-lg bg-[#0a0a0a] border border-[#262626] text-[#fafafa] text-sm placeholder:text-[#737373] focus:outline-none focus:ring-2 focus:ring-[#404040]"
            />
          </div>
          <div>
            <label htmlFor="default-daily-loss" className="block text-[#a3a3a3] text-xs font-medium mb-1.5">Daily loss limit (USDC)</label>
            <input
              id="default-daily-loss"
              type="number"
              placeholder="50"
              value={defaults.dailyLossLimit ?? ""}
              onChange={(e) => setDefaults((d) => ({ ...d, dailyLossLimit: e.target.value }))}
              className="w-full h-11 px-3 rounded-lg bg-[#0a0a0a] border border-[#262626] text-[#fafafa] text-sm placeholder:text-[#737373] focus:outline-none focus:ring-2 focus:ring-[#404040]"
            />
          </div>
        </div>
        <button
          type="button"
          onClick={handleSaveDefaults}
          className="h-11 px-5 rounded-full bg-[var(--lime)] text-[#0a0a0a] font-semibold text-sm hover:bg-[var(--lime-dim)] transition-colors"
        >
          {saved ? "Saved" : "Save defaults"}
        </button>
      </section>
    </div>
  );
}
