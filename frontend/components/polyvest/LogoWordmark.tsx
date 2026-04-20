"use client";

interface LogoWordmarkProps {
  size?: number;
  color?: string;
  dotColor?: string;
  className?: string;
}

export default function LogoWordmark({
  size = 22,
  color = "#F4F4EF",
  dotColor = "var(--lime)",
  className = "",
}: LogoWordmarkProps) {
  return (
    <span
      className={`serif ${className}`}
      style={{
        fontSize: size,
        lineHeight: 1,
        color,
        letterSpacing: "-0.015em",
        display: "inline-flex",
        alignItems: "center",
      }}
    >
      <span style={{ position: "relative" }}>
        polyvest
        <span
          style={{
            position: "absolute",
            left: size * 1.95,
            top: -size * 0.05,
            width: size * 0.14,
            height: size * 0.14,
            background: dotColor,
            borderRadius: "50%",
          }}
        />
      </span>
    </span>
  );
}
