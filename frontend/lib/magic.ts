import { Magic as MagicBase } from "magic-sdk";
import { polygon } from "viem/chains";

let magic: MagicBase | null = null;
let resolvedRpcUrl: string | null = null;

/**
 * Polygon RPC URL for Magic Link provider.
 *
 * Default: https://polygon-bor-rpc.publicnode.com (public RPC, low rate limits)
 *
 * For higher rate limits, use a premium provider:
 * - Alchemy: https://polygon-mainnet.g.alchemy.com/v2/YOUR_API_KEY
 * - Infura: https://polygon-mainnet.infura.io/v3/YOUR_API_KEY
 * - QuickNode: https://YOUR_ENDPOINT.polygon-mainnet.quiknode.pro/YOUR_API_KEY
 *
 * Set NEXT_PUBLIC_POLYGON_RPC_URL in your .env.local file.
 */
export const POLYGON_RPC_URL =
  process.env.NEXT_PUBLIC_POLYGON_RPC_URL ?? "https://polygon-bor-rpc.publicnode.com";

export const POLYGON_RPC_FALLBACK_URL =
  process.env.NEXT_PUBLIC_POLYGON_RPC_FALLBACK_URL ?? "https://polygon-bor-rpc.publicnode.com";

/**
 * Probes the primary RPC URL; returns it if reachable, otherwise the fallback.
 * Caches the result so subsequent calls are instant.
 */
export async function getWorkingRpcUrl(): Promise<string> {
  if (resolvedRpcUrl) return resolvedRpcUrl;

  try {
    const res = await fetch(POLYGON_RPC_URL, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ jsonrpc: "2.0", method: "eth_chainId", params: [], id: 1 }),
      signal: AbortSignal.timeout(3000),
    });
    if (res.ok) {
      resolvedRpcUrl = POLYGON_RPC_URL;
      return resolvedRpcUrl;
    }
  } catch {
    // primary unreachable
  }
  console.warn("Primary RPC unreachable, using fallback:", POLYGON_RPC_FALLBACK_URL);
  resolvedRpcUrl = POLYGON_RPC_FALLBACK_URL;
  return resolvedRpcUrl;
}

/**
 * Async initializer — probes the RPC and creates the Magic singleton.
 * Call this once before using getMagic().
 */
export async function initMagic(): Promise<MagicBase | null> {
  if (typeof window === "undefined") return null;
  if (magic) return magic;

  const apiKey = process.env.NEXT_PUBLIC_MAGIC_API_KEY;
  if (!apiKey) return null;

  const rpcUrl = await getWorkingRpcUrl();

  magic = new MagicBase(apiKey, {
    network: { rpcUrl, chainId: polygon.id },
  });

  return magic;
}

/**
 * Synchronous getter — returns the cached Magic instance.
 * Returns null if initMagic() hasn't been called yet.
 */
export default function getMagic(): MagicBase | null {
  if (typeof window === "undefined") return null;
  return magic;
}
