"use client";

import { useEffect, useState, useRef } from "react";
import { useRouter, usePathname } from "next/navigation";
import { useWallet } from "@/providers/WalletContext";
import PortfolioHero from "@/components/PortfolioHero";
import PositionsList from "@/components/PositionsList";
import OrderHistory from "@/components/OrderHistory";
import { getRelationshipStatus } from "@/lib/api";

export default function DashboardOverviewPage() {
  const router = useRouter();
  const pathname = usePathname();
  const { eoaAddress, safeAddress, isRestoring } = useWallet();
  const [relationshipId, setRelationshipId] = useState<string>();
  const [hasRelationship, setHasRelationship] = useState<boolean | null>(null);
  const [isChecking, setIsChecking] = useState(true);
  const hasRedirectedRef = useRef(false);

  useEffect(() => {
    if (isRestoring) return;
    if (pathname !== "/dashboard") return;
    if (hasRedirectedRef.current) return;
    if (!eoaAddress || !safeAddress) return;

    const checkRelationship = async () => {
      setIsChecking(true);
      const storedRelationshipId = localStorage.getItem("relationshipId");
      if (storedRelationshipId) {
        try {
          await getRelationshipStatus(storedRelationshipId);
          setRelationshipId(storedRelationshipId);
          setHasRelationship(true);
        } catch {
          localStorage.removeItem("relationshipId");
          setHasRelationship(false);
        }
      } else {
        setHasRelationship(false);
      }
      setIsChecking(false);
    };
    checkRelationship();
  }, [eoaAddress, safeAddress, isRestoring, pathname]);

  if (isChecking) {
    return (
      <div className="space-y-10">
        <div className="animate-pulse">
          <div className="h-4 w-24 bg-[#262626] rounded mb-3" />
          <div className="h-12 w-40 bg-[#262626] rounded" />
          <div className="h-5 w-28 bg-[#262626] rounded mt-4" />
        </div>
        <div className="h-6 w-32 bg-[#262626] rounded mb-4" />
        <div className="space-y-0 divide-y divide-[#262626]">
          {[1, 2, 3].map((i) => (
            <div key={i} className="h-16 bg-transparent" />
          ))}
        </div>
      </div>
    );
  }

  if (hasRelationship === false) {
    return (
      <div className="flex flex-col items-center justify-center py-16 px-4 text-center">
        <p className="text-[#a3a3a3] text-base mb-2">No copy trading set up</p>
        <p className="text-[#737373] text-sm mb-8 max-w-xs">
          Set up a leader in Trade or finish onboarding.
        </p>
        <div className="flex flex-col sm:flex-row gap-3 w-full sm:w-auto">
          <button
            type="button"
            onClick={() => router.push("/dashboard/trade")}
            className="h-12 px-6 rounded-full bg-[#22c55e] text-[#0a0a0a] font-semibold text-sm hover:bg-[#1ea34e] transition-colors"
          >
            Set up in Trade
          </button>
          <button
            type="button"
            onClick={() => {
              hasRedirectedRef.current = true;
              router.push("/onboard");
            }}
            className="h-12 px-6 rounded-full border border-[#404040] text-[#fafafa] font-medium text-sm hover:bg-[#262626] transition-colors"
          >
            Onboarding
          </button>
        </div>
      </div>
    );
  }

  return (
    <div className="space-y-10">
      <PortfolioHero relationshipId={relationshipId} />
      <PositionsList />
      <OrderHistory />
    </div>
  );
}
