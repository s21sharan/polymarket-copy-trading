"use client";

import { useEffect, useRef } from "react";
import Link from "next/link";
import { useRouter, usePathname } from "next/navigation";
import { useWallet } from "@/providers/WalletContext";
import DepositModal from "@/components/DepositModal";
import { cn } from "@/lib/utils";
import { LayoutDashboard, Compass, ArrowLeftRight, Settings, LogOut } from "lucide-react";
import { useState } from "react";

const tabs = [
  { href: "/dashboard", label: "Home", icon: LayoutDashboard },
  { href: "/dashboard/discover", label: "Discover", icon: Compass },
  { href: "/dashboard/trade", label: "Trade", icon: ArrowLeftRight },
  { href: "/dashboard/settings", label: "Account", icon: Settings },
];

export default function DashboardLayout({
  children,
}: {
  children: React.ReactNode;
}) {
  const router = useRouter();
  const pathname = usePathname();
  const { eoaAddress, safeAddress, isRestoring, disconnect } = useWallet();
  const [isDepositModalOpen, setIsDepositModalOpen] = useState(false);
  const hasRedirectedRef = useRef(false);

  useEffect(() => {
    if (isRestoring) return;
    if (!pathname?.startsWith("/dashboard")) return;
    if (hasRedirectedRef.current) return;
    if (!eoaAddress || !safeAddress) {
      hasRedirectedRef.current = true;
      router.push("/start");
    }
  }, [eoaAddress, safeAddress, isRestoring, router, pathname]);

  const handleLogout = async () => {
    if (confirm("Are you sure you want to sign out?")) {
      await disconnect();
      localStorage.removeItem("relationshipId");
      localStorage.removeItem("polymarket.copytrader.creds");
      router.push("/");
    }
  };

  if (isRestoring) {
    return (
      <div className="min-h-screen flex items-center justify-center bg-[#0a0a0a]">
        <p className="text-[#a3a3a3] text-sm">Restoring session...</p>
      </div>
    );
  }

  if (!eoaAddress || !safeAddress) {
    return null;
  }

  return (
    <div className="bg-[#0a0a0a] flex flex-col h-fit">
      {/* Minimal top bar */}
      <header className="sticky top-0 z-50 flex items-center justify-between h-14 px-4 border-b border-[#262626] bg-[#0a0a0a]/95 backdrop-blur shrink-0">
        <span className="font-display text-[#fafafa] font-semibold text-lg tracking-tight">Copy</span>
        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => setIsDepositModalOpen(true)}
            className="h-9 px-4 rounded-full bg-[#C8956C] text-[#0a0a0a] font-semibold text-sm hover:bg-[#D4A97E] transition-colors"
          >
            Deposit
          </button>
          <button
            type="button"
            onClick={handleLogout}
            className="h-9 w-9 rounded-full flex items-center justify-center text-[#a3a3a3] hover:bg-[#262626] hover:text-[#fafafa] transition-colors"
            aria-label="Sign out"
          >
            <LogOut className="size-4" />
          </button>
        </div>
      </header>

      {/* Tab bar - Robinhood bottom-nav style, placed under header for web */}
      <nav className="sticky top-14 z-40 flex border-b border-[#262626] bg-[#0a0a0a] shrink-0">
        {tabs.map((tab) => {
          const isActive =
            tab.href === "/dashboard"
              ? pathname === "/dashboard"
              : pathname?.startsWith(tab.href);
          const Icon = tab.icon;
          return (
            <Link
              key={tab.href}
              href={tab.href}
              className={cn(
                "flex-1 flex flex-col items-center justify-center gap-1 py-3 text-xs font-medium transition-colors min-w-0",
                isActive ? "text-[#C8956C]" : "text-[#737373] hover:text-[#a3a3a3]"
              )}
            >
              <Icon className="size-5 shrink-0" strokeWidth={isActive ? 2.5 : 2} />
              <span>{tab.label}</span>
            </Link>
          );
        })}
      </nav>

      {/* Main content - no min-height so short tabs don't scroll */}
      <main className="max-w-2xl w-full mx-auto px-4 py-6 pb-8">
        {children}
      </main>

      <DepositModal
        isOpen={isDepositModalOpen}
        onClose={() => setIsDepositModalOpen(false)}
      />
    </div>
  );
}
