"use client";

import useOrders from "../hooks/useOrders";

export default function OrderHistory() {
  const { orders, isLoading, error } = useOrders();

  return (
    <section>
      <h2 className="text-[#fafafa] font-semibold text-base mb-1">Activity</h2>
      <p className="text-[#737373] text-sm mb-4">Recent orders</p>

      {isLoading && (
        <div className="divide-y divide-[#262626]">
          {[1, 2, 3, 4].map((i) => (
            <div key={i} className="py-4 animate-pulse flex justify-between items-center">
              <div className="h-4 w-40 bg-[#262626] rounded" />
              <div className="h-4 w-14 bg-[#262626] rounded" />
            </div>
          ))}
        </div>
      )}

      {!isLoading && error && (
        <p className="text-[#ef4444] text-sm py-4">{error}</p>
      )}

      {!isLoading && !error && orders.length === 0 && (
        <p className="text-[#737373] text-sm py-6">No activity yet</p>
      )}

      {!isLoading && !error && orders.length > 0 && (
        <div className="rounded-xl border border-[#262626] overflow-hidden bg-[#141414]">
          {orders.map((order) => (
            <div
              key={order.id}
              className="flex items-center justify-between py-4 px-4 border-b border-[#262626] last:border-b-0"
            >
              <div className="min-w-0">
                <p className="text-[#fafafa] font-medium text-sm truncate">
                  {order.market}
                </p>
                <p className="text-[#737373] text-xs mt-0.5">
                  {order.side} {order.size} @ ${order.price} · {order.timestamp.toLocaleDateString()}
                </p>
              </div>
              <span
                className={
                  order.status.toLowerCase() === "filled"
                    ? "text-[var(--lime)] text-xs font-semibold"
                    : order.status.toLowerCase() === "cancelled"
                      ? "text-[#ef4444] text-xs font-medium"
                      : "text-[#a3a3a3] text-xs font-medium"
                }
              >
                {order.status}
              </span>
            </div>
          ))}
        </div>
      )}
    </section>
  );
}
