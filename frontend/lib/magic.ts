import { Magic as MagicBase } from "magic-sdk";
import { polygon } from "viem/chains";

let magic: MagicBase | null = null;

/**
 * Polygon RPC URL for Magic Link provider.
 * 
 * Default: https://polygon-rpc.com (public RPC, low rate limits)
 * 
 * For higher rate limits, use a premium provider:
 * - Alchemy: https://polygon-mainnet.g.alchemy.com/v2/YOUR_API_KEY
 * - Infura: https://polygon-mainnet.infura.io/v3/YOUR_API_KEY
 * - QuickNode: https://YOUR_ENDPOINT.polygon-mainnet.quiknode.pro/YOUR_API_KEY
 * 
 * Set NEXT_PUBLIC_POLYGON_RPC_URL in your .env.local file.
 */
export const POLYGON_RPC_URL =
  process.env.NEXT_PUBLIC_POLYGON_RPC_URL ?? "https://polygon-rpc.com";

export default function getMagic(): MagicBase | null {
  if (typeof window === "undefined") return null;
  if (magic) return magic;

  const apiKey = process.env.NEXT_PUBLIC_MAGIC_API_KEY;
  if (!apiKey) {
    return null;
  }

  magic = new MagicBase(apiKey, {
    network: { rpcUrl: POLYGON_RPC_URL, chainId: polygon.id },
  });

  return magic;
}
