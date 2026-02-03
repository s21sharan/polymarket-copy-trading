"use client";

import { useRouter } from "next/navigation";

export default function LandingPage() {
  const router = useRouter();

  return (
    <main className="min-h-screen bg-[#0a0a0a] flex flex-col justify-center items-center px-4 py-24">
      <div className="max-w-md w-full text-center space-y-8">
        <h1 className="text-[#fafafa] text-4xl font-semibold tracking-tight sm:text-5xl">
          Copy trade on Polymarket
        </h1>
        <p className="text-[#a3a3a3] text-lg">
          Mirror top traders automatically.
        </p>
        <button
          type="button"
          onClick={() => router.push("/onboard")}
          className="w-full sm:w-auto min-w-[200px] h-14 px-8 rounded-full bg-[#22c55e] text-[#0a0a0a] font-semibold text-base hover:bg-[#1ea34e] transition-colors"
        >
          Get started
        </button>
      </div>
      <footer className="mt-20 text-[#737373] text-sm">
        Start copying trades in minutes
      </footer>
    </main>
  );
}
