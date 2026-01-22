"use client";

import usePositions from "../hooks/usePositions";

export default function PositionsList() {
  const { positions, isLoading, error } = usePositions();

  if (isLoading) {
    return (
      <div className="card">
        <h2>Active Positions</h2>
        <p className="muted">Loading...</p>
      </div>
    );
  }

  if (error) {
    return (
      <div className="card">
        <h2>Active Positions</h2>
        <p className="error">{error}</p>
      </div>
    );
  }

  if (positions.length === 0) {
    return (
      <div className="card">
        <h2>Active Positions</h2>
        <p className="muted">No active positions</p>
      </div>
    );
  }

  return (
    <div className="card">
      <h2>Active Positions</h2>
      <div className="positions-list">
        {positions.map((position) => (
          <div key={position.id} className="position-item">
            <div className="position-main">
              <span className="position-market">{position.market}</span>
              <span className={`position-side ${position.side.toLowerCase()}`}>
                {position.side}
              </span>
            </div>
            <div className="position-details">
              <span>{position.size} @ ${position.price}</span>
              {position.pnl !== undefined && (
                <span className={position.pnl >= 0 ? "pnl-positive" : "pnl-negative"}>
                  {position.pnl >= 0 ? "+" : ""}${position.pnl.toFixed(2)}
                </span>
              )}
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}
