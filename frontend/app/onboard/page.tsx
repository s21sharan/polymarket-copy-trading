"use client";

import { useRouter, useSearchParams } from "next/navigation";
import { useWallet } from "@/providers/WalletContext";
import OnboardingWizard from "@/components/OnboardingWizard";

export default function OnboardPage() {
  const router = useRouter();
  const searchParams = useSearchParams();
  const { eoaAddress, safeAddress, isRestoring } = useWallet();
  const skipEmail = searchParams.get("skipEmail") === "true";

  return (
    <main className="min-h-screen bg-[#0a0a0a] dot-pattern max-w-[1100px] mx-auto px-4 sm:px-6 py-8 pb-20">
      <OnboardingWizard skipEmailStep={skipEmail} />
    </main>
  );
}
