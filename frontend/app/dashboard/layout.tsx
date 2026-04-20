"use client";

import { useEffect, useRef } from "react";
import Link from "next/link";
import { useRouter, usePathname } from "next/navigation";
import { useWallet } from "@/providers/WalletContext";
import DepositModal from "@/components/DepositModal";
import LogoWordmark from "@/components/polyvest/LogoWordmark";
import Avatar from "@/components/polyvest/Avatar";
import { cn } from "@/lib/utils";
import { LogOut, Compass, Settings } from "lucide-react";
import { useState } from "react";

const tabs = [
  { href: "/dashboard", label: "Dashboard" },
  { href: "/dashboard/leaders", label: "Leaders" },
  { href: "/dashboard/trade", label: "Copy Setup" },
  { href: "/dashboard/discover", label: "Discover" },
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
      <div className="min-h-screen flex items-center justify-center bg-[var(--ink)]">
        <p className="text-[var(--mute)] text-sm">Restoring session...</p>
      </div>
    );
  }

  if (!eoaAddress || !safeAddress) {
    return null;
  }

  const truncatedAddress = safeAddress
    ? `${safeAddress.slice(0, 6)}...${safeAddress.slice(-4)}`
    : "";

  return (
    <div className="bg-[var(--ink)] flex flex-col min-h-screen">
      {/* Top header */}
      <header className="sticky top-0 z-50 flex items-center justify-between h-16 px-6 border-b border-[var(--line)] bg-[var(--ink)]/95 backdrop-blur shrink-0">
        {/* Left: Logo */}
        <Link href="/dashboard">
          <LogoWordmark size="md" />
        </Link>

        {/* Center: Pill nav */}
        <nav className="hidden sm:flex items-center gap-1 px-2 py-1.5 rounded-full border border-[var(--line)] bg-[var(--ink-2)]">
          {tabs.map((tab) => {
            const isActive =
              tab.href === "/dashboard"
                ? pathname === "/dashboard"
                : pathname?.startsWith(tab.href);
            return (
              <Link
                key={tab.href}
                href={tab.href}
                className={cn(
                  "px-4 py-1.5 rounded-full text-sm font-medium transition-all",
                  isActive
                    ? "bg-[var(--lime)] text-[var(--ink)]"
                    : "text-[var(--mute)] hover:text-[var(--text)]"
                )}
              >
                {tab.label}
              </Link>
            );
          })}
          <button
            type="button"
            onClick={() => setIsDepositModalOpen(true)}
            className="px-4 py-1.5 rounded-full text-sm font-medium text-[var(--mute)] hover:text-[var(--text)] transition-all"
          >
            Deposit
          </button>
        </nav>

        {/* Right: Address + Settings + Logout */}
        <div className="flex items-center gap-3">
          <div className="hidden md:flex items-center gap-2 px-3 py-1.5 rounded-full border border-[var(--line)] bg-[var(--ink-2)]">
            <Avatar seed={safeAddress || "default"} size={22} />
            <span className="text-xs font-mono text-[var(--mute)]">
              {truncatedAddress}
            </span>
          </div>
          <Link
            href="/dashboard/settings"
            className="h-8 w-8 rounded-full flex items-center justify-center text-[var(--mute)] hover:bg-[var(--ink-3)] hover:text-[var(--text)] transition-colors"
          >
            <Settings className="size-4" />
          </Link>
          <button
            type="button"
            onClick={handleLogout}
            className="h-8 w-8 rounded-full flex items-center justify-center text-[var(--mute)] hover:bg-[var(--ink-3)] hover:text-[var(--text)] transition-colors"
            aria-label="Sign out"
          >
            <LogOut className="size-4" />
          </button>
        </div>
      </header>

      {/* Mobile nav */}
      <nav className="sm:hidden sticky top-16 z-40 flex items-center gap-1 px-3 py-2 border-b border-[var(--line)] bg-[var(--ink)] overflow-x-auto">
        {tabs.map((tab) => {
          const isActive =
            tab.href === "/dashboard"
              ? pathname === "/dashboard"
              : pathname?.startsWith(tab.href);
          return (
            <Link
              key={tab.href}
              href={tab.href}
              className={cn(
                "px-3 py-1.5 rounded-full text-xs font-medium whitespace-nowrap transition-all",
                isActive
                  ? "bg-[var(--lime)] text-[var(--ink)]"
                  : "text-[var(--mute)] border border-[var(--line)]"
              )}
            >
              {tab.label}
            </Link>
          );
        })}
        <button
          type="button"
          onClick={() => setIsDepositModalOpen(true)}
          className="px-3 py-1.5 rounded-full text-xs font-medium whitespace-nowrap text-[var(--lime)] border border-[var(--lime)]/30"
        >
          Deposit
        </button>
      </nav>

      {/* Main content */}
      <main className="max-w-5xl w-full mx-auto px-4 sm:px-6 py-8 pb-12 flex-1">
        {children}
      </main>

      <DepositModal
        isOpen={isDepositModalOpen}
        onClose={() => setIsDepositModalOpen(false)}
      />
    </div>
  );
}
