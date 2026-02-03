"use client";

import { useEffect } from "react";
import { useRouter } from "next/navigation";

export default function LeaderRedirectPage() {
  const router = useRouter();
  useEffect(() => {
    router.replace("/dashboard/discover");
  }, [router]);
  return (
    <main className="min-h-screen flex items-center justify-center">
      <p className="text-muted-foreground text-sm">Redirecting to Discover...</p>
    </main>
  );
}
