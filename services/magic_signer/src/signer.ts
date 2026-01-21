import { Magic } from "magic-sdk";
import { Magic as MagicAdmin } from "@magic-sdk/admin";
import { providers } from "ethers";
import { Config } from "./config";

// Cache Magic instances per EOA to avoid re-initialization
const magicInstances = new Map<string, Magic>();
let magicAdminInstance: MagicAdmin | null = null;
const signerCache = new Map<string, providers.JsonRpcSigner>();

/**
 * Get or create a Magic instance for signing.
 * Uses the publishable API key to create a Magic SDK instance.
 */
function getMagicInstance(config: Config): Magic {
  const cacheKey = "default";
  
  if (!magicInstances.has(cacheKey)) {
    const magic = new Magic(config.magicPublishableKey, {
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
 * Get or create Magic Admin instance for token validation.
 */
async function getMagicAdminInstance(config: Config): Promise<MagicAdmin | null> {
  if (!config.magicSecretKey) {
    return null;
  }
  
  // Magic Admin SDK needs to be initialized
  // Note: This is a singleton, so we initialize once
  if (!magicAdminInstance) {
    const admin = await MagicAdmin.init(config.magicSecretKey);
    magicAdminInstance = admin;
    return admin;
  }
  
  return magicAdminInstance;
}

/**
 * Get an ethers signer for a given EOA address.
 * This uses Magic's RPC provider to create a signer.
 * 
 * IMPORTANT: Magic SDK requires user authentication to sign.
 * For backend use, you need to either:
 * 1. Pass a DID token from the frontend and validate it
 * 2. Use Magic's RPC endpoint directly with proper authentication
 * 
 * This function assumes the Magic instance is already authenticated
 * (which won't work for backend-only use). See signTypedDataWithToken
 * for a better approach.
 */
export async function getSignerForEoa(
  config: Config,
  eoaAddress: string,
  didToken?: string
): Promise<providers.JsonRpcSigner> {
  // Check cache first
  const cacheKey = `${eoaAddress}:${didToken || 'no-token'}`;
  if (signerCache.has(cacheKey)) {
    return signerCache.get(cacheKey)!;
  }

  const magic = getMagicInstance(config);
  
  // If DID token is provided, validate it (optional but recommended)
  if (didToken && config.magicSecretKey) {
    const admin = await getMagicAdminInstance(config);
    if (admin) {
      try {
        await admin.token.validate(didToken);
        const publicAddress = admin.token.getPublicAddress(didToken);
        if (publicAddress.toLowerCase() !== eoaAddress.toLowerCase()) {
          throw new Error(`DID token address ${publicAddress} does not match EOA ${eoaAddress}`);
        }
      } catch (error) {
        throw new Error(`Invalid DID token: ${error}`);
      }
    }
  }
  
  // Create ethers provider from Magic's RPC provider
  const ethersProvider = new providers.Web3Provider(
    magic.rpcProvider as unknown as providers.ExternalProvider,
    "any"
  );

  // Get signer for the EOA address
  // Note: This will only work if Magic SDK is authenticated
  // For backend, we may need to use Magic's RPC endpoint directly
  const signer = ethersProvider.getSigner(eoaAddress);

  // Cache the signer
  signerCache.set(cacheKey, signer);

  return signer;
}

/**
 * Sign EIP-712 typed data using Magic SDK.
 * 
 * @param config - Magic configuration
 * @param eoaAddress - The Magic EOA address to sign with
 * @param typedData - EIP-712 typed data to sign
 * @param didToken - Optional DID token from frontend for authentication
 */
export async function signTypedData(
  config: Config,
  eoaAddress: string,
  typedData: {
    domain: any;
    types: any;
    message: any;
  },
  didToken?: string
): Promise<string> {
  const signer = await getSignerForEoa(config, eoaAddress, didToken);

  // Use ethers.js _signTypedData method
  // This internally calls eth_signTypedData_v4 on the RPC provider
  // Note: This requires Magic SDK to be authenticated
  // If this fails, you may need to use Magic's RPC endpoint directly
  try {
    const signature = await signer._signTypedData(
      typedData.domain,
      typedData.types,
      typedData.message
    );
    return signature;
  } catch (error: any) {
    throw new Error(
      `Failed to sign typed data: ${error.message}. ` +
      `Make sure Magic SDK is authenticated or use DID token for backend signing.`
    );
  }
}
