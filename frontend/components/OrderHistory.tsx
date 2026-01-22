"use client";

import useOrders from "../hooks/useOrders";

export default function OrderHistory() {
  const { orders, isLoading, error } = useOrders();

  if (isLoading) {
    return (
      <div className="card">
        <h2>Recent Orders</h2>
        <p className="muted">Loading...</p>
      </div>
    );
  }

  if (error) {
    return (
      <div className="card">
        <h2>Recent Orders</h2>
        <p className="error">{error}</p>
      </div>
    );
  }

  if (orders.length === 0) {
    return (
      <div className="card">
        <h2>Recent Orders</h2>
        <p className="muted">No orders yet</p>
      </div>
    );
  }

  return (
    <div className="card">
      <h2>Recent Orders</h2>
      <div className="orders-list">
        {orders.map((order) => (
          <div key={order.id} className="order-item">
            <div className="order-main">
              <span className="order-market">{order.market}</span>
              <span className={`order-status order-status-${order.status.toLowerCase()}`}>
                {order.status}
              </span>
            </div>
            <div className="order-details">
              <span>
                {order.side} {order.size} @ ${order.price}
              </span>
              <span className="muted">
                {order.timestamp.toLocaleString()}
              </span>
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}
