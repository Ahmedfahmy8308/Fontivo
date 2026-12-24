import { safeFetchJson } from "./safeFetch";
import { upsertLiveOperation, OperationCategory } from "./operationsBus";

export interface FailedFamilyEntry {
  family: string;
  reason: string;
}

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
  stepIndex?: number;
  stepTotal?: number;
  localReadyCount?: number;
  downloadedCount?: number;
  alreadyInstalledCount?: number;
  failedFamilies?: FailedFamilyEntry[];
}

export function normalizeBatchJobProgress(raw: any): BatchJobProgress {
  const rawFailed = raw?.failedFamilies ?? raw?.failed_families;
  const failedFamilies: FailedFamilyEntry[] | undefined = Array.isArray(rawFailed)
    ? rawFailed
        .filter((item: any) => item && typeof item === "object")
        .map((item: any) => ({
          family: String(item.family ?? item.name ?? ""),
          reason: String(item.reason ?? item.error ?? ""),
        }))
        .filter((item: FailedFamilyEntry) => item.family.length > 0)
    : undefined;

  const optNum = (a: unknown, b: unknown): number | undefined => {
    const val = a ?? b;
    if (val === undefined || val === null) return undefined;
    const n = Number(val);
    return Number.isFinite(n) ? n : undefined;
  };

  return {
    ...(raw as BatchJobProgress),
    jobId: String(raw?.jobId ?? raw?.job_id ?? ""),
    kind: String(raw?.kind ?? ""),
    scope: String(raw?.scope ?? ""),
    status: String(raw?.status ?? "running"),
    phase: String(raw?.phase ?? "processing"),
    total: Number(raw?.total ?? 0),
    processed: Number(raw?.processed ?? 0),
    succeeded: Number(raw?.succeeded ?? 0),
    skipped: Number(raw?.skipped ?? 0),
    failed: Number(raw?.failed ?? 0),
    scheduledReboot: Number(raw?.scheduledReboot ?? raw?.scheduled_reboot ?? 0),
    percent: Number(raw?.percent ?? 0),
    fontsPerSec: Number(raw?.fontsPerSec ?? raw?.fonts_per_sec ?? 0),
    etaSeconds: Number(raw?.etaSeconds ?? raw?.eta_seconds ?? 0),
    elapsedSeconds: Number(raw?.elapsedSeconds ?? raw?.elapsed_seconds ?? 0),
    currentFont: String(raw?.currentFont ?? raw?.current_font ?? ""),
    elevated: Boolean(raw?.elevated),
    cancelled: Boolean(raw?.cancelled),
    message: String(raw?.message ?? ""),
    error: raw?.error ?? null,
    backupId: raw?.backupId ?? raw?.backup_id ?? null,
    startedAt: Number(raw?.startedAt ?? raw?.started_at ?? 0),
    updatedAt: Number(raw?.updatedAt ?? raw?.updated_at ?? 0),
    stepIndex: optNum(raw?.stepIndex, raw?.step_index),
    stepTotal: optNum(raw?.stepTotal, raw?.step_total),
    localReadyCount: optNum(raw?.localReadyCount, raw?.local_ready_count),
    downloadedCount: optNum(raw?.downloadedCount, raw?.downloaded_count),
    alreadyInstalledCount: optNum(
      raw?.alreadyInstalledCount,
      raw?.already_installed_count,
    ),
    failedFamilies,
  };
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
    return res?.job ? normalizeBatchJobProgress(res.job) : null;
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
    return Array.isArray(res?.jobs)
      ? res.jobs.map(normalizeBatchJobProgress)
      : [];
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
    return res?.job ? normalizeBatchJobProgress(res.job) : null;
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
