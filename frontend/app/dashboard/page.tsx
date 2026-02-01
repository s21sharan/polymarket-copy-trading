"use client";

import { useEffect, useState, useRef } from "react";
import { useRouter, usePathname } from "next/navigation";
import { useWallet } from "../../providers/WalletContext";
import TopNav from "../../components/TopNav";
import PortfolioSummary from "../../components/PortfolioSummary";
import PositionsList from "../../components/PositionsList";
import OrderHistory from "../../components/OrderHistory";
import CopyTradingStatus from "../../components/CopyTradingStatus";
import DepositModal from "../../components/DepositModal";
import { getRelationshipStatus } from "../../lib/api";

export default function DashboardPage() {
  const router = useRouter();
  const pathname = usePathname();
  const { eoaAddress, safeAddress, isRestoring } = useWallet();
  const [relationshipId, setRelationshipId] = useState<string>();
  const [hasRelationship, setHasRelationship] = useState<boolean | null>(null);
  const [isChecking, setIsChecking] = useState(true);
  const [isDepositModalOpen, setIsDepositModalOpen] = useState(false);
  const hasRedirectedRef = useRef(false);

  useEffect(() => {
    // Wait for session restoration to complete before checking
    if (isRestoring) {
      return;
    }

    // Prevent redirect if we're not on the dashboard page anymore
    if (pathname !== "/dashboard") {
      return;
    }

    // Prevent multiple redirects
    if (hasRedirectedRef.current) {
      return;
    }

    // If not connected, redirect to onboard
    if (!eoaAddress || !safeAddress) {
      hasRedirectedRef.current = true;
      router.push("/onboard");
      return;
    }

    // Check for relationship
    const checkRelationship = async () => {
      setIsChecking(true);
      const storedRelationshipId = localStorage.getItem("relationshipId");
      
      if (storedRelationshipId) {
        try {
          // Verify relationship still exists and is valid
          await getRelationshipStatus(storedRelationshipId);
          setRelationshipId(storedRelationshipId);
          setHasRelationship(true);
        } catch (err) {
          // Relationship doesn't exist or is invalid
          console.warn("Stored relationship ID is invalid:", err);
          localStorage.removeItem("relationshipId");
          setHasRelationship(false);
        }
      } else {
        setHasRelationship(false);
      }
      setIsChecking(false);
    };

    checkRelationship();
  }, [eoaAddress, safeAddress, isRestoring, router, pathname]);

  // Show loading while restoring session
  if (isRestoring) {
    return (
      <main className="container">
        <header className="header">
          <div className="brand">
            <h1>Dashboard</h1>
          </div>
          <TopNav />
        </header>
        <section style={{ padding: "2rem", textAlign: "center" }}>
          <p className="muted">Restoring session...</p>
        </section>
      </main>
    );
  }

  if (isChecking) {
    return (
      <main className="container">
        <header className="header">
          <div className="brand">
            <h1>Dashboard</h1>
          </div>
          <TopNav />
        </header>
        <section style={{ padding: "2rem", textAlign: "center" }}>
          <p className="muted">Loading...</p>
        </section>
      </main>
    );
  }

  if (hasRelationship === false) {
    return (
      <main className="container">
        <header className="header">
          <div className="brand">
            <h1>Dashboard</h1>
          </div>
          <TopNav />
        </header>
        <section style={{ padding: "2rem", maxWidth: "600px", margin: "0 auto" }}>
          <div className="card" style={{ textAlign: "center" }}>
            <h2>No Copy Trading Relationship</h2>
            <p className="muted" style={{ marginBottom: "2rem" }}>
              You don't have an active copy trading relationship set up yet.
            </p>
            <button
              className="button"
              onClick={() => {
                hasRedirectedRef.current = true;
                router.push("/onboard");
              }}
            >
              Set Up Copy Trading
            </button>
          </div>
        </section>
      </main>
    );
  }

  return (
    <main className="container">
      <header className="header">
        <div className="brand">
          <h1>Dashboard</h1>
        </div>
        <div style={{ display: "flex", alignItems: "center", gap: "12px" }}>
          <button
            className="deposit-btn"
            onClick={() => setIsDepositModalOpen(true)}
          >
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2">
              <path d="M12 5v14M5 12h14" />
            </svg>
            Deposit
          </button>
          <TopNav />
        </div>
      </header>

      <section className="dashboard-grid">
        <PortfolioSummary relationshipId={relationshipId} />
        <CopyTradingStatus relationshipId={relationshipId} />
        <PositionsList />
        <OrderHistory />
      </section>

      <DepositModal
        isOpen={isDepositModalOpen}
        onClose={() => setIsDepositModalOpen(false)}
      />
    </main>
  );
}
