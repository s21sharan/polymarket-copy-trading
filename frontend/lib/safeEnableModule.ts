/**
 * Enable SessionKeyModule on a Safe wallet using Safe Protocol Kit (ethers v6).
 * Loaded dynamically so ethers v6 + Protocol Kit are only pulled in when enabling the module.
 */

/** Minimal EIP-1193 provider interface so callers can pass ethersSigner.provider?.provider */
export interface EIP1193Provider {
  request(args: { method: string; params?: unknown[] }): Promise<unknown>;
}

export interface EnableModuleOnSafeParams {
  eip1193Provider: EIP1193Provider;
  safeAddress: string;
  moduleAddress: string;
  chainId: number;
}

export interface EnableModuleOnSafeResult {
  hash: string;
}

/**
 * Enables a module on a Safe using Safe Protocol Kit with an ethers v6 signer.
 * For 1-of-1 Safes (e.g. Magic), creates the enable-module tx, signs it, and executes.
 */
export async function enableModuleOnSafe(
  params: EnableModuleOnSafeParams
): Promise<EnableModuleOnSafeResult> {
  const { eip1193Provider, safeAddress, moduleAddress } = params;

  const [ethers6, protocolKit] = await Promise.all([
    import("ethers6"),
    import("@safe-global/protocol-kit"),
  ]);

  const { BrowserProvider } = ethers6;
  const Safe = protocolKit.default;
  const { EthersAdapter, SigningMethod } = protocolKit;

  const provider = new BrowserProvider(eip1193Provider);
  const signer = await provider.getSigner();

  const ethAdapter = new EthersAdapter({
    ethers: ethers6,
    signerOrProvider: signer,
  });

  const safe = await Safe.create({
    ethAdapter,
    safeAddress,
  });

  const safeTransaction = await safe.createEnableModuleTx(moduleAddress);
  const signedSafeTransaction = await safe.signTransaction(
    safeTransaction,
    SigningMethod.ETH_SIGN_TYPED_DATA_V4
  );

  const result = await safe.executeTransaction(signedSafeTransaction);

  const hash =
    result && typeof result === "object" && "transactionResponse" in result
      ? (result as { transactionResponse: { hash?: string } }).transactionResponse
          ?.hash
      : undefined;

  if (!hash) {
    throw new Error(
      "Enable module transaction was sent but no transaction hash was returned."
    );
  }

  return { hash };
}
