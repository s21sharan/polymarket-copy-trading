"use client";

import { useRouter } from "next/navigation";
import { useEffect } from "react";
import { useWallet } from "../../providers/WalletContext";
import OnboardingWizard from "../../components/OnboardingWizard";

export default function OnboardPage() {
  const router = useRouter();
  const { eoaAddress, safeAddress, isRestoring } = useWallet();

  // Don't redirect if user is already on onboard page - they're here to set up
  // The dashboard will handle redirecting here if needed
  // We only redirect away if they complete onboarding (handled in OnboardingWizard)

  return (
    <main className="container">
      <OnboardingWizard />
    </main>
  );
}
