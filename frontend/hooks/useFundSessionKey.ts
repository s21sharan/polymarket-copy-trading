import { useCallback, useState } from "react";
import { RelayClient, OperationType } from "@polymarket/builder-relayer-client";
import { encodeFunctionData, createPublicClient, http } from "viem";
import { polygon } from "viem/chains";
import { useWallet } from "../providers/WalletContext";
import { getWorkingRpcUrl } from "../lib/magic";

const USDC_E_ADDRESS = "0x2791Bca1f2de4661ED88A30C99A7a9449Aa84174"; // USDC.e (bridged) — required for Polymarket
const USDC_NATIVE_ADDRESS = "0x3c499c542cEF5E3811e1192ce70d8cC03d5c3359"; // Native USDC on Polygon
const UNISWAP_V3_ROUTER = "0xE592427A0AEce92De3Edee1F18E0157C05861564"; // Uniswap V3 SwapRouter on Polygon
const API_URL = process.env.NEXT_PUBLIC_API_URL || "http://localhost:3002";

const ERC20_ABI = [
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
    name: "approve",
    type: "function",
    inputs: [
      { name: "spender", type: "address" },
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

// Uniswap V3 SwapRouter ABI (exactInputSingle)
const UNISWAP_ROUTER_ABI = [
  {
    name: "exactInputSingle",
    type: "function",
    inputs: [
      {
        name: "params",
        type: "tuple",
        components: [
          { name: "tokenIn", type: "address" },
          { name: "tokenOut", type: "address" },
          { name: "fee", type: "uint24" },
          { name: "recipient", type: "address" },
          { name: "deadline", type: "uint256" },
          { name: "amountIn", type: "uint256" },
          { name: "amountOutMinimum", type: "uint256" },
          { name: "sqrtPriceLimitX96", type: "uint160" },
        ],
      },
    ],
    outputs: [{ name: "amountOut", type: "uint256" }],
  },
] as const;

const getPublicClientAsync = async () => {
  const rpcUrl = await getWorkingRpcUrl();
  return createPublicClient({
    chain: polygon,
    transport: http(rpcUrl),
  });
};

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
  /**
   * Swap native USDC → USDC.e via Uniswap V3.
   * Uses 0.05% fee tier (most liquid pool for stablecoins).
   */
  const swapNativeToUsdce = useCallback(
    async (relayClient: RelayClient, amountIn: bigint): Promise<void> => {
      if (!safeAddress) {
        throw new Error("Safe address not available");
      }

      const publicClient = await getPublicClientAsync();
      
      // Step 1: Approve Uniswap router to spend native USDC
      const approveData = encodeFunctionData({
        abi: ERC20_ABI,
        functionName: "approve",
        args: [UNISWAP_V3_ROUTER as `0x${string}`, amountIn],
      });

      console.log("Approving Uniswap router to spend native USDC...");
      const approveTx = [
        {
          to: USDC_NATIVE_ADDRESS,
          operation: OperationType.Call,
          data: approveData,
          value: "0",
        },
      ];

      const approveResponse = await relayClient.execute(
        approveTx,
        "Approve Uniswap to swap USDC"
      );
      await approveResponse.wait();
      console.log("✅ Approval confirmed");

      // Step 2: Execute swap (native USDC → USDC.e)
      // Fee tier 500 = 0.05% (most common for stablecoin pairs)
      const deadline = BigInt(Math.floor(Date.now() / 1000) + 1800); // 30 min from now
      const amountOutMinimum = (amountIn * 99n) / 100n; // 1% slippage tolerance

      const swapParams = {
        tokenIn: USDC_NATIVE_ADDRESS as `0x${string}`,
        tokenOut: USDC_E_ADDRESS as `0x${string}`,
        fee: 500, // 0.05% fee tier
        recipient: safeAddress as `0x${string}`,
        deadline,
        amountIn,
        amountOutMinimum,
        sqrtPriceLimitX96: 0n,
      };

      const swapData = encodeFunctionData({
        abi: UNISWAP_ROUTER_ABI,
        functionName: "exactInputSingle",
        args: [swapParams],
      });

      console.log("Executing swap on Uniswap V3...");
      const swapTx = [
        {
          to: UNISWAP_V3_ROUTER,
          operation: OperationType.Call,
          data: swapData,
          value: "0",
        },
      ];

      const swapResponse = await relayClient.execute(
        swapTx,
        `Swap ${Number(amountIn) / 1_000_000} USDC → USDC.e`
      );
      const swapResult = await swapResponse.wait();
      console.log(`✅ Swap confirmed: ${swapResult?.transactionHash ?? "unknown"}`);
    },
    [safeAddress]
  );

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

        // Check Safe's USDC.e balance (Polymarket uses USDC.e)
        const publicClient = await getPublicClientAsync();
        const [balanceUsdce, balanceNative] = await Promise.all([
          publicClient.readContract({
            address: USDC_E_ADDRESS as `0x${string}`,
            abi: ERC20_ABI,
            functionName: "balanceOf",
            args: [safeAddress as `0x${string}`],
          }) as Promise<bigint>,
          publicClient.readContract({
            address: USDC_NATIVE_ADDRESS as `0x${string}`,
            abi: ERC20_ABI,
            functionName: "balanceOf",
            args: [safeAddress as `0x${string}`],
          }).catch(() => 0n) as Promise<bigint>,
        ]);

        // If insufficient USDC.e, try swapping native USDC → USDC.e
        if (balanceUsdce < amountRaw) {
          const haveUsdce = Number(balanceUsdce) / 1_000_000;
          const haveNative = Number(balanceNative) / 1_000_000;
          const needUsdce = Number(amountRaw) / 1_000_000;
          const shortfall = needUsdce - haveUsdce;

          if (balanceNative >= BigInt(Math.ceil(shortfall * 1_000_000))) {
            // Auto-swap native USDC → USDC.e
            console.log(
              `Swapping ${shortfall.toFixed(2)} native USDC → USDC.e via Uniswap...`
            );
            const swapAmount = BigInt(Math.ceil(shortfall * 1_000_000));
            await swapNativeToUsdce(relayClient, swapAmount);
            // Re-check balance after swap
            const newBalance = (await publicClient.readContract({
              address: USDC_E_ADDRESS as `0x${string}`,
              abi: ERC20_ABI,
              functionName: "balanceOf",
              args: [safeAddress as `0x${string}`],
            })) as bigint;
            if (newBalance < amountRaw) {
              throw new Error(
                `Swap completed but still insufficient USDC.e. Have $${(Number(newBalance) / 1_000_000).toFixed(2)}, need $${amountUsdc}.`
              );
            }
          } else if (balanceNative > 0n) {
            throw new Error(
              `Your Safe has $${haveNative.toFixed(2)} native USDC but needs $${shortfall.toFixed(2)} more USDC.e. Deposit more USDC to your Safe.`
            );
          } else {
            throw new Error(
              `Insufficient USDC.e in Safe. Have $${haveUsdce.toFixed(2)}, need $${amountUsdc}. Deposit USDC to your Safe on Polygon.`
            );
          }
        }

        // Step 1: Transfer USDC from Safe to session key
        console.log(
          `Transferring ${amountUsdc} USDC.e from Safe to session key ${sessionKeyAddress}...`
        );

        const transferData = encodeFunctionData({
          abi: ERC20_ABI,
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
    [relayClient, safeAddress, swapNativeToUsdce]
  );

  return { isFunding, error, fundSessionKey };
}
