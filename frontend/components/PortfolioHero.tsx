"use client";

import usePortfolio from "../hooks/usePortfolio";
import useUsdcBalance from "../hooks/useUsdcBalance";
import { useWallet } from "@/providers/WalletContext";

interface PortfolioHeroProps {
  relationshipId?: string;
}

export default function PortfolioHero({ relationshipId }: PortfolioHeroProps) {
  const { safeAddress } = useWallet();
  const { balance, isLoading: balanceLoading, error: balanceError } = useUsdcBalance(safeAddress);
  const { portfolio, isLoading: portfolioLoading, error: portfolioError } = usePortfolio(relationshipId);

  const isLoading = balanceLoading;

  if (isLoading) {
    return (
      <div className="animate-pulse">
        <div className="h-4 w-28 bg-[#262626] rounded mb-2" />
        <div className="h-12 w-44 bg-[#262626] rounded" />
        <div className="h-5 w-24 bg-[#262626] rounded mt-4" />
      </div>
    );
  }

  return (
    <div>
      <p className="text-[#737373] text-sm mb-1">Wallet balance (USDC on Polygon)</p>
      <p className="text-[#fafafa] text-4xl font-semibold tracking-tight tabular-nums">
        ${balance}
      </p>
      {balanceError && (
        <p className="text-[#ef4444] text-sm mt-1">{balanceError}</p>
      )}
      {portfolio && (
        <>
          <p className="text-[#737373] text-sm mt-4 mb-0.5">Copy allocation</p>
          <p className="text-[#a3a3a3] text-lg tabular-nums">
            ${portfolio.totalValue.toFixed(2)} USDC
          </p>
        </>
      )}
      {portfolioError && !portfolio && (
        <p className="text-[#ef4444] text-sm mt-1">{portfolioError}</p>
      )}
      {portfolio && (
        <p className="text-[#a3a3a3] text-sm mt-3">
          Copy trading ·{" "}
          <span className={portfolio.active ? "text-[#22c55e] font-medium" : "text-[#a3a3a3]"}>
            {portfolio.active ? "Active" : "Paused"}
          </span>
        </p>
      )}
    </div>
  );
}
