import { useCallback, useState } from "react";
import { RelayClient, OperationType } from "@polymarket/builder-relayer-client";
import { encodeFunctionData, createPublicClient, http } from "viem";
import { polygon } from "viem/chains";
import { useWallet } from "../providers/WalletContext";

const USDC_E_ADDRESS = "0x2791Bca1f2de4661ED88A30C99A7a9449Aa84174";
const API_URL = process.env.NEXT_PUBLIC_API_URL || "http://localhost:3001";

const ERC20_TRANSFER_ABI = [
  {
    name: "transfer",
    type: "function",
    inputs: [
      { name: "to", type: "address" },
      { name: "amount", type: "uint256" },
    ],
    outputs: [{ type: "bool" }],
  },
  {
    name: "balanceOf",
    type: "function",
    inputs: [{ name: "account", type: "address" }],
    outputs: [{ type: "uint256" }],
  },
] as const;

const getPublicClient = () =>
  createPublicClient({
    chain: polygon,
    transport: http(
      process.env.NEXT_PUBLIC_POLYGON_RPC_URL || "https://polygon-rpc.com"
    ),
  });

export interface FundSessionKeyParams {
  sessionKeyId: string;
  sessionKeyAddress: string;
  /** Amount in USDC (human-readable, e.g. "10" for $10). */
  amountUsdc: string;
}

export interface FundSessionKeyResult {
  /** Safe → session key USDC transfer tx hash. */
  fundingTxHash: string;
  /** Exchange approval tx hashes from backend. */
  approvalTxHashes: string[];
  sessionKeyAddress: string;
}

export default function useFundSessionKey(relayClient?: RelayClient) {
  const { safeAddress } = useWallet();
  const [isFunding, setIsFunding] = useState(false);
  const [error, setError] = useState<string | undefined>();

  /**
   * Fund a session key and approve exchanges in one flow:
   * 1. Transfer USDC from Safe to session key (via relayClient / Safe tx)
   * 2. Call backend POST /session-keys/approve (auto-drips MATIC + approves exchanges)
   */
  const fundSessionKey = useCallback(
    async (params: FundSessionKeyParams): Promise<FundSessionKeyResult> => {
      if (!relayClient || !safeAddress) {
        throw new Error("Wallet not connected or relay client not available");
      }

      setIsFunding(true);
      setError(undefined);

      try {
        const { sessionKeyId, sessionKeyAddress, amountUsdc } = params;

        // Convert human-readable USDC to 6-decimal raw amount
        const amountRaw = BigInt(
          Math.round(parseFloat(amountUsdc) * 1_000_000)
        );
        if (amountRaw <= 0n) {
          throw new Error("Amount must be greater than 0");
        }

        // Check Safe's USDC balance
        const publicClient = getPublicClient();
        const balance = (await publicClient.readContract({
          address: USDC_E_ADDRESS as `0x${string}`,
          abi: ERC20_TRANSFER_ABI,
          functionName: "balanceOf",
          args: [safeAddress as `0x${string}`],
        })) as bigint;

        if (balance < amountRaw) {
          const balanceUsdc = Number(balance) / 1_000_000;
          throw new Error(
            `Insufficient USDC.e in Safe. Have $${balanceUsdc.toFixed(2)}, need $${amountUsdc}`
          );
        }

        // Step 1: Transfer USDC from Safe to session key
        console.log(
          `Transferring ${amountUsdc} USDC.e from Safe to session key ${sessionKeyAddress}...`
        );

        const transferData = encodeFunctionData({
          abi: ERC20_TRANSFER_ABI,
          functionName: "transfer",
          args: [
            sessionKeyAddress as `0x${string}`,
            amountRaw,
          ],
        });

        const transferTx = [
          {
            to: USDC_E_ADDRESS,
            operation: OperationType.Call,
            data: transferData,
            value: "0",
          },
        ];

        const response = await relayClient.execute(
          transferTx,
          `Fund session key with ${amountUsdc} USDC.e`
        );
        console.log("Waiting for USDC transfer confirmation...");
        const result = await response.wait();

        const fundingTxHash =
          result?.transactionHash ?? "unknown";
        console.log(
          `✅ USDC transfer confirmed: ${fundingTxHash}`
        );

        // Step 2: Call backend to approve exchanges (auto-drips MATIC + approves)
        console.log("Requesting exchange approvals from backend...");
        const approveResp = await fetch(`${API_URL}/session-keys/approve`, {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ session_key_id: sessionKeyId }),
        });

        if (!approveResp.ok) {
          const errBody = await approveResp.json().catch(() => ({}));
          throw new Error(
            `Exchange approval failed: ${errBody.error || approveResp.statusText}`
          );
        }

        const approveData = await approveResp.json();
        console.log(
          `✅ Exchange approvals submitted: ${approveData.tx_hashes?.length ?? 0} txs`
        );

        return {
          fundingTxHash,
          approvalTxHashes: approveData.tx_hashes ?? [],
          sessionKeyAddress: approveData.session_key_address ?? sessionKeyAddress,
        };
      } catch (err) {
        const msg =
          err instanceof Error ? err.message : "Failed to fund session key";
        setError(msg);
        throw err;
      } finally {
        setIsFunding(false);
      }
    },
    [relayClient, safeAddress]
  );

  return { isFunding, error, fundSessionKey };
}
