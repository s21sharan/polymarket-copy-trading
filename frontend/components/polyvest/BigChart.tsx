"use client";

import type { PortfolioHistoryPoint } from "@/lib/api";

interface BigChartProps {
  seed?: string;
  h?: number;
  color?: string;
  className?: string;
  dataPoints?: PortfolioHistoryPoint[];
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

function generateRandomPoints(seed: string): [number, number][] {
  const rnd = seeded(seed);
  const N = 80;
  const pts: [number, number][] = [];
  let v = 0.35 + rnd() * 0.1;
  for (let i = 0; i < N; i++) {
    v = Math.max(0.1, Math.min(0.95, v + 0.008 + (rnd() - 0.48) * 0.09));
    pts.push([(i / (N - 1)) * 1000, 100 - v * 100]);
  }
  return pts;
}

function realDataToPoints(dataPoints: PortfolioHistoryPoint[]): [number, number][] {
  if (dataPoints.length === 0) return [];

  const values = dataPoints.map((p) => p.value);
  const minVal = Math.min(...values);
  const maxVal = Math.max(...values);
  const range = maxVal - minVal || 1; // avoid division by zero

  return dataPoints.map((p, i) => {
    const x = dataPoints.length === 1 ? 500 : (i / (dataPoints.length - 1)) * 1000;
    // Map value to 5-95 range in SVG coords (inverted: low y = high value)
    const normalized = (p.value - minVal) / range;
    const y = 95 - normalized * 90;
    return [x, y];
  });
}

function generateRandomBars(seed: string): JSX.Element[] {
  const rnd = seeded(seed + "_bars");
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
  return bars;
}

export default function BigChart({
  seed = "main",
  h = 260,
  color = "var(--lime)",
  className = "",
  dataPoints,
}: BigChartProps) {
  const hasRealData = dataPoints && dataPoints.length > 1;
  const pts = hasRealData ? realDataToPoints(dataPoints) : generateRandomPoints(seed);

  if (pts.length === 0) {
    return (
      <svg
        viewBox="0 0 1000 100"
        preserveAspectRatio="none"
        style={{ width: "100%", height: h, display: "block" }}
        className={className}
      >
        <text x="500" y="55" textAnchor="middle" fill="#555" fontSize="8" fontFamily="monospace">
          No trading data yet
        </text>
      </svg>
    );
  }

  const d = pts
    .map((p, i) => (i === 0 ? `M ${p[0]},${p[1]}` : `L ${p[0]},${p[1]}`))
    .join(" ");

  // Detect if portfolio is up or down for color
  const chartColor = hasRealData
    ? dataPoints[dataPoints.length - 1].pnl >= 0
      ? "var(--lime)"
      : "var(--danger, #FF6B5B)"
    : color;

  // Show volume bars only for random/landing page charts
  const bars = hasRealData ? null : generateRandomBars(seed);

  // Cursor at last point for real data, 62% for random
  const cursorIdx = hasRealData ? pts.length - 1 : Math.floor(pts.length * 0.62);
  const cp = pts[cursorIdx];

  return (
    <svg
      viewBox="0 0 1000 100"
      preserveAspectRatio="none"
      style={{ width: "100%", height: h, display: "block" }}
      className={className}
    >
      {bars}
      <path d={d + ` L 1000,100 L 0,100 Z`} fill={chartColor} opacity="0.10" />
      <path
        d={d}
        stroke={chartColor}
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
        stroke={chartColor}
        strokeWidth="0.5"
        strokeDasharray="2 3"
        opacity="0.5"
      />
      <circle cx={cp[0]} cy={cp[1]} r="3" fill={chartColor} />
      <circle cx={cp[0]} cy={cp[1]} r="7" fill={chartColor} opacity="0.18" />
    </svg>
  );
}
