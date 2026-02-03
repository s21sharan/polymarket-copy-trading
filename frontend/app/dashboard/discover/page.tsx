"use client";

import { useState, useEffect } from "react";
import { getLeaders, type Leader } from "@/lib/api";

export default function DiscoverPage() {
  const [leaders, setLeaders] = useState<Leader[]>([]);
  const [isLoading, setIsLoading] = useState(true);
  const [error, setError] = useState<string>();

  useEffect(() => {
    getLeaders()
      .then(setLeaders)
      .catch((err) => setError(err instanceof Error ? err.message : "Failed to load leaders"))
      .finally(() => setIsLoading(false));
  }, []);

  return (
    <div className="space-y-8">
      <div>
        <h1 className="text-[#fafafa] font-semibold text-xl">Discover</h1>
        <p className="text-[#737373] text-sm mt-1">
          Leaders you can copy. More coming soon.
        </p>
      </div>

      {error && (
        <p className="text-[#ef4444] text-sm">{error}</p>
      )}

      {isLoading && (
        <div className="rounded-xl border border-[#262626] bg-[#141414] divide-y divide-[#262626]">
          {[1, 2, 3, 4].map((i) => (
            <div key={i} className="py-5 px-4 animate-pulse flex justify-between items-center">
              <div className="h-4 w-28 bg-[#262626] rounded" />
              <div className="h-5 w-14 bg-[#262626] rounded-full" />
            </div>
          ))}
        </div>
      )}

      {!isLoading && leaders.length === 0 && (
        <div className="rounded-xl border border-[#262626] bg-[#141414] py-16 px-4 text-center">
          <p className="text-[#737373] text-sm">No leaders yet. Check back later or add one in Trade.</p>
        </div>
      )}

      {!isLoading && leaders.length > 0 && (
        <div className="rounded-xl border border-[#262626] overflow-hidden bg-[#141414]">
          {leaders.map((leader) => (
            <div
              key={leader.id}
              className="flex items-center justify-between py-4 px-4 border-b border-[#262626] last:border-b-0"
            >
              <div className="min-w-0">
                <p className="text-[#fafafa] font-medium text-sm">
                  {leader.display_name || "Leader"}
                </p>
                <p className="text-[#737373] text-xs font-mono truncate mt-0.5">
                  {leader.leader_proxy_addr}
                </p>
              </div>
              {leader.is_active && (
                <span className="shrink-0 text-[#22c55e] text-xs font-semibold">Active</span>
              )}
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
