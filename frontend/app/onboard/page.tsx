"use client";

import { Suspense } from "react";
import { useRouter, useSearchParams } from "next/navigation";
import { useWallet } from "@/providers/WalletContext";
import OnboardingWizard from "@/components/OnboardingWizard";

function OnboardPageContent() {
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

export default function OnboardPage() {
  return (
    <Suspense fallback={null}>
      <OnboardPageContent />
    </Suspense>
  );
}
