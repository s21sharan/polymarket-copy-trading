"use client";

import { useEffect, useState } from "react";
import { useRouter } from "next/navigation";
import { useWallet } from "../../providers/WalletContext";
import TopNav from "../../components/TopNav";
import PortfolioSummary from "../../components/PortfolioSummary";
import PositionsList from "../../components/PositionsList";
import OrderHistory from "../../components/OrderHistory";
import CopyTradingStatus from "../../components/CopyTradingStatus";

export default function DashboardPage() {
  const router = useRouter();
  const { eoaAddress, safeAddress } = useWallet();
  const [relationshipId, setRelationshipId] = useState<string>();

  useEffect(() => {
    // If not connected, redirect to onboard
    if (!eoaAddress || !safeAddress) {
      router.push("/onboard");
      return;
    }

    // TODO: Fetch relationship ID from API or localStorage
    // For now, we'll try to get it from localStorage if it was stored during onboarding
    const storedRelationshipId = localStorage.getItem("relationshipId");
    if (storedRelationshipId) {
      setRelationshipId(storedRelationshipId);
    }
  }, [eoaAddress, safeAddress, router]);

  return (
    <main className="container">
      <header className="header">
        <div className="brand">
          <h1>Dashboard</h1>
        </div>
        <TopNav />
      </header>

      <section className="dashboard-grid">
        <PortfolioSummary relationshipId={relationshipId} />
        <CopyTradingStatus relationshipId={relationshipId} />
        <PositionsList />
        <OrderHistory />
      </section>
    </main>
  );
}
