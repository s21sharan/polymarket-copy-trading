"use client";

import usePortfolio from "../hooks/usePortfolio";

interface PortfolioHeroProps {
  relationshipId?: string;
}

export default function PortfolioHero({ relationshipId }: PortfolioHeroProps) {
  const { portfolio, isLoading, error } = usePortfolio(relationshipId);

  if (isLoading) {
    return (
      <div className="animate-pulse">
        <div className="h-4 w-28 bg-[#262626] rounded mb-2" />
        <div className="h-12 w-44 bg-[#262626] rounded" />
        <div className="h-5 w-24 bg-[#262626] rounded mt-4" />
      </div>
    );
  }

  if (error || !portfolio) {
    return (
      <div>
        <p className="text-[#737373] text-sm mb-1">Portfolio value</p>
        <p className="text-[#ef4444] text-sm">{error || "Unable to load"}</p>
      </div>
    );
  }

  return (
    <div>
      <p className="text-[#737373] text-sm mb-1">Portfolio value</p>
      <p className="text-[#fafafa] text-4xl font-semibold tracking-tight tabular-nums">
        ${portfolio.totalValue.toFixed(2)}
      </p>
      <p className="text-[#a3a3a3] text-sm mt-3">
        Copy trading ·{" "}
        <span className={portfolio.active ? "text-[#22c55e] font-medium" : "text-[#a3a3a3]"}>
          {portfolio.active ? "Active" : "Paused"}
        </span>
      </p>
    </div>
  );
}
