import { useEffect, useState, useCallback, useRef } from "react";
import { getPortfolio, type PortfolioResponse } from "@/lib/api";

const POLL_INTERVAL = 30_000; // 30 seconds

export default function usePortfolio(relationshipId: string | undefined) {
  const [portfolio, setPortfolio] = useState<PortfolioResponse | null>(null);
  const [isLoading, setIsLoading] = useState(false);
  const [error, setError] = useState<string>();
  const intervalRef = useRef<ReturnType<typeof setInterval>>();

  const fetchPortfolio = useCallback(async () => {
    if (!relationshipId) {
      setPortfolio(null);
      return;
    }
    try {
      setIsLoading((prev) => !prev && true); // only show loading on first fetch
      const data = await getPortfolio(relationshipId);
      setPortfolio(data);
      setError(undefined);
    } catch (e: any) {
      setError(e.message || "Failed to load portfolio");
    } finally {
      setIsLoading(false);
    }
  }, [relationshipId]);

  useEffect(() => {
    fetchPortfolio();

    if (relationshipId) {
      intervalRef.current = setInterval(fetchPortfolio, POLL_INTERVAL);
    }

    return () => {
      if (intervalRef.current) clearInterval(intervalRef.current);
    };
  }, [fetchPortfolio, relationshipId]);

  return { portfolio, isLoading, error, refetch: fetchPortfolio };
}
