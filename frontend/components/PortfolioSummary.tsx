"use client";

import usePortfolio from "../hooks/usePortfolio";
import { Card, CardContent, CardHeader } from "@/components/ui/card";
import { Badge } from "@/components/ui/badge";
import { Skeleton } from "@/components/ui/skeleton";

interface PortfolioSummaryProps {
  relationshipId?: string;
}

export default function PortfolioSummary({ relationshipId }: PortfolioSummaryProps) {
  const { portfolio, isLoading, error } = usePortfolio(relationshipId);

  if (isLoading) {
    return (
      <Card>
        <CardHeader>
          <Skeleton className="h-5 w-24" />
        </CardHeader>
        <CardContent className="space-y-2">
          <Skeleton className="h-9 w-32" />
          <Skeleton className="h-5 w-16" />
        </CardContent>
      </Card>
    );
  }

  if (error || !portfolio) {
    return (
      <Card>
        <CardHeader>
          <h2 className="font-semibold">Portfolio</h2>
        </CardHeader>
        <CardContent>
          <p className="text-destructive text-sm">{error || "No portfolio data"}</p>
        </CardContent>
      </Card>
    );
  }

  return (
    <Card>
      <CardHeader>
        <h2 className="font-semibold">Portfolio</h2>
      </CardHeader>
      <CardContent className="space-y-2">
        <div className="flex items-baseline gap-2">
          <span className="text-3xl font-bold">${portfolio.totalValue.toFixed(2)}</span>
          <span className="text-muted-foreground text-sm">USDC</span>
        </div>
        <Badge variant={portfolio.active ? "default" : "secondary"}>
          {portfolio.active ? "Active" : "Paused"}
        </Badge>
      </CardContent>
    </Card>
  );
}
