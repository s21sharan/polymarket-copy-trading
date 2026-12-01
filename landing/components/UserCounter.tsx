"use client";

import { useEffect, useRef, useState } from "react";

const POLL_MS = 20_000;

function useAnimatedNumber(target: number) {
  const [value, setValue] = useState(target);
  const from = useRef(target);
  useEffect(() => {
    const start = performance.now();
    const begin = from.current;
    const diff = target - begin;
    if (diff === 0) return;
    let raf = 0;
    const tick = (now: number) => {
      const t = Math.min(1, (now - start) / 900);
      const eased = 1 - Math.pow(1 - t, 3);
      setValue(Math.round(begin + diff * eased));
      if (t < 1) raf = requestAnimationFrame(tick);
      else from.current = target;
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, [target]);
  return value;
}

export default function UserCounter({ initial }: { initial: number }) {
  const [count, setCount] = useState(initial);
  const [bumped, setBumped] = useState(false);
  const shown = useAnimatedNumber(count);

  useEffect(() => {
    let alive = true;
    const poll = async () => {
      try {
        const res = await fetch("/api/users", { cache: "no-store" });
        if (!res.ok) return;
        const data: { count: number } = await res.json();
        if (!alive) return;
        setCount((prev) => {
          if (data.count > prev) {
            setBumped(true);
            setTimeout(() => setBumped(false), 1200);
          }
          return data.count;
        });
      } catch {
        /* keep last known value */
      }
    };
    const id = setInterval(poll, POLL_MS);
    return () => {
      alive = false;
      clearInterval(id);
    };
  }, []);

  return (
    <div className={`counter ${bumped ? "counter--bump" : ""}`} aria-live="polite">
      <span className="counter__dot" aria-hidden />
      <span className="counter__num">{shown.toLocaleString("en-US")}</span>
      <span className="counter__label">traders have signed up</span>
    </div>
  );
}
