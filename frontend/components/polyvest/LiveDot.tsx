"use client";

interface LiveDotProps {
  label?: string;
  className?: string;
}

export default function LiveDot({ label = "LIVE", className = "" }: LiveDotProps) {
  return (
    <span
      className={className}
      style={{
        display: "inline-flex",
        alignItems: "center",
        gap: 6,
        fontSize: 11,
        letterSpacing: ".08em",
        color: "#cfd1cb",
      }}
    >
      <span
        className="pulse"
        style={{
          width: 7,
          height: 7,
          borderRadius: "50%",
          background: "var(--lime)",
        }}
      />
      {label}
    </span>
  );
}
