"use client";

import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import type { LeaderQualityReport } from "../lib/api";

interface HighFrequencyWarningDialogProps {
  open: boolean;
  onCancel: () => void;
  onCopyAnyway: () => void;
  report: LeaderQualityReport;
}

const THRESHOLDS = {
  trades_per_hour: 20,
  trades_in_24h: 100,
  median_interval_secs: 120,
  burst_windows: 2,
};

function StatRow({
  label,
  value,
  exceeded,
}: {
  label: string;
  value: string;
  exceeded: boolean;
}) {
  return (
    <div className="flex justify-between items-center py-1.5">
      <span className="text-[#a3a3a3] text-sm">{label}</span>
      <span
        className={`text-sm font-medium ${exceeded ? "text-[#ef4444]" : "text-[#fafafa]"}`}
      >
        {value}
        {exceeded && " !"}
      </span>
    </div>
  );
}

export default function HighFrequencyWarningDialog({
  open,
  onCancel,
  onCopyAnyway,
  report,
}: HighFrequencyWarningDialogProps) {
  const exceededSet = new Set(
    report.exceeded_thresholds.map((t) => t.split(":")[0])
  );

  return (
    <Dialog open={open} onOpenChange={(o) => !o && onCancel()}>
      <DialogContent className="bg-[#141414] border-[#262626] text-[#fafafa]">
        <DialogHeader>
          <DialogTitle className="text-[#ef4444]">
            High-Frequency Trader Detected
          </DialogTitle>
          <DialogDescription className="text-[#a3a3a3]">
            This leader trades at very high frequency (bot-like). Copying such
            leaders may result in significant slippage and poor fill rates.
          </DialogDescription>
        </DialogHeader>

        <div className="divide-y divide-[#262626] rounded-lg border border-[#262626] bg-[#0a0a0a] px-4 py-1">
          <StatRow
            label={`Trades/hour (max ${THRESHOLDS.trades_per_hour})`}
            value={String(report.max_trades_per_hour)}
            exceeded={exceededSet.has("trades_per_hour")}
          />
          <StatRow
            label={`Trades/24h (max ${THRESHOLDS.trades_in_24h})`}
            value={String(report.trades_in_24h)}
            exceeded={exceededSet.has("trades_in_24h")}
          />
          <StatRow
            label={`Median interval (min ${THRESHOLDS.median_interval_secs}s)`}
            value={
              report.median_interval_secs != null
                ? `${report.median_interval_secs.toFixed(1)}s`
                : "N/A"
            }
            exceeded={exceededSet.has("median_interval_secs")}
          />
          <StatRow
            label={`Burst windows (max ${THRESHOLDS.burst_windows - 1})`}
            value={String(report.burst_window_count)}
            exceeded={exceededSet.has("burst_windows")}
          />
        </div>

        <p className="text-[#737373] text-xs">
          {report.data_points} data point{report.data_points !== 1 && "s"}{" "}
          analysed.
        </p>

        <DialogFooter>
          <button
            type="button"
            onClick={onCancel}
            className="h-10 px-5 rounded-lg border border-[#404040] text-[#fafafa] text-sm font-medium hover:bg-[#262626] transition-colors"
          >
            Cancel
          </button>
          <button
            type="button"
            onClick={onCopyAnyway}
            className="h-10 px-5 rounded-lg bg-[#ef4444] text-white text-sm font-semibold hover:bg-[#dc2626] transition-colors"
          >
            Copy anyway
          </button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
