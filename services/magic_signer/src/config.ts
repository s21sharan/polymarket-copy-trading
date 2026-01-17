import dotenv from "dotenv";

dotenv.config();

export interface Config {
  magicApiKey: string;
  polygonRpcUrl: string;
  port: number;
}

export function getConfig(): Config {
  const magicApiKey = process.env.MAGIC_API_KEY;
  if (!magicApiKey) {
    throw new Error("MAGIC_API_KEY environment variable is required");
  }

  const polygonRpcUrl =
    process.env.POLYGON_RPC_URL || "https://polygon-rpc.com";

  const port = parseInt(process.env.PORT || "3001", 10);

  return {
    magicApiKey,
    polygonRpcUrl,
    port,
  };
}
