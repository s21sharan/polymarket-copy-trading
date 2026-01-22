"use client";

import usePortfolio from "../hooks/usePortfolio";

interface PortfolioSummaryProps {
  relationshipId?: string;
}

export default function PortfolioSummary({ relationshipId }: PortfolioSummaryProps) {
  const { portfolio, isLoading, error } = usePortfolio(relationshipId);

  if (isLoading) {
    return (
      <div className="portfolio-card">
        <p className="muted">Loading portfolio...</p>
      </div>
    );
  }

  if (error || !portfolio) {
    return (
      <div className="portfolio-card">
        <p className="error">{error || "No portfolio data"}</p>
      </div>
    );
  }

  return (
    <div className="portfolio-card">
      <h2>Portfolio</h2>
      <div className="portfolio-value">
        <span className="portfolio-amount">${portfolio.totalValue.toFixed(2)}</span>
        <span className="muted">USDC</span>
      </div>
      <div className="portfolio-status">
        <span className={portfolio.active ? "status-active" : "status-inactive"}>
          {portfolio.active ? "Active" : "Paused"}
        </span>
      </div>
    </div>
  );
}
