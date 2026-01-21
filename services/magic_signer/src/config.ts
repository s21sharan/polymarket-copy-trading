import dotenv from "dotenv";

dotenv.config();

export interface Config {
  magicPublishableKey: string;
  magicSecretKey?: string;
  polygonRpcUrl: string;
  port: number;
}

export function getConfig(): Config {
  // For client-side SDK (signing), we need publishable key
  const magicPublishableKey = process.env.MAGIC_API_KEY;
  if (!magicPublishableKey) {
    throw new Error("MAGIC_API_KEY environment variable is required");
  }

  // For Admin SDK (token validation), we need secret key (optional but recommended)
  const magicSecretKey = process.env.MAGIC_SECRET_KEY;

  const polygonRpcUrl =
    process.env.POLYGON_RPC_URL || "https://polygon-rpc.com";

  const port = parseInt(process.env.PORT || "3001", 10);

  return {
    magicPublishableKey,
    magicSecretKey,
    polygonRpcUrl,
    port,
  };
}
