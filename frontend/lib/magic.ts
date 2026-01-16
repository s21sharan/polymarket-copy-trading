import { Magic as MagicBase } from "magic-sdk";
import { polygon } from "viem/chains";

let magic: MagicBase | null = null;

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
