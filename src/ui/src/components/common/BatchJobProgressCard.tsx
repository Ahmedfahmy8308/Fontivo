import React from "react";
import {
  CheckCircle2,
  AlertCircle,
  AlertTriangle,
  RefreshCw,
  ShieldCheck,
  XCircle,
  Clock,
  Zap,
  X,
} from "lucide-react";
import {
  BatchJobProgress,
  isBatchJobActive,
  formatBatchEta,
  getBatchJobTitle,
  getBatchPhaseLabel,
} from "../../utils/batchJobs";

interface BatchJobProgressCardProps {
  job: BatchJobProgress;
  isRtl?: boolean;
  onCancel?: () => void;
  onDismiss?: () => void;
  cancelling?: boolean;
}

export default function BatchJobProgressCard({
  job,
  isRtl = false,
  onCancel,
  onDismiss,
  cancelling = false,
}: BatchJobProgressCardProps) {
  const active = isBatchJobActive(job);
  const isFailed = job.status === "failed";
  const isCancelled = job.status === "cancelled" || job.cancelled;
  const isDone = job.status === "completed";

  const borderClass = isFailed
    ? "border-rose-500/45 bg-rose-500/5"
    : isCancelled
      ? "border-amber-500/45 bg-amber-500/5"
      : isDone
        ? "border-emerald-500/45 bg-emerald-500/5"
        : "border-[var(--color-action)]/45 bg-[var(--color-back-card)] shadow-[0_8px_24px_rgba(241,107,80,0.12)]";

  const barClass = isFailed
    ? "bg-rose-500"
    : isCancelled
      ? "bg-amber-500"
      : isDone
        ? "bg-emerald-500"
        : "bg-gradient-to-r from-[var(--color-action)] to-amber-400";

  return (
    <div
      data-testid="batch-job-progress-card"
      dir={isRtl ? "rtl" : "ltr"}
      className={`p-4 rounded-2xl border space-y-3 transition animate-in fade-in ${borderClass}`}
    >
      {/* Top Row: Status Icon + Title + Phase + Cancel/Dismiss */}
      <div className="flex flex-wrap items-start justify-between gap-2.5">
        <div className="flex items-start gap-2.5 min-w-0 flex-1">
          <div className="mt-0.5 shrink-0">
            {active ? (
              <RefreshCw className="w-4 h-4 text-[var(--color-action)] animate-spin" />
            ) : isFailed ? (
              <AlertCircle className="w-4 h-4 text-rose-400" />
            ) : isCancelled ? (
              <AlertTriangle className="w-4 h-4 text-amber-400" />
            ) : (
              <CheckCircle2 className="w-4 h-4 text-emerald-400" />
            )}
          </div>

          <div className="min-w-0 flex-1 space-y-0.5">
            <div className="flex flex-wrap items-center gap-2">
              <span className="text-xs font-bold text-[var(--color-text-header)] truncate">
                {getBatchJobTitle(job.kind, isRtl)}
              </span>

              {job.elevated && (
                <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-[10px] font-mono font-semibold bg-emerald-500/15 text-emerald-300 border border-emerald-500/30 shrink-0">
                  <ShieldCheck className="w-3 h-3" />
                  <span>{isRtl ? "صلاحيات النظام (UAC)" : "System Elevated"}</span>
                </span>
              )}
            </div>

            <div className="text-[11px] text-[var(--color-text-muted)]">
              {active ? getBatchPhaseLabel(job.phase, isRtl) : job.message}
            </div>
          </div>
        </div>

        <div className="flex items-center gap-2 shrink-0">
          <span
            dir="ltr"
            className="text-xs font-mono font-black text-[var(--color-text-header)] px-2 py-0.5 rounded-lg bg-[var(--color-control)] border border-[var(--color-border)]"
          >
            {Math.min(100, Math.max(0, job.percent))}%
          </span>

          {active && onCancel && (
            <button
              type="button"
              data-testid="batch-job-cancel-btn"
              onClick={onCancel}
              disabled={cancelling || job.phase === "cancelling"}
              className="h-7 px-2.5 rounded-lg bg-rose-500/15 hover:bg-rose-500/25 border border-rose-500/35 text-rose-300 text-[11px] font-bold flex items-center gap-1 transition cursor-pointer disabled:opacity-50"
            >
              <XCircle className="w-3.5 h-3.5" />
              <span>
                {cancelling || job.phase === "cancelling"
                  ? isRtl
                    ? "جاري الإلغاء..."
                    : "Cancelling..."
                  : isRtl
                    ? "إلغاء"
                    : "Cancel"}
              </span>
            </button>
          )}

          {!active && onDismiss && (
            <button
              type="button"
              onClick={onDismiss}
              className="p-1 rounded-lg text-[var(--color-text-muted)] hover:text-[var(--color-text-header)] hover:bg-[var(--color-control)] transition cursor-pointer"
              aria-label={isRtl ? "إغلاق" : "Dismiss"}
            >
              <X className="w-3.5 h-3.5" />
            </button>
          )}
        </div>
      </div>

      {/* Smooth Progress Bar */}
      <div className="h-2.5 w-full rounded-full bg-[var(--color-control)] border border-[var(--color-border)]/60 overflow-hidden">
        <div
          className={`h-full rounded-full transition-all duration-200 ${barClass}`}
          style={{
            width: `${
              active && job.percent < 3 ? 3 : Math.min(100, Math.max(0, job.percent))
            }%`,
          }}
        />
      </div>

      {/* Telemetry Counters & Speed / ETA Row */}
      <div className="flex flex-wrap items-center justify-between gap-2 text-[11px] text-[var(--color-text-muted)]">
        <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
          {job.total > 0 && (
            <span>
              {isRtl ? "التقدم:" : "Progress:"}{" "}
              <strong dir="ltr" className="font-mono text-[var(--color-text-header)]">
                {job.processed.toLocaleString()} / {job.total.toLocaleString()}
              </strong>
            </span>
          )}

          <span>
            {isRtl ? "تم بنجاح:" : "Done:"}{" "}
            <strong dir="ltr" className="font-mono text-emerald-400">
              {job.succeeded.toLocaleString()}
            </strong>
          </span>

          {job.skipped > 0 && (
            <span>
              {isRtl ? "تم التخطي:" : "Skipped:"}{" "}
              <strong dir="ltr" className="font-mono text-amber-300">
                {job.skipped.toLocaleString()}
              </strong>
            </span>
          )}

          {job.scheduledReboot > 0 && (
            <span>
              {isRtl ? "مع إعادة التشغيل:" : "On Reboot:"}{" "}
              <strong dir="ltr" className="font-mono text-amber-400">
                {job.scheduledReboot.toLocaleString()}
              </strong>
            </span>
          )}

          {job.failed > 0 && (
            <span>
              {isRtl ? "تعذر:" : "Failed:"}{" "}
              <strong dir="ltr" className="font-mono text-rose-400">
                {job.failed.toLocaleString()}
              </strong>
            </span>
          )}
        </div>

        <div className="flex flex-wrap items-center gap-3 shrink-0">
          {active && job.fontsPerSec > 0 && (
            <span className="inline-flex items-center gap-1 font-mono text-emerald-300">
              <Zap className="w-3 h-3" />
              <span dir="ltr">
                {Math.round(job.fontsPerSec).toLocaleString()}{" "}
                {isRtl ? "خط/ث" : "fonts/s"}
              </span>
            </span>
          )}

          {active && job.etaSeconds > 0 && (
            <span className="inline-flex items-center gap-1 font-mono text-[var(--color-text-header)]">
              <Clock className="w-3 h-3 text-[var(--color-action)]" />
              <span>
                {isRtl ? "المتبقي:" : "ETA:"}{" "}
                {formatBatchEta(job.etaSeconds, isRtl)}
              </span>
            </span>
          )}

          {!active && job.elapsedSeconds > 0 && (
            <span className="inline-flex items-center gap-1 font-mono text-[var(--color-text-dim)]">
              <Clock className="w-3 h-3" />
              <span dir="ltr">{job.elapsedSeconds.toFixed(1)}s</span>
            </span>
          )}
        </div>
      </div>

      {/* Live Current Font Indicator */}
      {active && job.currentFont && (
        <div className="text-[10px] font-mono text-[var(--color-text-dim)] truncate flex items-center gap-1.5 pt-0.5 border-t border-[var(--color-border-subtle)]">
          <span>{isRtl ? "الملف الحالي:" : "Current:"}</span>
          <span dir="ltr" className="truncate text-[var(--color-text-muted)]">
            {job.currentFont}
          </span>
        </div>
      )}
    </div>
  );
}
