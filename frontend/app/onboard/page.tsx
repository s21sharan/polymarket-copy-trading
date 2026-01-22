"use client";

import { useRouter } from "next/navigation";
import { useEffect } from "react";
import { useWallet } from "../../providers/WalletContext";
import OnboardingWizard from "../../components/OnboardingWizard";

export default function OnboardPage() {
  const router = useRouter();
  const { eoaAddress, safeAddress } = useWallet();

  // If already onboarded (has wallet), redirect to dashboard
  useEffect(() => {
    // Simple check - if they have a wallet, assume they're onboarded
    // In production, you'd check for an active relationship
    if (eoaAddress && safeAddress) {
      router.push("/dashboard");
    }
  }, [eoaAddress, safeAddress, router]);

  return (
    <main className="container">
      <OnboardingWizard />
    </main>
  );
}
