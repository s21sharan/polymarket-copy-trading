"use client";

import { useState, useEffect, useCallback } from "react";
import { providers, Contract } from "ethers";
import { getWorkingRpcUrl } from "../lib/magic";

const POLYGON_NETWORK = { chainId: 137, name: "matic" };

// USDC contract addresses on Polygon
const USDC_ADDRESS = "0x3c499c542cEF5E3811e1192ce70d8cC03d5c3359"; // Native USDC
const USDC_E_ADDRESS = "0x2791Bca1f2de4661ED88A30C99A7a9449Aa84174"; // USDC.e (bridged)

// Minimal ERC20 ABI for balanceOf
const ERC20_ABI = [
  "function balanceOf(address owner) view returns (uint256)",
  "function decimals() view returns (uint8)",
];

interface UsdcBalanceResult {
  balance: string; // Formatted balance (e.g., "123.45")
  rawBalance: bigint; // Raw balance in smallest unit
  isLoading: boolean;
  error: string | null;
  refresh: () => Promise<void>;
}

export default function useUsdcBalance(address: string | undefined): UsdcBalanceResult {
  const [balance, setBalance] = useState<string>("0.00");
  const [rawBalance, setRawBalance] = useState<bigint>(BigInt(0));
  const [isLoading, setIsLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const fetchBalance = useCallback(async () => {
    if (!address) {
      setBalance("0.00");
      setRawBalance(BigInt(0));
      return;
    }

    setIsLoading(true);
    setError(null);

    try {
      const rpcUrl = await getWorkingRpcUrl();
      const provider = new providers.StaticJsonRpcProvider(rpcUrl, POLYGON_NETWORK);

      // Fetch both USDC and USDC.e balances
      const usdcContract = new Contract(USDC_ADDRESS, ERC20_ABI, provider);
      const usdceContract = new Contract(USDC_E_ADDRESS, ERC20_ABI, provider);

      const [usdcBalance, usdceBalance] = await Promise.all([
        usdcContract.balanceOf(address).catch(() => BigInt(0)),
        usdceContract.balanceOf(address).catch(() => BigInt(0)),
      ]);

      // Both USDC and USDC.e have 6 decimals on Polygon
      const totalRaw = BigInt(usdcBalance.toString()) + BigInt(usdceBalance.toString());
      const formatted = (Number(totalRaw) / 1_000_000).toFixed(2);

      setRawBalance(totalRaw);
      setBalance(formatted);
    } catch (err) {
      console.error("Failed to fetch USDC balance:", err);
      setError("Failed to fetch balance");
    } finally {
      setIsLoading(false);
    }
  }, [address]);

  // Fetch on mount and when address changes
  useEffect(() => {
    fetchBalance();
  }, [fetchBalance]);

  // Auto-refresh every 30 seconds
  useEffect(() => {
    if (!address) return;

    const interval = setInterval(fetchBalance, 30000);
    return () => clearInterval(interval);
  }, [address, fetchBalance]);

  return {
    balance,
    rawBalance,
    isLoading,
    error,
    refresh: fetchBalance,
  };
}
