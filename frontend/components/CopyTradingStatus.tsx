"use client";

import usePortfolio from "../hooks/usePortfolio";
import { getLeaders, type Leader } from "../lib/api";
import { useState, useEffect } from "react";
import { Card, CardContent, CardHeader } from "@/components/ui/card";
import { Badge } from "@/components/ui/badge";

interface CopyTradingStatusProps {
  relationshipId?: string;
}

export default function CopyTradingStatus({ relationshipId }: CopyTradingStatusProps) {
  const { portfolio } = usePortfolio(relationshipId);
  const [leader, setLeader] = useState<Leader | null>(null);

  useEffect(() => {
    const loadLeader = async () => {
      try {
        const leaders = await getLeaders();
        if (leaders.length > 0) {
          setLeader(leaders[0]);
        }
      } catch (err) {
        console.error("Failed to load leader:", err);
      }
    };
    loadLeader();
  }, []);

  if (!portfolio) {
    return null;
  }

  return (
    <Card>
      <CardHeader>
        <h2 className="font-semibold">Copy Trading Status</h2>
      </CardHeader>
      <CardContent className="space-y-2">
        <div className="flex justify-between items-center text-sm">
          <span className="text-muted-foreground">Status</span>
          <Badge variant={portfolio.active ? "default" : "secondary"}>
            {portfolio.active ? "Active" : "Paused"}
          </Badge>
        </div>
        {leader && (
          <div className="flex justify-between items-center text-sm">
            <span className="text-muted-foreground">Following</span>
            <span>{leader.display_name || "Trader"}</span>
          </div>
        )}
      </CardContent>
    </Card>
  );
}
