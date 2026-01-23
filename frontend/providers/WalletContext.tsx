import { createContext, useContext } from "react";
import { WalletClient } from "viem";
import { JsonRpcSigner } from "ethers";

export type WalletState = {
  eoaAddress?: string;
  safeAddress?: string;
  magicAvailable: boolean;
  isConnecting: boolean;
  isRestoring: boolean;
  walletClient?: WalletClient;
  ethersSigner?: JsonRpcSigner;
  connect: (email?: string) => Promise<void>;
  disconnect: () => Promise<void>;
  refreshSafeAddress: () => Promise<void>;
};

export const WalletContext = createContext<WalletState | undefined>(undefined);

export function useWallet(): WalletState {
  const ctx = useContext(WalletContext);
  if (!ctx) {
    throw new Error("useWallet must be used within WalletProvider");
  }
  return ctx;
}
