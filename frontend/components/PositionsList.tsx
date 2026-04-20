"use client";

import usePositions from "../hooks/usePositions";

export default function PositionsList() {
  const { positions, isLoading, error } = usePositions();

  return (
    <section>
      <h2 className="text-[#fafafa] font-semibold text-base mb-1">Positions</h2>
      <p className="text-[#737373] text-sm mb-4">Your active copy positions</p>

      {isLoading && (
        <div className="divide-y divide-[#262626]">
          {[1, 2, 3].map((i) => (
            <div key={i} className="py-4 animate-pulse flex justify-between items-center">
              <div className="h-4 w-32 bg-[#262626] rounded" />
              <div className="h-4 w-16 bg-[#262626] rounded" />
            </div>
          ))}
        </div>
      )}

      {!isLoading && error && (
        <p className="text-[#ef4444] text-sm py-4">{error}</p>
      )}

      {!isLoading && !error && positions.length === 0 && (
        <p className="text-[#737373] text-sm py-6">No positions yet</p>
      )}

      {!isLoading && !error && positions.length > 0 && (
        <div className="rounded-xl border border-[#262626] overflow-hidden bg-[#141414]">
          {positions.map((position) => (
            <div
              key={position.id}
              className="flex items-center justify-between py-4 px-4 border-b border-[#262626] last:border-b-0"
            >
              <div className="min-w-0">
                <p className="text-[#fafafa] font-medium text-sm truncate">
                  {position.market}
                </p>
                <p className="text-[#737373] text-xs mt-0.5">
                  {position.size} @ ${position.price}
                </p>
              </div>
              <div className="flex items-center gap-3 shrink-0">
                {position.pnl !== undefined && (
                  <span
                    className={
                      position.pnl >= 0
                        ? "text-[var(--lime)] font-semibold text-sm tabular-nums"
                        : "text-[#ef4444] font-semibold text-sm tabular-nums"
                    }
                  >
                    {position.pnl >= 0 ? "+" : ""}${position.pnl.toFixed(2)}
                  </span>
                )}
                <span
                  className={
                    position.side.toLowerCase() === "buy"
                      ? "text-[var(--lime)] text-xs font-medium"
                      : "text-[#a3a3a3] text-xs font-medium"
                  }
                >
                  {position.side}
                </span>
              </div>
            </div>
          ))}
        </div>
      )}
    </section>
  );
}
