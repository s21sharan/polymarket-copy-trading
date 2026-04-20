"use client";

interface AvatarProps {
  seed: string;
  size?: number;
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

export default function Avatar({ seed, size = 36, className = "" }: AvatarProps) {
  const rnd = seeded(seed);
  const hue = Math.floor(rnd() * 360);
  const hue2 = (hue + 40 + Math.floor(rnd() * 60)) % 360;
  const fromDeg = rnd() * 360;
  return (
    <div
      className={`flex-shrink-0 ${className}`}
      style={{
        width: size,
        height: size,
        borderRadius: "50%",
        background: `conic-gradient(from ${fromDeg}deg, oklch(72% 0.15 ${hue}), oklch(62% 0.17 ${hue2}), oklch(72% 0.15 ${hue}))`,
        display: "grid",
        placeItems: "center",
        color: "#0a0a0a",
        fontWeight: 700,
        fontSize: size * 0.38,
        fontFamily: "var(--font-mono, 'JetBrains Mono'), monospace",
      }}
    >
      {seed.slice(0, 2).toUpperCase()}
    </div>
  );
}
