"use client";

interface SparklineProps {
  seed?: string;
  w?: number;
  h?: number;
  color?: string;
  fill?: boolean;
  up?: boolean;
  stroke?: number;
  className?: string;
}

function seeded(seed: string) {
  let h = 2166136261;
  for (let i = 0; i < seed.length; i++) {
    h ^= seed.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return () => {
    h = Math.imul(h ^ (h >>> 15), 2246822507);
    h = Math.imul(h ^ (h >>> 13), 3266489909);
    h ^= h >>> 16;
    return ((h >>> 0) % 10000) / 10000;
  };
}

export default function Sparkline({
  seed = "s",
  w = 120,
  h = 40,
  color = "var(--lime)",
  fill = true,
  up = true,
  stroke = 2,
  className = "",
}: SparklineProps) {
  const rnd = seeded(seed);
  const N = 32;
  const pts: [number, number][] = [];
  let v = 0.5 + rnd() * 0.2;
  for (let i = 0; i < N; i++) {
    const drift = up ? 0.018 : -0.015;
    v = Math.max(0.06, Math.min(0.94, v + drift + (rnd() - 0.5) * 0.14));
    pts.push([(i / (N - 1)) * w, h - v * h]);
  }
  const d = pts
    .map((p, i) => (i === 0 ? `M ${p[0]},${p[1]}` : `L ${p[0]},${p[1]}`))
    .join(" ");
  const dArea = d + ` L ${w},${h} L 0,${h} Z`;
  return (
    <svg width={w} height={h} viewBox={`0 0 ${w} ${h}`} className={className}>
      {fill && <path d={dArea} fill={color} opacity="0.12" />}
      <path
        d={d}
        stroke={color}
        strokeWidth={stroke}
        fill="none"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}
