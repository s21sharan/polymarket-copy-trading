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

export interface AuthorizeSessionKeyOnSafeParams {
  eip1193Provider: EIP1193Provider;
  safeAddress: string;
  moduleAddress: string;
  /** Encoded authorizeSessionKey(sessionKey, policyHash, expiry) calldata (0x-prefixed hex). */
  callData: string;
  chainId: number;
}

/**
 * Executes the SessionKeyModule.authorizeSessionKey call via the Safe using Protocol Kit.
 * Creates a Safe tx (to module, data = callData), signs it with the owner, executes.
 * Fixes GS020 (invalid signature) when the EOA calls execTransaction with empty sigs.
 */
export async function authorizeSessionKeyOnSafe(
  params: AuthorizeSessionKeyOnSafeParams
): Promise<EnableModuleOnSafeResult> {
  const { eip1193Provider, safeAddress, moduleAddress, callData } = params;

  const [ethers6, protocolKit] = await Promise.all([
    import("ethers6"),
    import("@safe-global/protocol-kit"),
  ]);

  const Safe = protocolKit.default;
  const { EthersAdapter, SigningMethod } = protocolKit;
  const { BrowserProvider } = ethers6;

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

  const { OperationType } = await import("@safe-global/safe-core-sdk-types");
  const safeTransaction = await safe.createTransaction({
    transactions: [
      {
        to: moduleAddress,
        value: "0",
        data: callData,
        operation: OperationType.Call,
      },
    ],
  });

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
      "Authorize session key transaction was sent but no transaction hash was returned."
    );
  }

  return { hash };
}
