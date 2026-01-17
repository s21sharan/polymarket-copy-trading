import { Magic } from "magic-sdk";
import { providers } from "ethers";
import { Config } from "./config";

// Cache Magic instances per EOA to avoid re-initialization
const magicInstances = new Map<string, Magic>();
const signerCache = new Map<string, providers.JsonRpcSigner>();

/**
 * Get or create a Magic instance for a given EOA address.
 * Note: Magic SDK requires user authentication, so this approach
 * assumes the EOA is already authenticated via Magic.
 * For backend use, we'll need to handle authentication differently.
 */
function getMagicInstance(config: Config): Magic {
  // For now, use a single Magic instance
  // In production, you may need to handle per-user authentication
  const cacheKey = "default";
  
  if (!magicInstances.has(cacheKey)) {
    const magic = new Magic(config.magicApiKey, {
      network: {
        rpcUrl: config.polygonRpcUrl,
        chainId: 137, // Polygon
      },
    });
    magicInstances.set(cacheKey, magic);
  }
  
  return magicInstances.get(cacheKey)!;
}

/**
 * Get an ethers signer for a given EOA address.
 * This uses Magic's RPC provider to create a signer.
 */
export async function getSignerForEoa(
  config: Config,
  eoaAddress: string
): Promise<providers.JsonRpcSigner> {
  // Check cache first
  if (signerCache.has(eoaAddress)) {
    return signerCache.get(eoaAddress)!;
  }

  const magic = getMagicInstance(config);
  
  // Create ethers provider from Magic's RPC provider
  const ethersProvider = new providers.Web3Provider(
    magic.rpcProvider as unknown as providers.ExternalProvider,
    "any"
  );

  // Get signer for the EOA address
  // Note: This assumes the EOA is controlled by Magic
  // In practice, Magic manages the keys, so we use the provider's signer
  const signer = ethersProvider.getSigner(eoaAddress);

  // Cache the signer
  signerCache.set(eoaAddress, signer);

  return signer;
}

/**
 * Sign EIP-712 typed data using Magic SDK.
 */
export async function signTypedData(
  config: Config,
  eoaAddress: string,
  typedData: {
    domain: any;
    types: any;
    message: any;
  }
): Promise<string> {
  const signer = await getSignerForEoa(config, eoaAddress);

  // Use ethers.js _signTypedData method
  // This internally calls eth_signTypedData_v4 on the RPC provider
  const signature = await signer._signTypedData(
    typedData.domain,
    typedData.types,
    typedData.message
  );

  return signature;
}
