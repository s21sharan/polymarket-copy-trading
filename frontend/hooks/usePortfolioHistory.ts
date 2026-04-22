import { useEffect, useState, useCallback, useRef } from "react";
import {
  getPortfolioHistory,
  type PortfolioHistoryResponse,
} from "@/lib/api";

const POLL_INTERVAL = 60_000; // 60 seconds

export default function usePortfolioHistory(
  relationshipId: string | undefined,
  period: string = "1W"
) {
  const [history, setHistory] = useState<PortfolioHistoryResponse | null>(null);
  const [isLoading, setIsLoading] = useState(false);
  const [error, setError] = useState<string>();
  const intervalRef = useRef<ReturnType<typeof setInterval>>();

  const fetchHistory = useCallback(async () => {
    if (!relationshipId) {
      setHistory(null);
      return;
    }
    try {
      setIsLoading((prev) => !prev && true);
      const data = await getPortfolioHistory(relationshipId, period);
      setHistory(data);
      setError(undefined);
    } catch (e: any) {
      setError(e.message || "Failed to load portfolio history");
    } finally {
      setIsLoading(false);
    }
  }, [relationshipId, period]);

  useEffect(() => {
    fetchHistory();

    if (relationshipId) {
      intervalRef.current = setInterval(fetchHistory, POLL_INTERVAL);
    }

    return () => {
      if (intervalRef.current) clearInterval(intervalRef.current);
    };
  }, [fetchHistory, relationshipId]);

  return { history, isLoading, error, refetch: fetchHistory };
}
