"use client";

import { useEffect, useState } from "react";

const FALLBACK = 1523;
const POLL_MS = 20_000;

/** Live signup count from /api/user-count, refreshed every 20s. */
export function useUserCount(): number {
  const [count, setCount] = useState(FALLBACK);

  useEffect(() => {
    let alive = true;
    const load = async () => {
      try {
        const res = await fetch("/api/user-count", { cache: "no-store" });
        if (!res.ok) return;
        const data: { count?: number } = await res.json();
        if (alive && typeof data.count === "number") setCount(data.count);
      } catch {
        /* keep last known value */
      }
    };
    load();
    const id = setInterval(load, POLL_MS);
    return () => {
      alive = false;
      clearInterval(id);
    };
  }, []);

  return count;
}
