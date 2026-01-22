"use client";

import { useRouter } from "next/navigation";

export default function LandingPage() {
  const router = useRouter();

  return (
    <main className="landing">
      <div className="hero">
        <h1 className="hero-title">Copy Trade on Polymarket</h1>
        <p className="hero-subtitle">
          Automatically mirror top traders' positions
        </p>
        <button
          className="button hero-cta"
          onClick={() => router.push("/onboard")}
        >
          Get Started
        </button>
      </div>
      <footer className="footer">
        <p>Start copying trades in minutes</p>
      </footer>
    </main>
  );
}
