import { useState, useEffect } from "react";

export interface Position {
  id: string;
  market: string;
  side: "BUY" | "SELL";
  size: string;
  price: string;
  pnl?: number;
}

export default function usePositions() {
  const [positions, setPositions] = useState<Position[]>([]);
  const [isLoading, setIsLoading] = useState(false);
  const [error, setError] = useState<string>();

  useEffect(() => {
    // TODO: Replace with actual API call when positions endpoint is available
    // For now, return empty array
    setPositions([]);
  }, []);

  return { positions, isLoading, error };
}
