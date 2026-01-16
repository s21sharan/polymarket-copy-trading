"use client";

import { useCallback, useMemo, useState } from "react";
import { providers } from "ethers";
import { createWalletClient, custom, WalletClient } from "viem";
import { polygon } from "viem/chains";
import { deriveSafe } from "@polymarket/builder-relayer-client/dist/builder/derive";
import { getContractConfig } from "@polymarket/builder-relayer-client/dist/config";
import getMagic, { POLYGON_RPC_URL } from "../lib/magic";
import { WalletContext } from "./WalletContext";

export default function WalletProvider({ children }: { children: React.ReactNode }) {
  const [eoaAddress, setEoaAddress] = useState<string>();
  const [safeAddress, setSafeAddress] = useState<string>();
  const [walletClient, setWalletClient] = useState<WalletClient>();
  const [ethersSigner, setEthersSigner] = useState<providers.JsonRpcSigner>();
  const [isConnecting, setIsConnecting] = useState(false);

  const magicAvailable = useMemo(() => !!getMagic(), []);

  const connect = useCallback(async () => {
    const magic = getMagic();
    if (!magic) return;
    setIsConnecting(true);
    try {
      await magic.wallet.connectWithUI();
      const userInfo = await magic.user.getInfo();
      if (userInfo?.publicAddress) {
        setEoaAddress(userInfo.publicAddress);
      }

      const viemClient = createWalletClient({
        chain: polygon,
        transport: custom(magic.rpcProvider),
      });
      setWalletClient(viemClient);

      const ethersProvider = new providers.Web3Provider(
        magic.rpcProvider as unknown as providers.ExternalProvider,
        "any"
      );
      setEthersSigner(ethersProvider.getSigner());

      if (userInfo?.publicAddress) {
        const config = getContractConfig(polygon.id);
        const derived = deriveSafe(
          userInfo.publicAddress,
          config.SafeContracts.SafeFactory
        );
        setSafeAddress(derived);
      }
    } finally {
      setIsConnecting(false);
    }
  }, []);

  const disconnect = useCallback(async () => {
    const magic = getMagic();
    if (!magic) return;
    await magic.user.logout();
    setEoaAddress(undefined);
    setSafeAddress(undefined);
    setWalletClient(undefined);
    setEthersSigner(undefined);
  }, []);

  const refreshSafeAddress = useCallback(async () => {
    if (!eoaAddress) return;
    const config = getContractConfig(polygon.id);
    const derived = deriveSafe(eoaAddress, config.SafeContracts.SafeFactory);
    setSafeAddress(derived);
  }, [eoaAddress]);

  const value = useMemo(
    () => ({
      eoaAddress,
      safeAddress,
      magicAvailable,
      isConnecting,
      walletClient,
      ethersSigner,
      connect,
      disconnect,
      refreshSafeAddress,
    }),
    [
      eoaAddress,
      safeAddress,
      magicAvailable,
      isConnecting,
      walletClient,
      ethersSigner,
      connect,
      disconnect,
      refreshSafeAddress,
    ]
  );

  return <WalletContext.Provider value={value}>{children}</WalletContext.Provider>;
}
