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
  HardDrive,
  Globe,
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
  const isEssentialJob =
    job.kind === "install_essential_designer" ||
    job.kind.toLowerCase().includes("essential");

  const resolvedStepIndex: number =
    isDone || job.phase === "done"
      ? 4
      : typeof job.stepIndex === "number" &&
          job.stepIndex >= 1 &&
          job.stepIndex <= 3
        ? job.stepIndex
        : job.phase === "scanning"
          ? 1
          : job.phase === "downloading"
            ? 2
            : 3;

  const essentialSteps = [
    {
      index: 1,
      label: isRtl ? "1. فحص المكتبة المحلية" : "1. Scan Local Library",
    },
    {
      index: 2,
      label: isRtl
        ? "2. تنزيل من Google Fonts"
        : "2. Download from Google Fonts",
    },
    {
      index: 3,
      label: isRtl ? "3. التثبيت في ويندوز" : "3. Install in Windows",
    },
  ];

  const hasSourceCounters =
    job.localReadyCount !== undefined ||
    job.downloadedCount !== undefined ||
    job.alreadyInstalledCount !== undefined;
  const failedFamilies = Array.isArray(job.failedFamilies)
    ? job.failedFamilies
    : [];
  const showPostInstallReport =
    isDone && (isEssentialJob || hasSourceCounters || failedFamilies.length > 0);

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
              <span className="text-xs font-bold text-[var(--color-text-header)] leading-snug">
                {getBatchJobTitle(job.kind, isRtl)}
              </span>

              {job.elevated && (
                <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-[10px] font-mono font-semibold bg-emerald-500/15 text-emerald-300 border border-emerald-500/30 shrink-0 whitespace-nowrap">
                  <ShieldCheck className="w-3 h-3" />
                  <span>{isRtl ? "صلاحيات النظام (UAC)" : "System Elevated"}</span>
                </span>
              )}
            </div>

            <div className="text-[11px] text-[var(--color-text-muted)] leading-snug">
              {active ? getBatchPhaseLabel(job.phase, isRtl) : job.message}
            </div>
          </div>
        </div>

        <div className="flex items-center gap-2 shrink-0">
          <span
            dir="ltr"
            className="text-xs font-mono font-black text-[var(--color-text-header)] px-2 py-0.5 rounded-lg bg-[var(--color-control)] border border-[var(--color-border)] tabular-nums"
          >
            {Math.min(100, Math.max(0, job.percent))}%
          </span>

          {active && onCancel && (
            <button
              type="button"
              data-testid="batch-job-cancel-btn"
              onClick={onCancel}
              disabled={cancelling || job.phase === "cancelling"}
              className="h-7 px-2.5 rounded-lg bg-rose-500/15 hover:bg-rose-500/25 border border-rose-500/35 text-rose-300 text-[11px] font-bold flex items-center gap-1 transition cursor-pointer disabled:opacity-50 whitespace-nowrap"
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

      {/* 3-Step Live Progress Indicator for Essential Designer Installer */}
      {isEssentialJob && (
        <div
          data-testid="essential-job-steps"
          className="grid grid-cols-1 sm:grid-cols-3 gap-2"
        >
          {essentialSteps.map((step) => {
            const stepCompleted = isDone || resolvedStepIndex > step.index;
            const stepActive = active && resolvedStepIndex === step.index;
            const showDownloadSub =
              stepActive &&
              step.index === 2 &&
              job.phase === "downloading" &&
              (job.total > 0 || Boolean(job.currentFont));
            const showInstallSub =
              stepActive &&
              step.index === 3 &&
              job.total > 0 &&
              (job.phase === "installing" ||
                job.phase === "elevating" ||
                job.phase === "processing");

            return (
              <div
                key={step.index}
                data-testid={`essential-step-${step.index}`}
                className={`px-3 py-2 rounded-xl border text-[11px] transition flex flex-col gap-1 min-w-0 ${
                  stepCompleted
                    ? "bg-emerald-500/10 border-emerald-500/30 text-emerald-300"
                    : stepActive
                      ? "bg-[var(--color-action)]/12 border-[var(--color-action)]/45 text-[var(--color-text-header)]"
                      : "bg-[var(--color-control)]/45 border-[var(--color-border-subtle)] text-[var(--color-text-dim)]"
                }`}
              >
                <div className="flex items-center gap-1.5 min-w-0">
                  {stepCompleted ? (
                    <CheckCircle2 className="w-3.5 h-3.5 text-emerald-400 shrink-0" />
                  ) : stepActive ? (
                    <RefreshCw className="w-3.5 h-3.5 text-[var(--color-action)] animate-spin shrink-0" />
                  ) : (
                    <span className="w-2 h-2 rounded-full bg-[var(--color-border)] shrink-0" />
                  )}
                  <span className="font-bold truncate">{step.label}</span>
                </div>

                {showDownloadSub && (
                  <div className="text-[10px] font-mono tabular-nums text-[var(--color-text-muted)] flex items-center justify-between gap-2 min-w-0">
                    {job.total > 0 && (
                      <span dir="ltr" className="shrink-0 text-amber-300 font-bold">
                        {job.processed.toLocaleString()} /{" "}
                        {job.total.toLocaleString()}
                      </span>
                    )}
                    {job.currentFont && (
                      <span dir="ltr" className="truncate">
                        {job.currentFont}
                      </span>
                    )}
                  </div>
                )}

                {showInstallSub && (
                  <div className="text-[10px] font-mono tabular-nums text-[var(--color-text-muted)] flex items-center justify-between gap-2 min-w-0">
                    <span dir="ltr" className="text-[var(--color-action)] font-bold">
                      {job.processed.toLocaleString()} /{" "}
                      {job.total.toLocaleString()}
                    </span>
                    {job.fontsPerSec > 0 && (
                      <span dir="ltr" className="text-emerald-300 shrink-0">
                        {Math.round(job.fontsPerSec).toLocaleString()}{" "}
                        {isRtl ? "خط/ث" : "fonts/s"}
                      </span>
                    )}
                  </div>
                )}
              </div>
            );
          })}
        </div>
      )}

      {/* Smooth Progress Bar */}
      <div className="h-2.5 w-full rounded-full bg-[var(--color-control)] border border-[var(--color-border)]/60 overflow-hidden">
        <div
          className={`h-full rounded-full transition-all duration-200 ${barClass}`}
          style={{
            width: `${
              active && job.percent < 3
                ? 3
                : Math.min(100, Math.max(0, job.percent))
            }%`,
          }}
        />
      </div>

      {/* Live Source Counters for Essential Designer */}
      {isEssentialJob && hasSourceCounters && !showPostInstallReport && (
        <div
          data-testid="essential-source-counters"
          className="flex flex-wrap items-center gap-2 text-[11px]"
        >
          {job.localReadyCount !== undefined && (
            <span className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-lg bg-sky-500/10 border border-sky-500/25 text-sky-300 whitespace-nowrap">
              <HardDrive className="w-3 h-3 shrink-0" />
              <span>{isRtl ? "من المكتبة المحلية:" : "From Local Library:"}</span>
              <strong dir="ltr" className="font-mono tabular-nums">
                {job.localReadyCount.toLocaleString()}
              </strong>
            </span>
          )}
          {job.downloadedCount !== undefined && (
            <span className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-lg bg-amber-500/10 border border-amber-500/25 text-amber-300 whitespace-nowrap">
              <Globe className="w-3 h-3 shrink-0" />
              <span>{isRtl ? "من Google Fonts:" : "From Google Fonts:"}</span>
              <strong dir="ltr" className="font-mono tabular-nums">
                {job.downloadedCount.toLocaleString()}
              </strong>
            </span>
          )}
          {job.alreadyInstalledCount !== undefined && (
            <span className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-lg bg-emerald-500/10 border border-emerald-500/25 text-emerald-300 whitespace-nowrap">
              <CheckCircle2 className="w-3 h-3 shrink-0" />
              <span>{isRtl ? "مثبت مسبقاً:" : "Already Installed:"}</span>
              <strong dir="ltr" className="font-mono tabular-nums">
                {job.alreadyInstalledCount.toLocaleString()}
              </strong>
            </span>
          )}
        </div>
      )}

      {/* Telemetry Counters & Speed / ETA Row */}
      <div className="flex flex-wrap items-center justify-between gap-2 text-[11px] text-[var(--color-text-muted)]">
        <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
          {job.total > 0 && (
            <span>
              {isRtl ? "التقدم:" : "Progress:"}{" "}
              <strong
                dir="ltr"
                className="font-mono tabular-nums text-[var(--color-text-header)]"
              >
                {job.processed.toLocaleString()} / {job.total.toLocaleString()}
              </strong>
            </span>
          )}

          <span>
            {isRtl ? "تم بنجاح:" : "Done:"}{" "}
            <strong dir="ltr" className="font-mono tabular-nums text-emerald-400">
              {job.succeeded.toLocaleString()}
            </strong>
          </span>

          {job.skipped > 0 && (
            <span>
              {isRtl ? "تم التخطي:" : "Skipped:"}{" "}
              <strong dir="ltr" className="font-mono tabular-nums text-amber-300">
                {job.skipped.toLocaleString()}
              </strong>
            </span>
          )}

          {job.scheduledReboot > 0 && (
            <span>
              {isRtl ? "مع إعادة التشغيل:" : "On Reboot:"}{" "}
              <strong dir="ltr" className="font-mono tabular-nums text-amber-400">
                {job.scheduledReboot.toLocaleString()}
              </strong>
            </span>
          )}

          {job.failed > 0 && (
            <span>
              {isRtl ? "تعذر:" : "Failed:"}{" "}
              <strong dir="ltr" className="font-mono tabular-nums text-rose-400">
                {job.failed.toLocaleString()}
              </strong>
            </span>
          )}
        </div>

        <div className="flex flex-wrap items-center gap-3 shrink-0">
          {active && job.fontsPerSec > 0 && (
            <span className="inline-flex items-center gap-1 font-mono tabular-nums text-emerald-300">
              <Zap className="w-3 h-3" />
              <span dir="ltr">
                {Math.round(job.fontsPerSec).toLocaleString()}{" "}
                {isRtl ? "خط/ث" : "fonts/s"}
              </span>
            </span>
          )}

          {active && job.etaSeconds > 0 && (
            <span className="inline-flex items-center gap-1 font-mono tabular-nums text-[var(--color-text-header)]">
              <Clock className="w-3 h-3 text-[var(--color-action)]" />
              <span>
                {isRtl ? "المتبقي:" : "ETA:"}{" "}
                {formatBatchEta(job.etaSeconds, isRtl)}
              </span>
            </span>
          )}

          {!active && job.elapsedSeconds > 0 && (
            <span className="inline-flex items-center gap-1 font-mono tabular-nums text-[var(--color-text-dim)]">
              <Clock className="w-3 h-3" />
              <span dir="ltr">{job.elapsedSeconds.toFixed(1)}s</span>
            </span>
          )}
        </div>
      </div>

      {/* Live Current Font / Family Indicator */}
      {active && job.currentFont && (
        <div className="text-[10px] font-mono text-[var(--color-text-dim)] truncate flex items-center gap-1.5 pt-0.5 border-t border-[var(--color-border-subtle)]">
          <span>
            {job.phase === "downloading"
              ? isRtl
                ? "العائلة الحالية:"
                : "Current Family:"
              : isRtl
                ? "الملف الحالي:"
                : "Current:"}
          </span>
          <span dir="ltr" className="truncate text-[var(--color-text-muted)]">
            {job.currentFont}
          </span>
        </div>
      )}

      {/* Detailed Post-Install Summary Report */}
      {showPostInstallReport && (
        <div
          data-testid="batch-job-post-install-summary"
          className="p-3 rounded-xl bg-[var(--color-back-main)]/75 border border-emerald-500/25 space-y-2.5"
        >
          <div className="text-[11px] font-bold text-emerald-300 flex items-center gap-1.5">
            <CheckCircle2 className="w-3.5 h-3.5 shrink-0" />
            <span>
              {isRtl
                ? "ملخص نتائج التثبيت التفصيلي"
                : "Detailed Post-Install Report"}
            </span>
          </div>

          <div className="grid grid-cols-2 sm:grid-cols-4 gap-2 text-[11px]">
            <div className="p-2 rounded-lg bg-[var(--color-back-card)] border border-sky-500/25">
              <div className="text-[10px] text-[var(--color-text-muted)]">
                {isRtl ? "ثُبّت محلياً" : "From Local Library"}
              </div>
              <div
                dir="ltr"
                className="font-mono tabular-nums font-black text-sm text-sky-400 mt-0.5"
              >
                {(job.localReadyCount ?? 0).toLocaleString()}
              </div>
            </div>
            <div className="p-2 rounded-lg bg-[var(--color-back-card)] border border-amber-500/25">
              <div className="text-[10px] text-[var(--color-text-muted)]">
                {isRtl ? "نُزّل من Google Fonts" : "From Google Fonts"}
              </div>
              <div
                dir="ltr"
                className="font-mono tabular-nums font-black text-sm text-amber-400 mt-0.5"
              >
                {(job.downloadedCount ?? 0).toLocaleString()}
              </div>
            </div>
            <div className="p-2 rounded-lg bg-[var(--color-back-card)] border border-emerald-500/25">
              <div className="text-[10px] text-[var(--color-text-muted)]">
                {isRtl ? "تم التثبيت بنجاح" : "Installed Successfully"}
              </div>
              <div
                dir="ltr"
                className="font-mono tabular-nums font-black text-sm text-emerald-400 mt-0.5"
              >
                {job.succeeded.toLocaleString()}
              </div>
            </div>
            <div className="p-2 rounded-lg bg-[var(--color-back-card)] border border-[var(--color-border)]">
              <div className="text-[10px] text-[var(--color-text-muted)]">
                {isRtl
                  ? "تم تخطيه (مثبت مسبقاً)"
                  : "Skipped (Already Installed)"}
              </div>
              <div
                dir="ltr"
                className="font-mono tabular-nums font-black text-sm text-[var(--color-text-header)] mt-0.5"
              >
                {(job.alreadyInstalledCount ?? job.skipped).toLocaleString()}
              </div>
            </div>
          </div>
        </div>
      )}

      {/* Explicit Warning List for Failed / Skipped Families */}
      {failedFamilies.length > 0 && (
        <div
          data-testid="batch-job-failed-families"
          className="p-3 rounded-xl bg-amber-500/10 border border-amber-500/35 space-y-2"
        >
          <div className="flex items-center gap-2 text-xs font-bold text-amber-300">
            <AlertTriangle className="w-4 h-4 text-amber-400 shrink-0" />
            <span>
              {isRtl
                ? `تعذر تثبيت ${failedFamilies.length} عائلة (تم التخطي مع توضيح السبب):`
                : `${failedFamilies.length} family/families could not be installed:`}
            </span>
          </div>

          <div className="space-y-1.5 max-h-40 overflow-y-auto pe-1">
            {failedFamilies.map((entry, idx) => (
              <div
                key={`${entry.family}-${idx}`}
                className="flex flex-wrap items-center justify-between gap-2 px-2.5 py-1.5 rounded-lg bg-[var(--color-back-main)]/75 border border-amber-500/25 text-[11px]"
              >
                <span
                  dir="ltr"
                  className="font-mono font-bold text-amber-200"
                >
                  {entry.family}
                </span>
                <span className="text-[var(--color-text-muted)]">
                  {entry.reason}
                </span>
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}
