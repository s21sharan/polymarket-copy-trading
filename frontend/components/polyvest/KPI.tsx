"use client";

interface KPIProps {
  label: string;
  value: string;
  change?: string;
  positive?: boolean;
  className?: string;
}

export default function KPI({ label, value, change, positive, className = "" }: KPIProps) {
  return (
    <div className={`app-frame p-5 flex flex-col gap-2 ${className}`}>
      <span className="text-xs font-mono text-[var(--mute)] uppercase tracking-wider">
        {label}
      </span>
      <span
        className="text-2xl tracking-tight text-[var(--text)]"
        style={{ fontFamily: "var(--font-instrument)" }}
      >
        {value}
      </span>
      {change && (
        <span className={`text-xs font-mono ${positive ? "text-[var(--lime)]" : "text-[var(--danger)]"}`}>
          {change}
        </span>
      )}
    </div>
  );
}
