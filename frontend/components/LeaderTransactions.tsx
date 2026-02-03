"use client";

import { useQuery } from "@tanstack/react-query";
import { getLeaderDeltas, type LeaderDelta } from "../lib/api";
import { Card, CardContent, CardHeader } from "@/components/ui/card";
import { Badge } from "@/components/ui/badge";
import { Skeleton } from "@/components/ui/skeleton";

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
    refetchInterval: 30000,
  });

  if (isLoading) {
    return (
      <Card>
        <CardHeader>
          <h2 className="font-semibold">Position Changes</h2>
        </CardHeader>
        <CardContent>
          <Skeleton className="h-20 w-full rounded-md" />
        </CardContent>
      </Card>
    );
  }

  if (error) {
    return (
      <Card>
        <CardHeader>
          <h2 className="font-semibold">Position Changes</h2>
        </CardHeader>
        <CardContent>
          <p className="text-destructive text-sm">
            {error instanceof Error ? error.message : "Failed to load transactions"}
          </p>
        </CardContent>
      </Card>
    );
  }

  if (!deltas || deltas.length === 0) {
    return (
      <Card>
        <CardHeader>
          <h2 className="font-semibold">Position Changes</h2>
        </CardHeader>
        <CardContent>
          <p className="text-muted-foreground text-sm">No transactions recorded yet</p>
        </CardContent>
      </Card>
    );
  }

  return (
    <Card>
      <CardHeader>
        <h2 className="font-semibold">Position Changes</h2>
        <p className="text-muted-foreground text-sm">{deltas.length} transactions</p>
      </CardHeader>
      <CardContent>
        <div className="space-y-3 max-h-[500px] overflow-y-auto">
          {deltas.map((delta) => (
            <TransactionItem key={`${delta.tx_hash}-${delta.log_index}`} delta={delta} />
          ))}
        </div>
      </CardContent>
    </Card>
  );
}

function TransactionItem({ delta }: { delta: LeaderDelta }) {
  const timestamp = new Date(delta.observed_at);
  const positionDeltas = delta.payload?.deltas || [];

  return (
    <div className="rounded-lg border border-border bg-card p-4 space-y-2">
      <div className="flex justify-between items-center text-sm">
        <span className="text-muted-foreground">
          {timestamp.toLocaleDateString()} {timestamp.toLocaleTimeString()}
        </span>
        <a
          href={`https://polygonscan.com/tx/${delta.tx_hash}`}
          target="_blank"
          rel="noopener noreferrer"
          className="text-primary hover:underline text-sm"
        >
          View Tx
        </a>
      </div>
      <p className="text-muted-foreground text-xs">Block #{delta.block_number}</p>
      {positionDeltas.length > 0 ? (
        <div className="space-y-2">
          {positionDeltas.map((pd, idx) => {
            const amount = parseFloat(pd.amount_delta);
            const side = amount > 0 ? "BUY" : "SELL";
            const absAmount = Math.abs(amount);
            return (
              <div key={idx} className="flex items-center gap-2 text-sm">
                <Badge variant={side === "BUY" ? "default" : "secondary"} className="text-xs">
                  {side}
                </Badge>
                <span className="font-medium">{absAmount.toFixed(2)}</span>
                <span>{pd.outcome}</span>
                <span className="font-mono text-xs text-muted-foreground truncate max-w-[80px]" title={pd.token_id}>
                  {pd.token_id.slice(0, 8)}...
                </span>
              </div>
            );
          })}
        </div>
      ) : (
        <p className="text-muted-foreground text-sm">No position data</p>
      )}
    </div>
  );
}
