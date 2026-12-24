import { safeFetchJson } from "./safeFetch";
import { upsertLiveOperation, OperationCategory } from "./operationsBus";

export interface BatchJobProgress {
  jobId: string;
  kind:
    | "install_all_system"
    | "uninstall_all_catalog"
    | "activate_all_ram"
    | "clean_user_fonts"
    | "restore_windows_fonts"
    | "install_essential_designer"
    | string;
  scope: "system" | "user" | "both" | "ram" | string;
  status: "queued" | "running" | "completed" | "cancelled" | "failed" | string;
  phase:
    | "scanning"
    | "downloading"
    | "installing"
    | "elevating"
    | "processing"
    | "registering"
    | "broadcasting"
    | "syncing"
    | "cancelling"
    | "done"
    | "cancelled"
    | "failed"
    | string;
  total: number;
  processed: number;
  succeeded: number;
  skipped: number;
  failed: number;
  scheduledReboot: number;
  percent: number;
  fontsPerSec: number;
  etaSeconds: number;
  elapsedSeconds: number;
  currentFont: string;
  elevated: boolean;
  cancelled: boolean;
  message: string;
  error?: string | null;
  backupId?: string | null;
  startedAt: number;
  updatedAt: number;
}

export function isBatchJobActive(job: BatchJobProgress | null | undefined): boolean {
  if (!job) return false;
  return job.status === "running" || job.status === "queued";
}

export async function fetchBatchJob(jobId: string): Promise<BatchJobProgress | null> {
  try {
    const res = await safeFetchJson<{ success?: boolean; job?: BatchJobProgress }>(
      `/api/batch-jobs/${encodeURIComponent(jobId)}`,
      { timeoutMs: 8000 },
    );
    return res?.job ?? null;
  } catch {
    return null;
  }
}

export async function fetchBatchJobs(): Promise<BatchJobProgress[]> {
  try {
    const res = await safeFetchJson<{ success?: boolean; jobs?: BatchJobProgress[] }>(
      "/api/batch-jobs",
      { timeoutMs: 8000 },
    );
    return Array.isArray(res?.jobs) ? res.jobs : [];
  } catch {
    return [];
  }
}

export async function cancelBatchJob(jobId: string): Promise<BatchJobProgress | null> {
  try {
    const res = await safeFetchJson<{ success?: boolean; job?: BatchJobProgress }>(
      `/api/batch-jobs/${encodeURIComponent(jobId)}/cancel`,
      { method: "POST", timeoutMs: 8000 },
    );
    return res?.job ?? null;
  } catch {
    return null;
  }
}

export function formatBatchEta(seconds: number, isRtl: boolean): string {
  if (!Number.isFinite(seconds) || seconds <= 0) {
    return isRtl ? "ثوانٍ معدودة" : "< 1s";
  }
  const s = Math.ceil(seconds);
  if (s < 60) {
    return isRtl ? `${s} ث` : `${s}s`;
  }
  const m = Math.floor(s / 60);
  const rem = s % 60;
  return isRtl ? `${m} د ${rem} ث` : `${m}m ${rem}s`;
}

export function getBatchJobTitle(kind: string, isRtl: boolean): string {
  switch (kind) {
    case "install_all_system":
      return isRtl
        ? "تثبيت الخطوط بشكل دائم في خطوط النظام (C:\\Windows\\Fonts)"
        : "Permanent System Font Installation (C:\\Windows\\Fonts)";
    case "uninstall_all_catalog":
      return isRtl
        ? "إلغاء تثبيت خطوط الحزم السحابية من النظام والمستخدم"
        : "Uninstalling Cloud Catalog Fonts (System & User)";
    case "activate_all_ram":
      return isRtl
        ? "تفعيل جميع خطوط الحزم السحابية بالرام"
        : "Activating Cloud Pack Fonts in RAM";
    case "clean_user_fonts":
      return isRtl
        ? "تنظيف خطوط المستخدم (AppData / HKCU)"
        : "Cleaning Windows User Fonts (AppData / HKCU)";
    case "restore_windows_fonts":
      return isRtl
        ? "استعادة وتنظيف خطوط نظام ويندوز"
        : "Restoring & Cleaning Windows System Fonts";
    case "install_essential_designer":
    case "essential_designer_install":
    case "install_essential_fonts":
      return isRtl
        ? "تثبيت حزمة المصمم الأساسية (~800 خط)"
        : "Installing Essential Designer Fonts (~800)";
    default:
      if (kind.toLowerCase().includes("essential")) {
        return isRtl
          ? "تثبيت حزمة المصمم الأساسية (~800 خط)"
          : "Installing Essential Designer Fonts (~800)";
      }
      return isRtl ? "معالجة الخطوط" : "Batch Font Operation";
  }
}

export function getBatchPhaseLabel(phase: string, isRtl: boolean): string {
  switch (phase) {
    case "scanning":
      return isRtl ? "فحص الخطوط المثبتة مسبقاً..." : "Scanning installed fonts...";
    case "downloading":
      return isRtl
        ? "جاري تنزيل عائلات التصميم المفقودة بالتوازي..."
        : "Downloading missing designer families in parallel...";
    case "installing":
      return isRtl
        ? "جاري تثبيت الخطوط المختارة في ويندوز..."
        : "Installing selected fonts into Windows...";
    case "elevating":
      return isRtl
        ? "بانتظار موافقة صلاحيات المسؤول (UAC)..."
        : "Waiting for Windows UAC approval...";
    case "processing":
      return isRtl ? "معالجة متوازية متعددة الأنوية..." : "Multi-core parallel processing...";
    case "registering":
      return isRtl
        ? "تحديث سجل خطوط ويندوز (Registry) دفعة واحدة..."
        : "Batch-updating Windows Font Registry...";
    case "broadcasting":
      return isRtl
        ? "تحديث ذاكرة النظام وإشعار برامج التصميم..."
        : "Broadcasting font update to Windows & apps...";
    case "syncing":
      return isRtl
        ? "مزامنة مكتبة خطوط Fontivo..."
        : "Synchronizing Fontivo font library...";
    case "cancelling":
      return isRtl ? "جاري إلغاء العملية بأمان..." : "Cancelling safely...";
    case "done":
      return isRtl ? "اكتملت العملية بنجاح" : "Completed successfully";
    case "cancelled":
      return isRtl ? "تم إلغاء العملية" : "Operation cancelled";
    case "failed":
      return isRtl ? "تعذر إتمام العملية" : "Operation failed";
    default:
      return phase;
  }
}

export function syncBatchJobToOperationsBus(
  job: BatchJobProgress,
  isRtl: boolean,
): void {
  const category: OperationCategory =
    job.kind === "restore_windows_fonts" || job.kind === "clean_user_fonts"
      ? "windows-restore"
      : "system";
  const status =
    job.status === "completed"
      ? "completed"
      : job.status === "failed"
        ? "failed"
        : job.status === "cancelled"
          ? "completed"
          : "running";

  upsertLiveOperation({
    id: job.jobId,
    title: getBatchJobTitle(job.kind, false),
    titleAr: getBatchJobTitle(job.kind, true),
    category,
    status,
    progressPercent: job.percent,
    stepLabel:
      job.status === "running"
        ? `${getBatchPhaseLabel(job.phase, false)} (${job.processed.toLocaleString()}/${job.total.toLocaleString()})`
        : job.message,
    stepLabelAr:
      job.status === "running"
        ? `${getBatchPhaseLabel(job.phase, true)} (${job.processed.toLocaleString()}/${job.total.toLocaleString()})`
        : job.message,
    itemsDone: job.processed,
    itemsTotal: job.total,
    error: job.error ?? null,
  });
}
