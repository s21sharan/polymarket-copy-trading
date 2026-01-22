import { useState, useEffect } from "react";

export interface Order {
  id: string;
  market: string;
  side: "BUY" | "SELL";
  size: string;
  price: string;
  status: "PENDING" | "FILLED" | "CANCELLED";
  timestamp: Date;
}

export default function useOrders() {
  const [orders, setOrders] = useState<Order[]>([]);
  const [isLoading, setIsLoading] = useState(false);
  const [error, setError] = useState<string>();

  useEffect(() => {
    // TODO: Replace with actual API call when orders endpoint is available
    // For now, return empty array
    setOrders([]);
  }, []);

  return { orders, isLoading, error };
}
