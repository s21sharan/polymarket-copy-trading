import { useCallback, useState } from "react";
import { RelayClient, OperationType } from "@polymarket/builder-relayer-client";
import { encodeFunctionData, maxUint256, createPublicClient, http } from "viem";
import { polygon } from "viem/chains";
import { useWallet } from "../providers/WalletContext";
import { getWorkingRpcUrl } from "../lib/magic";

// Contract addresses on Polygon
const USDC_E_ADDRESS = "0x2791Bca1f2de4661ED88A30C99A7a9449Aa84174";
const CTF_CONTRACT = "0x4d97dcd97ec945f40cf65f87097ace5ea0476045";
const CTF_EXCHANGE = "0x4bFb41d5B3570DeFd03C39a9A4D8dE6Bd8B8982E";
const NEG_RISK_CTF_EXCHANGE = "0xC5d563A36AE78145C45a50134d48A1215220f80a";
const NEG_RISK_ADAPTER = "0xd91E80cF2E7be2e162c6513ceD06f1dD0dA35296";

// Minimum allowance threshold (1M USDC.e = 1,000,000 * 10^6)
const MIN_ALLOWANCE = BigInt("1000000000000");

// ABIs
const ERC20_ABI = [
  {
    name: "approve",
    type: "function",
    inputs: [
      { name: "spender", type: "address" },
      { name: "amount", type: "uint256" },
    ],
    outputs: [{ type: "bool" }],
  },
  {
    name: "allowance",
    type: "function",
    inputs: [
      { name: "owner", type: "address" },
      { name: "spender", type: "address" },
    ],
    outputs: [{ type: "uint256" }],
  },
] as const;

const ERC1155_ABI = [
  {
    name: "setApprovalForAll",
    type: "function",
    inputs: [
      { name: "operator", type: "address" },
      { name: "approved", type: "bool" },
    ],
    outputs: [],
  },
  {
    name: "isApprovedForAll",
    type: "function",
    inputs: [
      { name: "account", type: "address" },
      { name: "operator", type: "address" },
    ],
    outputs: [{ type: "bool" }],
  },
] as const;

// Polygon RPC for checking approvals — uses cached working URL
const getPublicClientAsync = async () => {
  const rpcUrl = await getWorkingRpcUrl();
  return createPublicClient({
    chain: polygon,
    transport: http(rpcUrl),
  });
};

export default function useTokenApprovals(relayClient?: RelayClient) {
  const { safeAddress } = useWallet();
  const [isApproving, setIsApproving] = useState(false);

  const checkApprovals = useCallback(async (): Promise<{
    allApproved: boolean;
    usdcApprovals: Record<string, boolean>;
    ctfApprovals: Record<string, boolean>;
  }> => {
    if (!safeAddress) {
      return { allApproved: false, usdcApprovals: {}, ctfApprovals: {} };
    }

    const publicClient = await getPublicClientAsync();

    // Check USDC.e approvals (ERC-20)
    const usdcSpenders = [CTF_CONTRACT, CTF_EXCHANGE, NEG_RISK_CTF_EXCHANGE, NEG_RISK_ADAPTER];
    const usdcApprovals: Record<string, boolean> = {};
    
    for (const spender of usdcSpenders) {
      try {
        const allowance = await publicClient.readContract({
          address: USDC_E_ADDRESS as `0x${string}`,
          abi: ERC20_ABI,
          functionName: "allowance",
          args: [safeAddress as `0x${string}`, spender as `0x${string}`],
        });
        usdcApprovals[spender] = (allowance as bigint) >= MIN_ALLOWANCE;
      } catch (e) {
        console.warn(`Failed to check USDC.e allowance for ${spender}:`, e);
        usdcApprovals[spender] = false;
      }
    }

    // Check CTF approvals (ERC-1155)
    const ctfOperators = [CTF_EXCHANGE, NEG_RISK_CTF_EXCHANGE, NEG_RISK_ADAPTER];
    const ctfApprovals: Record<string, boolean> = {};
    
    for (const operator of ctfOperators) {
      try {
        const isApproved = await publicClient.readContract({
          address: CTF_CONTRACT as `0x${string}`,
          abi: ERC1155_ABI,
          functionName: "isApprovedForAll",
          args: [safeAddress as `0x${string}`, operator as `0x${string}`],
        });
        ctfApprovals[operator] = isApproved as boolean;
      } catch (e) {
        console.warn(`Failed to check CTF approval for ${operator}:`, e);
        ctfApprovals[operator] = false;
      }
    }

    const allUsdcApproved = Object.values(usdcApprovals).every(Boolean);
    const allCtfApproved = Object.values(ctfApprovals).every(Boolean);

    return {
      allApproved: allUsdcApproved && allCtfApproved,
      usdcApprovals,
      ctfApprovals,
    };
  }, [safeAddress]);

  const ensureApprovals = useCallback(async () => {
    if (!relayClient || !safeAddress) return;
    
    setIsApproving(true);
    try {
      // Check current approval status
      console.log("Checking token approvals for Safe:", safeAddress);
      const status = await checkApprovals();
      
      if (status.allApproved) {
        console.log("✅ All token approvals already set");
        return;
      }

      console.log("Setting missing token approvals...");
      console.log("  USDC.e approvals:", status.usdcApprovals);
      console.log("  CTF approvals:", status.ctfApprovals);

      // Build approval transactions
      // RelayClient expects SafeTransaction: { to, data, value, operation }
      // The `operation` field is required by createSafeMultisendTransaction in the
      // builder-relayer-client. OperationType.Call = 0 for standard calls.
      const transactions: Array<{ to: string; data: string; value: string; operation: number }> = [];

      // USDC.e approvals (ERC-20)
      const usdcSpenders = [CTF_CONTRACT, CTF_EXCHANGE, NEG_RISK_CTF_EXCHANGE, NEG_RISK_ADAPTER];
      for (const spender of usdcSpenders) {
        if (!status.usdcApprovals[spender]) {
          transactions.push({
            to: USDC_E_ADDRESS,
            operation: OperationType.Call,
            data: encodeFunctionData({
              abi: ERC20_ABI,
              functionName: "approve",
              args: [spender as `0x${string}`, maxUint256],
            }),
            value: "0",
          });
        }
      }

      // CTF approvals (ERC-1155)
      const ctfOperators = [CTF_EXCHANGE, NEG_RISK_CTF_EXCHANGE, NEG_RISK_ADAPTER];
      for (const operator of ctfOperators) {
        if (!status.ctfApprovals[operator]) {
          transactions.push({
            to: CTF_CONTRACT,
            operation: OperationType.Call,
            data: encodeFunctionData({
              abi: ERC1155_ABI,
              functionName: "setApprovalForAll",
              args: [operator as `0x${string}`, true],
            }),
            value: "0",
          });
        }
      }

      if (transactions.length === 0) {
        console.log("✅ No approval transactions needed");
        return;
      }

      console.log(`Executing ${transactions.length} approval transactions via relayer...`);
      console.log("Transactions:", JSON.stringify(transactions, null, 2));
      
      // Execute via relayer - this will ask Magic for signature
      const response = await relayClient.execute(transactions, "Set token approvals for trading");
      
      console.log("Waiting for approval transaction confirmation...");
      const result = await response.wait();
      
      if (result) {
        console.log("✅ Token approvals set successfully");
        console.log("  Transaction hash:", result.transactionHash);
      }
    } catch (error) {
      console.error("Failed to set token approvals:", error);
      throw error;
    } finally {
      setIsApproving(false);
    }
  }, [relayClient, safeAddress, checkApprovals]);

  return { isApproving, ensureApprovals, checkApprovals };
}
