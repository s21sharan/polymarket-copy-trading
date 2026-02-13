"use client";

import Link from "next/link";
import { usePathname, useRouter } from "next/navigation";
import { useWallet } from "../providers/WalletContext";

const links = [
  { href: "/dashboard", label: "Dashboard" },
  { href: "/leader", label: "Leader" },
  { href: "/settings", label: "Settings" },
  { href: "/admin/mock", label: "Admin" },
];

export default function TopNav() {
  const pathname = usePathname();
  const router = useRouter();
  const { eoaAddress, disconnect } = useWallet();

  const handleLogout = async () => {
    if (confirm("Are you sure you want to sign out?")) {
      await disconnect();
      // Clear any cached data
      localStorage.removeItem("relationshipId");
      localStorage.removeItem("polymarket.copytrader.creds");
      router.push("/");
    }
  };

  return (
    <nav className="nav">
      {links.map((link) => {
        const isActive = pathname === link.href;
        return (
          <Link
            key={link.href}
            href={link.href}
            className={isActive ? "active" : undefined}
          >
            {link.label}
          </Link>
        );
      })}
      {eoaAddress && (
        <button
          onClick={handleLogout}
          className="button"
          style={{ marginLeft: "auto", fontSize: "14px", padding: "8px 16px" }}
        >
          Sign Out
        </button>
      )}
    </nav>
  );
}
