"use client";

import { useQuery } from "@tanstack/react-query";
import { getLeaderDeltas, type LeaderDelta } from "../lib/api";

interface LeaderTransactionsProps {
  leaderId: string;
}

export default function LeaderTransactions({ leaderId }: LeaderTransactionsProps) {
  const {
    data: deltas,
    isLoading,
    error,
  } = useQuery({
    queryKey: ["leaderDeltas", leaderId],
    queryFn: () => getLeaderDeltas(leaderId),
    enabled: !!leaderId,
    refetchInterval: 30000, // Refresh every 30 seconds
  });

  if (isLoading) {
    return (
      <div className="card">
        <h2>Position Changes</h2>
        <p className="muted">Loading transactions...</p>
      </div>
    );
  }

  if (error) {
    return (
      <div className="card">
        <h2>Position Changes</h2>
        <p className="error">
          {error instanceof Error ? error.message : "Failed to load transactions"}
        </p>
      </div>
    );
  }

  if (!deltas || deltas.length === 0) {
    return (
      <div className="card">
        <h2>Position Changes</h2>
        <p className="muted">No transactions recorded yet</p>
      </div>
    );
  }

  return (
    <div className="card">
      <h2>Position Changes</h2>
      <p className="muted">{deltas.length} transactions</p>
      <div className="transactions-list">
        {deltas.map((delta) => (
          <TransactionItem key={`${delta.tx_hash}-${delta.log_index}`} delta={delta} />
        ))}
      </div>
    </div>
  );
}

function TransactionItem({ delta }: { delta: LeaderDelta }) {
  const timestamp = new Date(delta.observed_at);
  const positionDeltas = delta.payload?.deltas || [];

  return (
    <div className="transaction-item">
      <div className="transaction-header">
        <span className="transaction-time">
          {timestamp.toLocaleDateString()} {timestamp.toLocaleTimeString()}
        </span>
        <a
          href={`https://polygonscan.com/tx/${delta.tx_hash}`}
          target="_blank"
          rel="noopener noreferrer"
          className="transaction-link"
        >
          View Tx
        </a>
      </div>
      <div className="transaction-block">
        Block #{delta.block_number}
      </div>
      {positionDeltas.length > 0 ? (
        <div className="position-deltas">
          {positionDeltas.map((pd, idx) => {
            const amount = parseFloat(pd.amount_delta);
            const side = amount > 0 ? "BUY" : "SELL";
            const absAmount = Math.abs(amount);
            return (
              <div key={idx} className="position-delta-item">
                <span className={`delta-side delta-side-${side.toLowerCase()}`}>
                  {side}
                </span>
                <span className="delta-amount">{absAmount.toFixed(2)}</span>
                <span className="delta-outcome">{pd.outcome}</span>
                <span className="delta-token muted" title={pd.token_id}>
                  {pd.token_id.slice(0, 8)}...
                </span>
              </div>
            );
          })}
        </div>
      ) : (
        <p className="muted">No position data</p>
      )}
    </div>
  );
}
