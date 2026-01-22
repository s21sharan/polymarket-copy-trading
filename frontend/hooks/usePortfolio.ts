import { useState, useEffect } from "react";
import { getRelationshipStatus } from "../lib/api";

export interface PortfolioData {
  totalValue: number;
  allocation: number;
  active: boolean;
}

export default function usePortfolio(relationshipId?: string) {
  const [portfolio, setPortfolio] = useState<PortfolioData | null>(null);
  const [isLoading, setIsLoading] = useState(false);
  const [error, setError] = useState<string>();

  useEffect(() => {
    if (!relationshipId) {
      setPortfolio(null);
      return;
    }

    const fetchPortfolio = async () => {
      setIsLoading(true);
      setError(undefined);
      try {
        const status = await getRelationshipStatus(relationshipId);
        setPortfolio({
          totalValue: parseFloat(status.relationship.allocation_usdc),
          allocation: parseFloat(status.relationship.allocation_usdc),
          active: status.relationship.status === "ACTIVE",
        });
      } catch (err) {
        setError(err instanceof Error ? err.message : "Failed to load portfolio");
      } finally {
        setIsLoading(false);
      }
    };

    fetchPortfolio();
  }, [relationshipId]);

  return { portfolio, isLoading, error };
}
