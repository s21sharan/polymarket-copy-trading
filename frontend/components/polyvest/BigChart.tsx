"use client";

interface BigChartProps {
  seed?: string;
  h?: number;
  color?: string;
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

export default function BigChart({
  seed = "main",
  h = 260,
  color = "var(--lime)",
  className = "",
}: BigChartProps) {
  const rnd = seeded(seed);
  const N = 80;
  const pts: [number, number][] = [];
  let v = 0.35 + rnd() * 0.1;
  for (let i = 0; i < N; i++) {
    v = Math.max(0.1, Math.min(0.95, v + 0.008 + (rnd() - 0.48) * 0.09));
    pts.push([(i / (N - 1)) * 1000, 100 - v * 100]);
  }
  const d = pts
    .map((p, i) => (i === 0 ? `M ${p[0]},${p[1]}` : `L ${p[0]},${p[1]}`))
    .join(" ");
  // volume bars
  const bars: JSX.Element[] = [];
  for (let i = 0; i < 40; i++) {
    const bh = 10 + rnd() * 50;
    bars.push(
      <rect
        key={i}
        x={i * 25 + 2}
        y={100 - bh * 0.4}
        width={16}
        height={bh * 0.4}
        fill="#2a2a27"
        opacity="0.7"
      />
    );
  }
  // cursor point
  const cursorIdx = Math.floor(N * 0.62);
  const cp = pts[cursorIdx];
  return (
    <svg
      viewBox="0 0 1000 100"
      preserveAspectRatio="none"
      style={{ width: "100%", height: h, display: "block" }}
      className={className}
    >
      {bars}
      <path d={d + ` L 1000,100 L 0,100 Z`} fill={color} opacity="0.10" />
      <path
        d={d}
        stroke={color}
        strokeWidth="1.4"
        fill="none"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      <line
        x1={cp[0]}
        y1="0"
        x2={cp[0]}
        y2="100"
        stroke={color}
        strokeWidth="0.5"
        strokeDasharray="2 3"
        opacity="0.5"
      />
      <circle cx={cp[0]} cy={cp[1]} r="3" fill={color} />
      <circle cx={cp[0]} cy={cp[1]} r="7" fill={color} opacity="0.18" />
    </svg>
  );
}
