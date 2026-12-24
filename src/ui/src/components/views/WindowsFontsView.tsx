import React, { useState, useEffect } from "react";
import { createPortal } from "react-dom";
import {
  HardDrive,
  ShieldCheck,
  ShieldAlert,
  Search,
  RotateCcw,
  Trash2,
  CheckCircle2,
  AlertTriangle,
  Type,
  RefreshCw,
  Info,
  ChevronLeft,
  ChevronRight,
  FolderOpen,
  Layers,
  Undo2,
  History,
  Shield,
  Palette,
  Download,
  ChevronDown,
  ChevronUp,
  Check,
  Zap,
  FileArchive,
} from "lucide-react";
import {
  EssentialDesignerCatalogResponse,
  EssentialDesignerCategory,
} from "../../types/system";
import { safeFetch, safeFetchJson } from "../../utils/safeFetch";
import {
  BatchJobProgress,
  isBatchJobActive,
  fetchBatchJob,
  fetchBatchJobs,
  cancelBatchJob,
  normalizeBatchJobProgress,
  syncBatchJobToOperationsBus,
} from "../../utils/batchJobs";
import BatchJobProgressCard from "../common/BatchJobProgressCard";

const CORE_WINDOWS_FONT_FAMILIES = new Set([
  "segoe ui",
  "segoe ui variable",
  "segoe print",
  "segoe script",
  "arial",
  "arial black",
  "tahoma",
  "times new roman",
  "calibri",
  "calibri light",
  "consolas",
  "courier new",
  "verdana",
  "georgia",
  "trebuchet ms",
  "comic sans ms",
  "impact",
  "wingdings",
  "symbol",
  "marlett",
  "ms sans serif",
  "ms serif",
  "palatino linotype",
  "franklin gothic medium",
  "cambria",
  "candara",
  "constantia",
  "corbel",
  "ebrima",
  "gadugi",
  "leelawadee ui",
  "malgun gothic",
  "meiryo",
  "microsoft jhenghei",
  "microsoft yahei",
  "ms gothic",
  "ms gothic & ms ui gothic & ms pgothic",
  "ms mincho",
  "ms mincho & ms pmincho",
  "simsun",
  "simsun-extg",
  "yu gothic",
  "bahnschrift",
  "gabriola",
  "ink free",
  "sitka",
  "sylfaen",
  "aldhabi",
  "andalus",
  "arabic typesetting",
  "simplified arabic",
  "traditional arabic",
  "sakkal majalla",
  "urdu typesetting",
  "holomdl2 assets",
  "segoe mdl2 assets",
  "segoe fluent icons",
  "segoe ui emoji",
  "segoe ui historic",
  "segoe ui symbol",
  "microsoft sans serif",
  "sansserifcollection",
  "sans serif collection",
  "cascadia code",
  "cascadia mono",
  "leelauib",
  "courier 10,12,15",
  "courier 10,12,15 (120)",
  "ms serif 8,10,12,14,18,24",
  "ms serif 8,10,12,14,18,24 (120)",
  "ms sans serif 8,10,12,14,18,24",
  "small fonts",
  "terminal",
  "fixedsys",
  "modern",
  "roman",
  "script",
  "mv boli",
  "myanmar text",
  "mongolian baiti",
  "microsoft himalaya",
  "microsoft new tai lue",
  "microsoft phagspa",
  "microsoft tai le",
  "microsoft yi baiti",
  "microsoft uighur",
  "dengxian",
  "simhei",
  "kaiti",
  "fangsong",
]);

const ESSENTIAL_CREATIVE_FONT_FAMILIES = new Set([
  // Latin / Global
  "roboto",
  "open sans",
  "montserrat",
  "lato",
  "poppins",
  "inter",
  "oswald",
  "raleway",
  "playfair display",
  "bebas neue",
  "nunito",
  "ubuntu",
  "merriweather",
  "pt sans",
  "pt serif",
  "lora",
  "rubik",
  "work sans",
  "fira sans",
  "fira code",
  "barlow",
  "quicksand",
  "source sans pro",
  "source serif pro",
  "source code pro",
  "mulish",
  "inconsolata",
  "cinzel",
  "anton",
  "comfortaa",
  "lobster",
  "pacifico",
  "dancing script",
  "caveat",
  "abril fatface",
  "zilla slab",
  "helvetica",
  "futura",
  "din",
  "proxima nova",
  "gotham",
  "bodoni",
  "didot",
  "baskerville",
  "avenir",
  "univers",
  "optima",
  "gill sans",
  "clarendon",
  "rockwell",
  "frutiger",
  "akzidenz-grotesk",
  "eurostile",
  "trajan",
  "copperplate",
  "caslon",
  "avant garde",
  "myriad pro",
  "minion pro",
  "aller",
  "exo",
  "titillium web",
  "cabin",
  "karla",
  "dm sans",
  "dm serif display",
  "space grotesk",
  "syne",
  "clash display",
  "general sans",
  "satoshi",
  "cabinet grotesk",
  "plus jakarta sans",
  "manrope",
  "outfit",
  "lexend",
  "geist",
  "public sans",
  "instrument sans",
  "figtree",
  "onest",
  "urbanist",
  "albert sans",
  "be vietnam pro",
  "ibm plex sans",
  "source sans 3",
  "noto sans",
  "atkinson hyperlegible",
  "hind",
  "heebo",
  "sora",
  "epilogue",
  "red hat display",
  "bricolage grotesque",
  "bricolage grotesk",
  "archivo",
  "archivo black",
  "jost",
  "exo 2",
  "prompt",
  "kanit",
  "chivo",
  "commissioner",
  "cormorant garamond",
  "fraunces",
  "bodoni moda",
  "libre baskerville",
  "eb garamond",
  "crimson pro",
  "source serif 4",
  "spectral",
  "bitter",
  "newsreader",
  "prata",
  "instrument serif",
  "zodiak",
  "josefin sans",
  "league spartan",
  "tenor sans",
  "marcellus",
  "antonio",
  "barlow condensed",
  "big shoulders",
  "league gothic",
  "teko",
  "staatliches",
  "fjalla one",
  "bungee",
  "black ops one",
  "righteous",
  "russo one",
  "chakra petch",
  "montserrat alternates",
  "unbounded",
  "dela gothic one",
  "secular one",
  "alfa slab one",
  "paytone one",
  "permanent marker",
  "jetbrains mono",
  "ibm plex mono",
  "geist mono",
  "roboto mono",
  "space mono",
  "share tech mono",
  // Arabic Essentials
  "cairo",
  "tajawal",
  "almarai",
  "el messiri",
  "amiri",
  "amiri quran",
  "changa",
  "alexandria",
  "readex pro",
  "ibm plex sans arabic",
  "noto sans arabic",
  "noto kufi arabic",
  "noto naskh arabic",
  "lateef",
  "reem kufi",
  "reem kufi fun",
  "mada",
  "katibeh",
  "lalezar",
  "harmattan",
  "aref ruqaa",
  "mirza",
  "scheherazade",
  "kufam",
  "vazirmatn",
  "baloo bhaijaan",
  "zain",
  "marhey",
  "rakkas",
  "lemonada",
  "gulzar",
  "handjet",
  "markazi text",
  "qahiri",
  "alhurra",
  "ge ss",
  "din next lt arabic",
  "sakkal",
  "hacen",
  "sultan",
  "aljazeera",
  "alarabiya",
  "al-arabiya",
  "droid arabic kufi",
  "droid arabic naskh",
  "dubai",
  "boutros",
  "kacst",
  "neo sans arabic",
  "frutiger arabic",
  "helvetica arabic",
  "bukra",
  "thuluth",
  "waseem",
  "nadine",
]);

export function isFallbackCreativeFont(font: any): boolean {
  const fam = (font?.family || font?.name || "").toLowerCase().trim();
  for (const prefix of ESSENTIAL_CREATIVE_FONT_FAMILIES) {
    if (fam.includes(prefix)) return true;
  }
  return false;
}

export function classifyWindowsFont(f: any) {
  const famLower = (f?.family || f?.name || "").toLowerCase().trim();
  const isCore = Boolean(
    f?.isSystemCore ||
      f?.is_system_core ||
      CORE_WINDOWS_FONT_FAMILIES.has(famLower),
  );
  // Trust backend isEssentialCreative FIRST, with synced client fallback
  const backendEssential = Boolean(
    f?.isEssentialCreative ?? f?.is_essential_creative,
  );
  const isCreative =
    !isCore && (backendEssential || isFallbackCreativeFont(f));
  const hiveUpper = String(f?.hive || "HKLM").toUpperCase();
  const isUserHive =
    hiveUpper === "HKCU" ||
    String(f?.path || "")
      .toLowerCase()
      .includes("\\microsoft\\windows\\fonts\\");
  return {
    ...f,
    hive: isUserHive ? "HKCU" : "HKLM",
    isUserHive,
    isSystemCore: isCore,
    isEssentialCreative: isCreative,
    isCreative,
    isUninstallable: !isCore,
    format: f?.format || (f?.path?.endsWith(".otf") ? "OTF" : "TTF"),
  };
}

export function normalizeEssentialDesignerCatalog(
  raw: any,
): EssentialDesignerCatalogResponse | null {
  if (!raw || typeof raw !== "object") return null;
  const rawCats: any[] = Array.isArray(raw.categories) ? raw.categories : [];
  const categories: EssentialDesignerCategory[] = rawCats
    .filter((c) => c && typeof c === "object")
    .map((c: any) => {
      const families = Array.isArray(c.families)
        ? c.families.map((f: any) =>
            typeof f === "string"
              ? { name: f, installed: false, localAvailable: false }
              : {
                  name: String(f?.name ?? ""),
                  installed: Boolean(f?.installed),
                  localAvailable: Boolean(
                    f?.localAvailable ?? f?.local_available,
                  ),
                },
          )
        : [];
      const familyCount = Number(
        c.familyCount ?? c.family_count ?? families.length,
      );
      const installedFamiliesCount = Number(
        c.installedFamiliesCount ??
          c.installed_families_count ??
          families.filter((f: any) => f.installed).length,
      );
      const localOnlyFamiliesCount = Number(
        c.localOnlyFamiliesCount ??
          c.local_only_families_count ??
          families.filter((f: any) => !f.installed && f.localAvailable).length,
      );
      const googleDownloadFamiliesCount = Number(
        c.googleDownloadFamiliesCount ??
          c.google_download_families_count ??
          families.filter((f: any) => !f.installed && !f.localAvailable).length,
      );
      return {
        id: String(c.id ?? ""),
        nameEn: String(c.nameEn ?? c.name_en ?? c.id ?? ""),
        nameAr: String(c.nameAr ?? c.name_ar ?? c.nameEn ?? c.id ?? ""),
        descriptionEn: c.descriptionEn ?? c.description_en ?? "",
        descriptionAr: c.descriptionAr ?? c.description_ar ?? "",
        familyCount: Number.isFinite(familyCount) ? familyCount : families.length,
        estimatedFonts: Number(c.estimatedFonts ?? c.estimated_fonts ?? 0),
        installedFamiliesCount: Number.isFinite(installedFamiliesCount)
          ? installedFamiliesCount
          : 0,
        installedFontsCount: Number(
          c.installedFontsCount ?? c.installed_fonts_count ?? 0,
        ),
        localOnlyFamiliesCount: Number.isFinite(localOnlyFamiliesCount)
          ? localOnlyFamiliesCount
          : 0,
        googleDownloadFamiliesCount: Number.isFinite(googleDownloadFamiliesCount)
          ? googleDownloadFamiliesCount
          : 0,
        families,
      };
    });

  const installedFamiliesCount = Number(
    raw.installedFamiliesCount ??
      raw.installed_families_count ??
      categories.reduce((acc, c) => acc + c.installedFamiliesCount, 0),
  );
  const localOnlyFamiliesCount = Number(
    raw.localOnlyFamiliesCount ??
      raw.local_only_families_count ??
      categories.reduce((acc, c) => acc + (c.localOnlyFamiliesCount ?? 0), 0),
  );
  const googleDownloadFamiliesCount = Number(
    raw.googleDownloadFamiliesCount ??
      raw.google_download_families_count ??
      categories.reduce(
        (acc, c) => acc + (c.googleDownloadFamiliesCount ?? 0),
        0,
      ),
  );

  return {
    success: raw.success !== false,
    targetTotalFonts: Number(
      raw.targetTotalFonts ?? raw.target_total_fonts ?? 1000,
    ),
    windowsCoreCount: Number(
      raw.windowsCoreCount ?? raw.windows_core_count ?? 0,
    ),
    essentialInstalledCount: Number(
      raw.essentialInstalledCount ?? raw.essential_installed_count ?? 0,
    ),
    essentialTargetCount: Number(
      raw.essentialTargetCount ?? raw.essential_target_count ?? 800,
    ),
    localReadyCount: Number(
      raw.localReadyCount ?? raw.local_ready_count ?? 0,
    ),
    totalCatalogFamilies: Number(
      raw.totalCatalogFamilies ??
        raw.total_catalog_families ??
        categories.reduce((acc, c) => acc + c.familyCount, 0),
    ),
    installedFamiliesCount: Number.isFinite(installedFamiliesCount)
      ? installedFamiliesCount
      : 0,
    localOnlyFamiliesCount: Number.isFinite(localOnlyFamiliesCount)
      ? localOnlyFamiliesCount
      : 0,
    googleDownloadFamiliesCount: Number.isFinite(googleDownloadFamiliesCount)
      ? googleDownloadFamiliesCount
      : 0,
    categories,
  };
}

export function buildEssentialInstallPayload(options: {
  scope: "system" | "user";
  categories: string[];
}) {
  return {
    scope: options.scope,
    categories: options.categories,
    async: true,
  };
}

export default function WindowsFontsView({
  onRefreshStats,
  t = {},
  isRtl = false,
  initialEssentialCatalog = null,
  initialFonts = null,
  initialShowRestoreModal = false,
  initialRestoreModalView = "options",
  initialActiveBatchJob = null,
}: any) {
  const [fonts, setFonts] = useState<any[]>(() =>
    Array.isArray(initialFonts) ? initialFonts.map(classifyWindowsFont) : [],
  );
  const [loading, setLoading] = useState(false);
  const [searchQuery, setSearchQuery] = useState("");
  const [categoryFilter, setCategoryFilter] = useState("all"); // 'all' | 'core' | 'creative' | 'user'
  const [previewText, setPreviewText] = useState(
    isRtl
      ? "أبجد هوز حطي كلمن سعفص قرشت ثخذ ضظغ"
      : "The quick brown fox jumps over the lazy dog 12345",
  );
  const [fontSize, setFontSize] = useState(24);
  const [isRestoring, setIsRestoring] = useState(false);
  const [activeBatchJob, setActiveBatchJob] =
    useState<BatchJobProgress | null>(() =>
      initialActiveBatchJob
        ? normalizeBatchJobProgress(initialActiveBatchJob)
        : null,
    );
  const [isCancellingJob, setIsCancellingJob] = useState(false);
  const [confirmCleanUser, setConfirmCleanUser] = useState(false);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [uninstallingId, setUninstallingId] = useState<any>(null);
  const [feedback, setFeedback] = useState<any>(null);
  const [showRestoreModal, setShowRestoreModal] = useState(
    Boolean(initialShowRestoreModal),
  );
  const [restoreModalView, setRestoreModalView] = useState<
    "options" | "essential_designer"
  >(
    initialRestoreModalView === "essential_designer"
      ? "essential_designer"
      : "options",
  );
  const [showBackupsModal, setShowBackupsModal] = useState(false);
  const [backups, setBackups] = useState<any[]>([]);
  const [isAdmin, setIsAdmin] = useState<boolean>(false);
  const [adminStatusLoaded, setAdminStatusLoaded] = useState<boolean>(false);
  const [isElevating, setIsElevating] = useState<boolean>(false);
  const [currentPage, setCurrentPage] = useState(1);
  const PAGE_SIZE = 36;

  // Essential Designer ~800 Fonts Profile State (configured inside Restore & Manage modal)
  const normalizedInitialCatalog = initialEssentialCatalog
    ? normalizeEssentialDesignerCatalog(initialEssentialCatalog)
    : null;
  const [essentialCatalog, setEssentialCatalog] =
    useState<EssentialDesignerCatalogResponse | null>(normalizedInitialCatalog);
  const [loadingEssentialCatalog, setLoadingEssentialCatalog] = useState(false);
  const [selectedEssentialCategories, setSelectedEssentialCategories] =
    useState<string[]>(() =>
      normalizedInitialCatalog
        ? normalizedInitialCatalog.categories.map((c) => c.id)
        : [],
    );
  const [expandedEssentialCategories, setExpandedEssentialCategories] =
    useState<Record<string, boolean>>({});
  const [essentialInstallScope, setEssentialInstallScope] = useState<
    "system" | "user"
  >("system");
  const [isInstallingEssential, setIsInstallingEssential] = useState(false);
  const [isImportingZip, setIsImportingZip] = useState<boolean>(false);

  const fetchInstalledFonts = async () => {
    setLoading(true);
    setLoadError(null);
    try {
      const data = await safeFetchJson<any>("/api/system/windows-fonts", {
        timeoutMs: 45000,
      });
      if (Array.isArray(data)) {
        const enriched = data.map(classifyWindowsFont);
        setFonts(enriched);
        setLoading(false);
        return;
      }

      setLoadError(
        isRtl
          ? "تعذر قراءة قائمة خطوط ويندوز حالياً. اضغط تحديث للمحاولة مرة أخرى."
          : "Unable to enumerate Windows fonts right now. Click Refresh to try again.",
      );
    } catch (e: any) {
      console.error(e);
      setLoadError(
        e?.message ||
          (isRtl
            ? "حدث خطأ أثناء قراءة خطوط النظام والمستخدم."
            : "Error reading Windows System & User fonts."),
      );
    } finally {
      setLoading(false);
    }
  };

  const fetchBackups = async () => {
    try {
      const data = await safeFetchJson<any>(
        "/api/system/windows-fonts/backups",
        { timeoutMs: 5000 },
      );
      if (Array.isArray(data)) {
        setBackups(data);
      }
    } catch (e) {
      console.error(e);
    }
  };

  const fetchAdminStatus = async () => {
    try {
      const data = await safeFetchJson<any>("/api/system/admin-status", {
        timeoutMs: 4000,
      });
      if (data && typeof data.isAdmin === "boolean") {
        setIsAdmin(data.isAdmin);
      }
    } catch {
      // Keep safe least-privilege default (false)
    } finally {
      setAdminStatusLoaded(true);
    }
  };

  const fetchEssentialDesigner = async () => {
    setLoadingEssentialCatalog(true);
    try {
      const data = await safeFetchJson<any>("/api/system/essential-designer", {
        timeoutMs: 8000,
        cache: "no-store",
      });
      const normalized = normalizeEssentialDesignerCatalog(data);
      if (normalized) {
        setEssentialCatalog(normalized);
        setSelectedEssentialCategories((prev) =>
          prev.length > 0 ? prev : normalized.categories.map((c) => c.id),
        );
      }
    } catch (e) {
      console.error(e);
    } finally {
      setLoadingEssentialCatalog(false);
    }
  };

  useEffect(() => {
    fetchAdminStatus();
    fetchInstalledFonts();
    fetchBackups();
    fetchEssentialDesigner();

    let mounted = true;
    fetchBatchJobs().then((jobs) => {
      if (!mounted) return;
      const runningWinJob = jobs.find(
        (j) =>
          isBatchJobActive(j) &&
          (j.kind === "restore_windows_fonts" ||
            j.kind === "clean_user_fonts" ||
            j.kind.toLowerCase().includes("essential")),
      );
      if (runningWinJob) {
        setActiveBatchJob(runningWinJob);
        if (runningWinJob.kind.toLowerCase().includes("essential")) {
          setIsInstallingEssential(true);
        } else {
          setIsRestoring(true);
        }
      }
    });
    return () => {
      mounted = false;
    };
  }, []);

  useEffect(() => {
    if (!activeBatchJob || !isBatchJobActive(activeBatchJob)) return;
    const jobId = activeBatchJob.jobId;
    let cancelled = false;

    const timer = window.setInterval(async () => {
      const updated = await fetchBatchJob(jobId);
      if (cancelled || !updated) return;
      setActiveBatchJob(updated);
      syncBatchJobToOperationsBus(updated, isRtl);

      if (!isBatchJobActive(updated)) {
        window.clearInterval(timer);
        setIsRestoring(false);
        setIsInstallingEssential(false);
        setIsCancellingJob(false);

        if (updated.status === "cancelled" || updated.cancelled) {
          setFeedback({
            type: "warning",
            text:
              updated.message ||
              (isRtl ? "تم إلغاء العملية." : "Operation was cancelled."),
          });
        } else if (updated.status === "failed") {
          setFeedback({
            type: "error",
            text:
              updated.error ||
              updated.message ||
              (isRtl
                ? "فشل تنفيذ العملية."
                : "Failed to execute operation."),
          });
        } else {
          const elevatedSuffix = updated.elevated
            ? isRtl
              ? " (تمت الترقية المؤقتة عبر UAC بنجاح)"
              : " (completed via on-demand UAC elevation)"
            : "";
          setFeedback({
            type:
              updated.succeeded === 0 &&
              updated.scheduledReboot === 0 &&
              updated.skipped > 0
                ? "warning"
                : "success",
            text: updated.message + elevatedSuffix,
          });
        }

        fetchInstalledFonts();
        fetchBackups();
        fetchAdminStatus();
        fetchEssentialDesigner();
        if (onRefreshStats) onRefreshStats();
      }
    }, 350);

    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
  }, [activeBatchJob?.jobId, activeBatchJob?.status, isRtl]);

  const handleToggleEssentialCategory = (categoryId: string) => {
    setSelectedEssentialCategories((prev) =>
      prev.includes(categoryId)
        ? prev.filter((id) => id !== categoryId)
        : [...prev, categoryId],
    );
  };

  const handleToggleExpandEssentialCategory = (categoryId: string) => {
    setExpandedEssentialCategories((prev) => ({
      ...prev,
      [categoryId]: !prev[categoryId],
    }));
  };

  const handleInstallEssentialDesigner = async () => {
    if (isInstallingEssential || isRestoring) {
      return;
    }
    if (
      essentialCategories.length > 0 &&
      selectedEssentialCategories.length === 0
    ) {
      return;
    }
    setIsInstallingEssential(true);
    setFeedback(null);
    setShowRestoreModal(false);
    setRestoreModalView("options");

    try {
      const payload = buildEssentialInstallPayload({
        scope: essentialInstallScope,
        categories: selectedEssentialCategories,
      });
      const res = await safeFetch("/api/system/essential-designer/install", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(payload),
        timeoutMs: 25000,
      });

      const data = res ? await res.json().catch(() => ({})) : {};
      if (res && res.ok && data.success !== false && (data.job || data.jobId)) {
        const job: BatchJobProgress = data.job
          ? normalizeBatchJobProgress(data.job)
          : {
              jobId: String(data.jobId),
              kind: "install_essential_designer",
              scope: essentialInstallScope,
              status: "running",
              phase: "scanning",
              stepIndex: 1,
              stepTotal: 3,
              total: 0,
              processed: 0,
              succeeded: 0,
              skipped: 0,
              failed: 0,
              scheduledReboot: 0,
              percent: 0,
              fontsPerSec: 0,
              etaSeconds: 0,
              elapsedSeconds: 0,
              currentFont: "",
              elevated: essentialInstallScope === "system",
              cancelled: false,
              message: isRtl
                ? "جاري تجهيز تثبيت حزمة المصمم الأساسية..."
                : "Preparing Essential Designer fonts installation...",
              startedAt: Date.now(),
              updatedAt: Date.now(),
            };
        setActiveBatchJob(job);
        syncBatchJobToOperationsBus(job, isRtl);
        if (!isBatchJobActive(job)) {
          setIsInstallingEssential(false);
          setFeedback({ type: "success", text: job.message });
          fetchInstalledFonts();
          fetchEssentialDesigner();
          if (onRefreshStats) onRefreshStats();
        }
      } else {
        throw new Error(
          data.error ||
            (isRtl
              ? "تعذر بدء تثبيت حزمة المصمم الأساسية"
              : "Failed to start Essential Designer installation"),
        );
      }
    } catch (e: any) {
      setIsInstallingEssential(false);
      setFeedback({
        type: "error",
        text:
          e?.message ||
          (isRtl
            ? "فشل تثبيت خطوط التصميم الأساسية"
            : "Failed to install Essential Designer fonts"),
      });
    }
  };

  const handleCancelActiveJob = async () => {
    if (!activeBatchJob || !isBatchJobActive(activeBatchJob)) return;
    setIsCancellingJob(true);
    const updated = await cancelBatchJob(activeBatchJob.jobId);
    if (updated) {
      setActiveBatchJob(updated);
      syncBatchJobToOperationsBus(updated, isRtl);
    }
  };

  const handleImportPrivateZip = async () => {
    if (isImportingZip || isRestoring || isInstallingEssential) return;
    setIsImportingZip(true);
    try {
      const pick = await safeFetchJson<any>("/api/dialogs/pick-zip", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({}),
        timeoutMs: 60000,
      });
      if (!pick || !pick.success || !pick.path) {
        setIsImportingZip(false);
        return;
      }

      setShowRestoreModal(false);
      setRestoreModalView("options");

      const res = await safeFetchJson<any>("/api/fonts/import-zip", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          zipPath: pick.path,
          installToWindows: true,
          scope: "system",
        }),
        timeoutMs: 120000,
      });

      if (res && res.success) {
        const imported = Number(res.importedCount ?? 0);
        const families = Number(res.familiesCount ?? 0);
        if (res.job) {
          const normalized = normalizeBatchJobProgress(res.job);
          setActiveBatchJob(normalized);
          syncBatchJobToOperationsBus(normalized, isRtl);
        }
        setFeedback({
          type: "success",
          text: isRtl
            ? `تم استيراد ${imported} خط عبر ${families} عائلة من "${res.zipName || "ZIP"}"${res.job ? " وجاري التثبيت في ويندوز..." : ""}`
            : `Imported ${imported} fonts across ${families} families from "${res.zipName || "ZIP"}"${res.job ? " and installing into Windows..." : ""}`,
        });
        fetchInstalledFonts();
        onRefreshStats?.();
      } else {
        setFeedback({
          type: "error",
          text:
            res?.error ||
            (isRtl
              ? "فشل استيراد حزمة ZIP الخاصة."
              : "Failed to import private ZIP font pack."),
        });
      }
    } catch (e: any) {
      setFeedback({
        type: "error",
        text:
          e?.message ||
          (isRtl
            ? "فشل استيراد حزمة ZIP الخاصة."
            : "Failed to import private ZIP font pack."),
      });
    } finally {
      setIsImportingZip(false);
    }
  };

  const handleRestoreWithProfile = async (
    profile: "pure_windows" | "essential_creative" | "user_fonts_only",
  ) => {
    if (isRestoring) return;
    setIsRestoring(true);
    setFeedback(null);
    setShowRestoreModal(false);
    setConfirmCleanUser(false);

    try {
      const endpoint =
        profile === "user_fonts_only"
          ? "/api/system/windows-fonts/clean-user"
          : "/api/system/windows-fonts/restore-profile";
      const res = await safeFetch(endpoint, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ profile, async: true }),
        timeoutMs: 20000,
      });

      const data = res ? await res.json().catch(() => ({})) : {};
      if (res && res.ok && data.success !== false && data.job) {
        const job: BatchJobProgress = normalizeBatchJobProgress(data.job);
        setActiveBatchJob(job);
        syncBatchJobToOperationsBus(job, isRtl);
        if (!isBatchJobActive(job)) {
          setIsRestoring(false);
          setFeedback({ type: "success", text: job.message });
          fetchInstalledFonts();
          fetchBackups();
          fetchEssentialDesigner();
          if (onRefreshStats) onRefreshStats();
        }
      } else {
        throw new Error(
          data.error ||
            (isRtl
              ? "فشل بدء عملية الاستعادة والتنظيف"
              : "Failed to start restoration & cleanup"),
        );
      }
    } catch (e: any) {
      setIsRestoring(false);
      setFeedback({
        type: "error",
        text:
          e?.message ||
          (isRtl
            ? "فشل تنفيذ استعادة الخطوط"
            : "Failed to execute restoration"),
      });
    }
  };

  const handleOpenBackupFolder = async (folderPath: string) => {
    try {
      await fetch("/api/system/windows-fonts/open-folder", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ path: folderPath }),
      });
    } catch (e) {
      console.error(e);
    }
  };

  const handleUndoBackup = async (backupId: string) => {
    setFeedback(null);
    try {
      const res = await fetch("/api/system/windows-fonts/undo-backup", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ backupId }),
      });
      const data = await res.json().catch(() => ({}));
      if (data.cancelled) {
        setFeedback({
          type: "warning",
          text: isRtl
            ? "تم إلغاء طلب صلاحيات المسؤول (UAC). لم يتم استرجاع النسخة الاحتياطية."
            : "Administrator elevation (UAC) was cancelled. Backup rollback was not performed.",
        });
        return;
      }
      if (res.ok && data.success) {
        const restored = data.restoredCount ?? 0;
        const elevatedSuffix = data.elevated
          ? isRtl
            ? " عبر صلاحيات المسؤول (UAC)"
            : " via on-demand UAC elevation"
          : "";
        setFeedback({
          type: "success",
          text: isRtl
            ? `تم استرجاع ${restored} خطاً من النسخة الاحتياطية بنجاح${elevatedSuffix}!`
            : `Successfully restored ${restored} fonts from backup${elevatedSuffix}!`,
        });
        fetchInstalledFonts();
        fetchBackups();
        fetchEssentialDesigner();
        if (onRefreshStats) onRefreshStats();
      } else {
        throw new Error(
          data.error ||
            (isRtl
              ? "فشل استرجاع النسخة الاحتياطية"
              : "Failed to restore backup"),
        );
      }
    } catch (e: any) {
      setFeedback({
        type: "error",
        text:
          e?.message ||
          (isRtl
            ? "فشل استرجاع النسخة الاحتياطية"
            : "Failed to restore backup"),
      });
    }
  };

  const handleDeleteBackup = async (backupId: string) => {
    try {
      const res = await fetch("/api/system/windows-fonts/backups/delete", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ backupId }),
      });
      const data = await res.json().catch(() => ({}));
      if (res.ok && data.success) {
        setBackups((prev) => prev.filter((item) => item.id !== backupId));
      }
    } catch (e) {
      console.error(e);
    }
  };

  const handleRelaunchAdmin = async () => {
    setIsElevating(true);
    setFeedback(null);
    try {
      const res = await fetch("/api/system/relaunch-admin", { method: "POST" });
      const data = await res.json().catch(() => ({}));
      if (data.cancelled) {
        setFeedback({
          type: "warning",
          text: isRtl
            ? "تم إلغاء طلب الترقية إلى صلاحيات المسؤول (UAC). يمكنك الاستمرار بالوضع القياسي وستُطلب الصلاحيات تلقائياً عند الحاجة."
            : "UAC elevation was cancelled. You can continue in standard mode — elevation will be requested automatically only when modifying system fonts.",
        });
      } else if (res.ok && data.success) {
        setFeedback({
          type: "success",
          text: isRtl
            ? "جاري إعادة تشغيل Fontivo بصلاحيات المسؤول..."
            : "Relaunching Fontivo with Administrator privileges...",
        });
      } else {
        throw new Error(
          data.error ||
            (isRtl
              ? "تعذر طلب صلاحيات المسؤول"
              : "Failed to request Administrator privileges"),
        );
      }
    } catch (e: any) {
      setFeedback({
        type: "error",
        text:
          e?.message ||
          (isRtl
            ? "تعذر طلب صلاحيات المسؤول"
            : "Failed to request Administrator privileges"),
      });
    } finally {
      setIsElevating(false);
    }
  };

  const handleUninstallUserFont = async (font: any) => {
    if (font.isSystemCore) return;
    setUninstallingId(font.id);
    setFeedback(null);
    try {
      const res = await fetch("/api/system/windows-fonts/uninstall", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ name: font.name, path: font.path }),
      });
      const data = await res.json().catch(() => ({}));
      if (data.cancelled) {
        setFeedback({
          type: "warning",
          text: isRtl
            ? "تم إلغاء طلب صلاحيات المسؤول (UAC). لم يتم حذف الخط من النظام."
            : "Administrator elevation (UAC) was cancelled. Font was not uninstalled.",
        });
        return;
      }
      if (res.ok && data.success) {
        const elevatedSuffix = data.elevated
          ? isRtl
            ? " (عبر UAC)"
            : " (via UAC elevation)"
          : "";
        const customMessage =
          typeof data.message === "string" &&
          (data.message.includes("جدولة") || data.message.includes("scheduled"))
            ? data.message
            : null;
        setFeedback({
          type: customMessage ? "warning" : "success",
          text:
            (customMessage ||
              (isRtl
                ? `تم إلغاء تثبيت الخط "${font.name || font.family}" من نظام ويندوز بنجاح`
                : `Successfully uninstalled "${font.name || font.family}" from Windows`)) +
            elevatedSuffix,
        });
        setFonts((prev) => prev.filter((f) => f.id !== font.id));
        fetchEssentialDesigner();
        if (onRefreshStats) onRefreshStats();
      } else {
        throw new Error(
          data.error ||
            (isRtl ? "فشل إلغاء تثبيت الخط" : "Failed to uninstall font"),
        );
      }
    } catch (e: any) {
      setFeedback({
        type: "error",
        text:
          e?.message ||
          (isRtl ? "فشل إلغاء تثبيت الخط" : "Failed to uninstall font"),
      });
    } finally {
      setUninstallingId(null);
    }
  };

  useEffect(() => {
    setCurrentPage(1);
  }, [searchQuery, categoryFilter]);

  // Filtered fonts computation
  const filteredFonts = fonts.filter((f) => {
    const famLower = (f.family || f.name || "").toLowerCase();
    const matchesSearch =
      !searchQuery ||
      famLower.includes(searchQuery.toLowerCase()) ||
      (f.path || "").toLowerCase().includes(searchQuery.toLowerCase());
    if (!matchesSearch) return false;

    if (categoryFilter === "core") return f.isSystemCore;
    if (categoryFilter === "creative") return f.isCreative;
    if (categoryFilter === "user") return !f.isSystemCore && !f.isCreative;
    if (categoryFilter === "user-hive") return Boolean(f.isUserHive);
    return true;
  });

  const coreCount = fonts.filter((f) => f.isSystemCore).length;
  const creativeCount = fonts.filter((f) => f.isCreative).length;
  const userCount = fonts.filter(
    (f) => !f.isSystemCore && !f.isCreative,
  ).length;
  const userHiveCount = fonts.filter((f) => Boolean(f.isUserHive)).length;
  const systemHiveCount = fonts.length - userHiveCount;

  const totalFonts = filteredFonts.length;
  const totalPages = Math.max(1, Math.ceil(totalFonts / PAGE_SIZE));
  const validCurrentPage = Math.min(Math.max(1, currentPage), totalPages);
  const startIndex = (validCurrentPage - 1) * PAGE_SIZE;
  const paginatedFonts = filteredFonts.slice(
    startIndex,
    startIndex + PAGE_SIZE,
  );
  const startItem = totalFonts === 0 ? 0 : startIndex + 1;
  const endItem = Math.min(startIndex + PAGE_SIZE, totalFonts);

  const pendingRebootCount = fonts.filter(
    (f) => Boolean(f.pendingRebootDelete),
  ).length;

  const essentialCategories = essentialCatalog?.categories ?? [];
  const essentialTargetTotal = essentialCatalog?.targetTotalFonts ?? 1000;
  const essentialWindowsCore =
    essentialCatalog?.windowsCoreCount ?? coreCount;
  const essentialInstalledCount =
    essentialCatalog?.essentialInstalledCount ?? creativeCount;
  const essentialTargetCount = essentialCatalog?.essentialTargetCount ?? 800;
  const essentialLocalReadyCount = essentialCatalog?.localReadyCount ?? 0;
  const workstationCurrentCount =
    essentialWindowsCore + essentialInstalledCount;
  const workstationProgressPct = Math.min(
    100,
    Math.round(
      (workstationCurrentCount / Math.max(1, essentialTargetTotal)) * 100,
    ),
  );
  const coreSegmentPct = Math.min(
    100,
    Math.round(
      (essentialWindowsCore / Math.max(1, essentialTargetTotal)) * 100,
    ),
  );
  const essentialSegmentPct = Math.min(
    100 - coreSegmentPct,
    Math.round(
      (essentialInstalledCount / Math.max(1, essentialTargetTotal)) * 100,
    ),
  );
  const selectedCategoryItems = essentialCategories.filter((c) =>
    selectedEssentialCategories.includes(c.id),
  );
  const allCategoriesSelected =
    essentialCategories.length > 0 &&
    selectedCategoryItems.length === essentialCategories.length;
  const breakdownInstalledFamilies = allCategoriesSelected
    ? (essentialCatalog?.installedFamiliesCount ??
      selectedCategoryItems.reduce((s, c) => s + c.installedFamiliesCount, 0))
    : selectedCategoryItems.reduce((s, c) => s + c.installedFamiliesCount, 0);
  const breakdownLocalOnlyFamilies = allCategoriesSelected
    ? (essentialCatalog?.localOnlyFamiliesCount ??
      selectedCategoryItems.reduce(
        (s, c) => s + (c.localOnlyFamiliesCount ?? 0),
        0,
      ))
    : selectedCategoryItems.reduce(
        (s, c) => s + (c.localOnlyFamiliesCount ?? 0),
        0,
      );
  const breakdownGoogleDownloadFamilies = allCategoriesSelected
    ? (essentialCatalog?.googleDownloadFamiliesCount ??
      selectedCategoryItems.reduce(
        (s, c) => s + (c.googleDownloadFamiliesCount ?? 0),
        0,
      ))
    : selectedCategoryItems.reduce(
        (s, c) => s + (c.googleDownloadFamiliesCount ?? 0),
        0,
      );
  const selectedEstimatedFonts = selectedCategoryItems.reduce(
    (sum, c) => sum + (c.estimatedFonts || 0),
    0,
  );
  const installTargetLabel =
    selectedEstimatedFonts > 0
      ? selectedEstimatedFonts
      : essentialTargetCount;

  const canUsePortal =
    typeof document !== "undefined" &&
    typeof (document as any).createDocumentFragment === "function";

  const renderModal = (node: React.ReactNode) =>
    canUsePortal ? createPortal(node, document.body) : node;

  return (
    <div
      className="flex-1 flex flex-col overflow-hidden bg-[var(--color-back-main)] text-[var(--color-text-main)] select-none"
      dir={isRtl ? "rtl" : "ltr"}
    >
      {/* 1. Stacked Responsive Header & Management Actions */}
      <div className="p-4 sm:p-5 border-b border-[var(--color-border)] bg-[var(--color-back-header)]/50 shrink-0 space-y-3">
        {/* Row 1: Full-width Title + UAC Badge + Subtitle (never squeezed by buttons!) */}
        <div className="space-y-1.5 min-w-0">
          <div className="flex flex-wrap items-center gap-2.5 min-w-0">
            <HardDrive className="w-5 h-5 text-[var(--color-action)] shrink-0" />
            <h1 className="text-lg sm:text-xl font-black text-[var(--color-text-header)] tracking-tight leading-tight">
              {isRtl
                ? "مدير واستعادة خطوط نظام ويندوز"
                : "Windows System Fonts Manager"}
            </h1>

            {/* Administrator Status Shield Badge */}
            {isAdmin ? (
              <span
                className="flex items-center gap-1 text-[11px] font-mono px-2.5 py-0.5 rounded-full bg-emerald-500/15 text-emerald-400 border border-emerald-500/30 font-semibold whitespace-nowrap shrink-0"
                title={
                  isRtl
                    ? "البرنامج يعمل بكامل صلاحيات المسؤول لإدارة ملفات ريجستري وويندوز"
                    : "Fontivo is running with Administrator Privileges"
                }
              >
                <ShieldCheck className="w-3.5 h-3.5 shrink-0" />
                <span>{isRtl ? "وضع المسؤول" : "Admin Mode"}</span>
              </span>
            ) : (
              <button
                type="button"
                onClick={handleRelaunchAdmin}
                disabled={isElevating}
                className="flex items-center gap-1.5 text-[11px] font-mono px-2.5 py-0.5 rounded-full bg-amber-500/15 hover:bg-amber-500/25 text-amber-300 border border-amber-500/30 font-semibold transition cursor-pointer disabled:opacity-50 whitespace-nowrap shrink-0"
                title={
                  isRtl
                    ? "الوضع القياسي الآمن (تُطلب صلاحيات UAC تلقائياً عند التعديل، أو اضغط هنا لإعادة التشغيل كمسؤول)"
                    : "Standard Mode (UAC is requested automatically on-demand when modifying system fonts, or click to relaunch as Admin)"
                }
              >
                <ShieldAlert className="w-3.5 h-3.5 text-amber-400 shrink-0" />
                <span>
                  {isElevating
                    ? isRtl
                      ? "جاري طلب UAC..."
                      : "Requesting UAC..."
                    : adminStatusLoaded
                      ? isRtl
                        ? "الوضع القياسي · UAC"
                        : "Standard Mode · UAC"
                      : isRtl
                        ? "صلاحيات UAC"
                        : "UAC On-Demand"}
                </span>
              </button>
            )}
          </div>

          <p className="text-xs text-[var(--color-text-muted)] leading-relaxed max-w-4xl">
            {isRtl
              ? `يقرأ كافة الخطوط المثبتة من خطوط النظام (${systemHiveCount.toLocaleString()} في C:\\Windows\\Fonts) وخطوط المستخدم (${userHiveCount.toLocaleString()} في AppData) مع التنظيف والنسخ الاحتياطي الآمن.`
              : `Reads all installed fonts from System (${systemHiveCount.toLocaleString()} in C:\\Windows\\Fonts) and User (${userHiveCount.toLocaleString()} in AppData) with safe backup & cleanup.`}
          </p>
        </div>

        {/* Row 2: Clean Full-Width Action Buttons Strip */}
        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            onClick={() => {
              fetchInstalledFonts();
              fetchEssentialDesigner();
            }}
            disabled={loading || isRestoring || isInstallingEssential}
            className="h-9 px-3 rounded-xl bg-[var(--color-control)] hover:bg-[var(--color-control-hover)] border border-[var(--color-border)] text-xs font-semibold text-[var(--color-text-muted)] hover:text-[var(--color-text-header)] flex items-center gap-1.5 transition cursor-pointer disabled:opacity-50 whitespace-nowrap shrink-0"
            title={isRtl ? "تحديث قائمة الخطوط" : "Refresh installed fonts"}
          >
            <RefreshCw
              className={`w-3.5 h-3.5 shrink-0 ${loading ? "animate-spin text-[var(--color-action)]" : ""}`}
            />
            <span>{isRtl ? "تحديث" : "Refresh"}</span>
          </button>

          {/* Clean User Fonts Button (No UAC Needed) */}
          <button
            type="button"
            data-testid="win-clean-user-fonts-btn"
            onClick={() => setConfirmCleanUser((prev) => !prev)}
            disabled={isRestoring}
            className="h-9 px-3 rounded-xl bg-rose-500/12 hover:bg-rose-500/20 border border-rose-500/35 text-xs font-bold text-rose-300 flex items-center gap-1.5 transition cursor-pointer disabled:opacity-50 whitespace-nowrap shrink-0"
            title={
              isRtl
                ? "تنظيف خطوط المستخدم (AppData / HKCU) فقط مع حفظ نسخة احتياطية وبدون الحاجة لصلاحيات مسؤول"
                : "Clean User Fonts (AppData / HKCU) only with automatic backup and zero UAC needed"
            }
          >
            <Trash2 className="w-3.5 h-3.5 shrink-0" />
            <span>
              {isRtl
                ? `تنظيف خطوط المستخدم (${userHiveCount})`
                : `Clean User Fonts (${userHiveCount})`}
            </span>
          </button>

          {/* Backups Button */}
          {backups.length > 0 && (
            <button
              type="button"
              onClick={() => setShowBackupsModal(true)}
              className="h-9 px-3 rounded-xl bg-[var(--color-control)] hover:bg-[var(--color-control-hover)] border border-[var(--color-border)] text-xs font-semibold text-[var(--color-text-muted)] hover:text-[var(--color-text-header)] flex items-center gap-1.5 transition cursor-pointer whitespace-nowrap shrink-0"
              title={
                isRtl
                  ? "عرض النسخ الاحتياطية السابقة وإمكانية التراجع والاسترجاع"
                  : "View past backups & rollback"
              }
            >
              <History className="w-4 h-4 text-cyan-400 shrink-0" />
              <span>
                {isRtl
                  ? `النسخ الاحتياطية (${backups.length})`
                  : `Backups (${backups.length})`}
              </span>
            </button>
          )}

          {/* Restore & Manage Fonts Button (includes Essential Designer ~800 as 4th option) */}
          <button
            type="button"
            data-testid="win-restore-manage-btn"
            onClick={() => {
              setRestoreModalView("options");
              setShowRestoreModal(true);
            }}
            disabled={isRestoring}
            className="h-9 px-4 rounded-xl bg-[var(--color-action)] hover:bg-[var(--color-action-hover)] text-[#130C16] text-xs font-bold shadow-xs flex items-center gap-2 transition cursor-pointer disabled:opacity-50 whitespace-nowrap shrink-0"
            title={
              isRtl
                ? "خيارات استعادة وتنظيف خطوط ويندوز أو تثبيت حزمة المصمم الأساسية (~800 خط)"
                : "Restore, clean Windows fonts, or install the Essential Designer ~800 pack"
            }
          >
            <RotateCcw
              className={`w-4 h-4 shrink-0 ${isRestoring ? "animate-spin" : ""}`}
            />
            <span>
              {isRestoring
                ? isRtl
                  ? "جاري الاستعادة..."
                  : "Restoring..."
                : isRtl
                  ? "استعادة وإدارة الخطوط"
                  : "Restore & Manage Fonts"}
            </span>
          </button>
        </div>

        {/* Inline Confirm Strip for Clean User Fonts */}
        {confirmCleanUser && !isRestoring && (
          <div
            data-testid="win-clean-user-fonts-confirm"
            className="flex flex-col sm:flex-row sm:items-center justify-between gap-3 px-3.5 py-2.5 rounded-xl bg-rose-500/10 border border-rose-500/35"
          >
            <div className="flex items-start gap-2 text-xs text-rose-200 leading-relaxed">
              <AlertTriangle className="w-4 h-4 text-rose-400 shrink-0 mt-0.5" />
              <span>
                {isRtl
                  ? `سيتم تنظيف خطوط المستخدم المثبتة في AppData / HKCU (${userHiveCount.toLocaleString()} خط) وحفظ نسخة احتياطية كاملة منها بدون المساس بخطوط C:\\Windows\\Fonts وبدون طلب صلاحيات مسؤول.`
                  : `This cleans only per-user fonts in AppData / HKCU (${userHiveCount.toLocaleString()} fonts) with a full backup snapshot, leaving C:\\Windows\\Fonts untouched and requiring no UAC.`}
              </span>
            </div>
            <div className="flex items-center gap-2 shrink-0">
              <button
                type="button"
                onClick={() => setConfirmCleanUser(false)}
                className="h-8 px-3 rounded-lg bg-[var(--color-control)] hover:bg-[var(--color-control-hover)] border border-[var(--color-border)] text-xs font-semibold text-[var(--color-text-header)] transition cursor-pointer"
              >
                {isRtl ? "إلغاء" : "Cancel"}
              </button>
              <button
                type="button"
                data-testid="win-clean-user-fonts-confirm-btn"
                onClick={() => handleRestoreWithProfile("user_fonts_only")}
                className="h-8 px-3.5 rounded-lg bg-rose-600 hover:bg-rose-500 text-white text-xs font-bold transition cursor-pointer"
              >
                {isRtl ? "تأكيد تنظيف خطوط المستخدم" : "Confirm Clean User Fonts"}
              </button>
            </div>
          </div>
        )}

        {/* Live Progress Card for Essential Designer / Restore / Clean User Fonts */}
        {activeBatchJob && (
          <BatchJobProgressCard
            job={activeBatchJob}
            isRtl={isRtl}
            onCancel={handleCancelActiveJob}
            onDismiss={() => setActiveBatchJob(null)}
            cancelling={isCancellingJob}
          />
        )}

        {/* Load Error Banner */}
        {loadError && (
          <div className="p-3 rounded-xl border border-rose-500/35 bg-rose-500/10 text-rose-300 text-xs flex items-center justify-between gap-2">
            <div className="flex items-center gap-2">
              <AlertTriangle className="w-4 h-4 shrink-0" />
              <span>{loadError}</span>
            </div>
            <button
              type="button"
              onClick={fetchInstalledFonts}
              className="h-7 px-3 rounded-lg bg-rose-600 hover:bg-rose-500 text-white text-[11px] font-bold cursor-pointer shrink-0"
            >
              {isRtl ? "إعادة المحاولة" : "Retry"}
            </button>
          </div>
        )}

        {/* Feedback Banner */}
        {feedback && (
          <div
            className={`p-3 rounded-xl border text-xs flex items-center justify-between animate-in fade-in ${
              feedback.type === "error"
                ? "bg-rose-500/10 border-rose-500/30 text-rose-400"
                : feedback.type === "warning"
                  ? "bg-amber-500/10 border-amber-500/30 text-amber-300"
                  : "bg-emerald-500/10 border-emerald-500/30 text-emerald-400"
            }`}
          >
            <div className="flex items-center gap-2">
              {feedback.type === "error" || feedback.type === "warning" ? (
                <AlertTriangle className="w-4 h-4 shrink-0" />
              ) : (
                <CheckCircle2 className="w-4 h-4 shrink-0" />
              )}
              <span>{feedback.text}</span>
            </div>
            <button
              onClick={() => setFeedback(null)}
              className="text-[11px] underline opacity-70 hover:opacity-100 cursor-pointer"
            >
              ✕
            </button>
          </div>
        )}

        {/* Pending Windows Reboot Deletion Notice */}
        {pendingRebootCount > 0 && (
          <div className="p-3 rounded-xl border border-amber-500/35 bg-amber-500/10 text-amber-200 text-xs flex flex-wrap items-center justify-between gap-2 animate-in fade-in">
            <div className="flex items-center gap-2 min-w-0 flex-1">
              <AlertTriangle className="w-4 h-4 text-amber-400 shrink-0" />
              <span>
                {isRtl
                  ? `يوجد ${pendingRebootCount} خطاً محجوزاً في ذاكرة ويندوز: تمت إزالتها من سجل الريجستري وأخذ نسخة احتياطية منها بالفعل، وسيقوم ويندوز بحذف ملفاتها تلقائياً عند إعادة تشغيل الجهاز.`
                  : `${pendingRebootCount} font file(s) are locked in memory: already backed up and removed from Windows Registry, queued for automatic deletion on your next Windows restart.`}
              </span>
            </div>
          </div>
        )}

        {/* Row 3: Compact Full-Width Filter Pills Bar (zero boxed empty space!) */}
        <div
          data-testid="win-fonts-filter-bar"
          className="flex flex-wrap items-center gap-1.5 pt-1 text-xs"
        >
          <button
            type="button"
            onClick={() => setCategoryFilter("all")}
            className={`h-8 px-3 rounded-xl font-semibold border transition cursor-pointer whitespace-nowrap shrink-0 ${
              categoryFilter === "all"
                ? "bg-[var(--color-action)] text-[#130C16] border-[var(--color-action)] shadow-2xs"
                : "bg-[var(--color-control)] text-[var(--color-text-muted)] border-[var(--color-border)] hover:text-[var(--color-text-header)]"
            }`}
          >
            {isRtl ? "كافة الخطوط" : "All Installed"} ({fonts.length})
          </button>
          <button
            type="button"
            onClick={() => setCategoryFilter("core")}
            className={`h-8 px-3 rounded-xl font-semibold border transition cursor-pointer flex items-center gap-1.5 whitespace-nowrap shrink-0 ${
              categoryFilter === "core"
                ? "bg-[var(--color-action)] text-[#130C16] border-[var(--color-action)] shadow-2xs"
                : "bg-[var(--color-control)] text-[var(--color-text-muted)] border-[var(--color-border)] hover:text-[var(--color-text-header)]"
            }`}
          >
            <ShieldCheck
              className={`w-3.5 h-3.5 shrink-0 ${
                categoryFilter === "core" ? "text-[#130C16]" : "text-emerald-400"
              }`}
            />
            <span>
              {isRtl ? "خطوط ويندوز الأصلية" : "Windows Core"} ({coreCount})
            </span>
          </button>
          <button
            type="button"
            data-testid="win-filter-creative"
            onClick={() => setCategoryFilter("creative")}
            className={`h-8 px-3 rounded-xl font-semibold border transition cursor-pointer flex items-center gap-1.5 whitespace-nowrap shrink-0 ${
              categoryFilter === "creative"
                ? "bg-[var(--color-action)] text-[#130C16] border-[var(--color-action)] shadow-2xs"
                : "bg-[var(--color-control)] text-[var(--color-text-muted)] border-[var(--color-border)] hover:text-[var(--color-text-header)]"
            }`}
          >
            <Layers
              className={`w-3.5 h-3.5 shrink-0 ${
                categoryFilter === "creative"
                  ? "text-[#130C16]"
                  : "text-amber-400"
              }`}
            />
            <span>
              {isRtl ? "خطوط التصميم الأساسية" : "Essential Design"} (
              {creativeCount})
            </span>
          </button>
          <button
            type="button"
            onClick={() => setCategoryFilter("user")}
            className={`h-8 px-3 rounded-xl font-semibold border transition cursor-pointer whitespace-nowrap shrink-0 ${
              categoryFilter === "user"
                ? "bg-[var(--color-action)] text-[#130C16] border-[var(--color-action)] shadow-2xs"
                : "bg-[var(--color-control)] text-[var(--color-text-muted)] border-[var(--color-border)] hover:text-[var(--color-text-header)]"
            }`}
          >
            {isRtl ? "خطوط خارجية أخرى" : "Other External"} ({userCount})
          </button>
          <button
            type="button"
            onClick={() => setCategoryFilter("user-hive")}
            className={`h-8 px-3 rounded-xl font-semibold border transition cursor-pointer whitespace-nowrap shrink-0 ${
              categoryFilter === "user-hive"
                ? "bg-[var(--color-action)] text-[#130C16] border-[var(--color-action)] shadow-2xs"
                : "bg-[var(--color-control)] text-[var(--color-text-muted)] border-[var(--color-border)] hover:text-[var(--color-text-header)]"
            }`}
          >
            {isRtl ? "مجلد المستخدم (AppData)" : "User Dir (AppData)"} (
            {userHiveCount})
          </button>
        </div>

        {/* Row 4: Search Input + Font Size Slider */}
        <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-2.5">
          <div className="relative w-full sm:max-w-sm">
            <Search
              className={`w-3.5 h-3.5 absolute top-1/2 -translate-y-1/2 ${isRtl ? "right-3" : "left-3"} text-[var(--color-text-dim)] pointer-events-none`}
            />
            <input
              type="text"
              value={searchQuery}
              onChange={(e: any) => setSearchQuery(e.target.value)}
              placeholder={
                isRtl ? "بحث في خطوط ويندوز..." : "Search Windows fonts..."
              }
              className={`w-full bg-[var(--color-back-card)] text-xs text-[var(--color-text-header)] placeholder-[var(--color-text-dim)] ${isRtl ? "pr-8 pl-3" : "pl-8 pr-3"} py-1.5 rounded-xl border border-[var(--color-border)] focus:outline-none focus:border-[var(--color-action)] transition`}
            />
          </div>

          <div className="flex items-center gap-2.5 text-xs font-mono text-[var(--color-text-muted)] shrink-0">
            <span className="tabular-nums">{fontSize}px</span>
            <input
              type="range"
              min="16"
              max="48"
              value={fontSize}
              onChange={(e: any) => setFontSize(Number(e.target.value))}
              className="w-24 sm:w-28 accent-[var(--color-action)] cursor-pointer"
            />
          </div>
        </div>
      </div>

      {/* 2. Main Scrollable Area: Clean Installed Windows Fonts List Only */}
      <main className="flex-1 overflow-y-auto p-4 sm:p-6">

        {loading ? (
          <div className="h-64 flex flex-col items-center justify-center gap-2 text-xs text-[var(--color-text-muted)]">
            <RefreshCw className="w-5 h-5 animate-spin text-[var(--color-action)]" />
            <span>
              {isRtl
                ? "جاري فحص خطوط نظام ويندوز..."
                : "Enumerating Windows system fonts..."}
            </span>
          </div>
        ) : filteredFonts.length === 0 ? (
          <div className="text-center py-16 text-xs text-[var(--color-text-dim)] border border-dashed border-[var(--color-border)] rounded-2xl max-w-xl mx-auto">
            {isRtl
              ? "لم يتم العثور على خطوط تطابق شروط البحث."
              : "No Windows fonts found matching the current search criteria."}
          </div>
        ) : (
          <div className="space-y-4 max-w-7xl mx-auto">
            <div className="space-y-3">
              {paginatedFonts.map((font, idx) => {
                const isCore = font.isSystemCore;
                const isCreative = font.isCreative;
                const isDeleting = uninstallingId === font.id;
                const fontKey =
                  font.id ||
                  font.name ||
                  font.path ||
                  `win-font-${startIndex + idx}`;

                return (
                  <div
                    key={fontKey}
                    className="p-4 rounded-2xl bg-[var(--color-back-card)] border border-[var(--color-border)] hover:border-[var(--color-action)]/60 transition shadow-2xs space-y-3"
                  >
                    {/* Top Metadata Row */}
                    <div className="flex flex-wrap items-center justify-between gap-3 pb-2 border-b border-[var(--color-border-subtle)] min-w-0">
                      <div className="flex flex-wrap items-center gap-2 min-w-0 flex-1">
                        <h3 className="text-sm font-bold text-[var(--color-text-header)] truncate">
                          {font.family || font.name}
                        </h3>

                        {isCore ? (
                          <span className="flex items-center gap-1 text-[10px] font-mono px-2 py-0.5 rounded-full bg-emerald-500/10 text-emerald-400 border border-emerald-500/20 font-semibold whitespace-nowrap shrink-0">
                            <ShieldCheck className="w-3 h-3 shrink-0" />
                            <span>{isRtl ? "نظام محمي" : "Core Protected"}</span>
                          </span>
                        ) : isCreative ? (
                          <span className="flex items-center gap-1 text-[10px] font-mono px-2 py-0.5 rounded-full bg-amber-500/10 text-amber-300 border border-amber-500/20 font-semibold whitespace-nowrap shrink-0">
                            <Layers className="w-3 h-3 text-amber-400 shrink-0" />
                            <span>
                              {isRtl ? "تصميم أساسي" : "Essential Studio"}
                            </span>
                          </span>
                        ) : (
                          <span className="text-[10px] font-mono px-2 py-0.5 rounded-full bg-[var(--color-control)] text-[var(--color-text-muted)] border border-[var(--color-border)] whitespace-nowrap shrink-0">
                            {isRtl ? "مثبت يدوياً" : "User Installed"}
                          </span>
                        )}

                        <span className="text-[10px] font-mono text-[var(--color-text-dim)] whitespace-nowrap shrink-0">
                          {font.format || "TTF"}
                        </span>

                        <span
                          className={`text-[10px] font-mono px-2 py-0.5 rounded-full border whitespace-nowrap shrink-0 ${
                            font.isUserHive
                              ? "bg-sky-500/10 text-sky-300 border-sky-500/25"
                              : "bg-purple-500/10 text-purple-300 border-purple-500/25"
                          }`}
                        >
                          {font.isUserHive
                            ? isRtl
                              ? "مستخدم · AppData"
                              : "User · HKCU"
                            : isRtl
                              ? "نظام · Windows"
                              : "System · HKLM"}
                        </span>

                        {font.pendingRebootDelete && (
                          <span className="text-[10px] font-mono px-2 py-0.5 rounded-full bg-amber-500/15 text-amber-300 border border-amber-500/30 whitespace-nowrap shrink-0">
                            {isRtl
                              ? "محجوز · يُحذف مع إعادة التشغيل"
                              : "Pending Reboot Delete"}
                          </span>
                        )}
                      </div>

                      {/* Actions: Protected vs Uninstall */}
                      <div className="flex items-center gap-2 shrink-0">
                        {isCore ? (
                          <span
                            className="text-[11px] text-[var(--color-text-dim)] font-mono flex items-center gap-1 whitespace-nowrap shrink-0"
                            title={
                              isRtl
                                ? "خط نظام أساسي في ويندوز محمي من الحذف."
                                : "Core Windows operating system font. Protected from deletion."
                            }
                          >
                            <span>
                              {isRtl ? "خط نظام محمي" : "Protected OS Asset"}
                            </span>
                          </span>
                        ) : font.pendingRebootDelete ? (
                          <span className="text-[11px] text-amber-300 font-mono flex items-center gap-1 whitespace-nowrap shrink-0">
                            <span>
                              {isRtl
                                ? "بانتظار إعادة التشغيل"
                                : "Awaiting Restart"}
                            </span>
                          </span>
                        ) : (
                          <button
                            onClick={() => handleUninstallUserFont(font)}
                            disabled={isDeleting}
                            className="h-8 px-2.5 rounded-lg text-xs font-semibold text-rose-400 hover:text-white bg-rose-500/10 hover:bg-rose-500 border border-rose-500/20 transition cursor-pointer flex items-center gap-1.5 disabled:opacity-50 whitespace-nowrap shrink-0"
                            title={
                              isRtl
                                ? "إلغاء تثبيت هذا الخط وحذفه من نظام ويندوز"
                                : "Uninstall font permanently from Windows"
                            }
                          >
                            <Trash2 className="w-3.5 h-3.5 shrink-0" />
                            <span>
                              {isDeleting
                                ? isRtl
                                  ? "جاري الحذف..."
                                  : "Uninstalling..."
                                : isRtl
                                  ? "إلغاء التثبيت"
                                  : "Uninstall"}
                            </span>
                          </button>
                        )}
                      </div>
                    </div>

                    {/* Font Specimen Preview String */}
                    <div
                      className="text-[var(--color-text-header)] py-1 truncate"
                      style={{
                        fontFamily: `"${font.family || font.name}", sans-serif`,
                        fontSize: `${fontSize}px`,
                        lineHeight: 1.3,
                      }}
                      dir="auto"
                    >
                      {previewText}
                    </div>

                    {/* Bottom File Path Info */}
                    {font.path && (
                      <div className="text-[10px] font-mono text-[var(--color-text-dim)] truncate pt-1 flex items-center gap-2">
                        <span className="opacity-60">
                          {isRtl ? "المسار:" : "Path:"}
                        </span>
                        <span className="truncate" dir="ltr">
                          {font.path}
                        </span>
                      </div>
                    )}
                  </div>
                );
              })}
            </div>

            {/* Pagination Controls Bar */}
            {totalFonts > 0 && (
              <div
                className="flex flex-col sm:flex-row items-center justify-between gap-4 p-4 rounded-2xl bg-[var(--color-back-card)] border border-[var(--color-border)] select-none shadow-2xs mt-4"
                dir={isRtl ? "rtl" : "ltr"}
              >
                <div className="text-xs text-[var(--color-text-muted)] font-mono">
                  {isRtl
                    ? `عرض ${startItem} - ${endItem} من أصل ${totalFonts} خط مثبت`
                    : `Showing ${startItem} - ${endItem} of ${totalFonts} installed fonts`}
                </div>

                <div className="flex items-center gap-2 shrink-0">
                  {validCurrentPage < totalPages && (
                    <button
                      type="button"
                      onClick={() =>
                        setCurrentPage((prev) => Math.min(prev + 1, totalPages))
                      }
                      className="h-8 px-3.5 rounded-xl bg-[var(--color-action)]/15 hover:bg-[var(--color-action)] text-[var(--color-action)] hover:text-white border border-[var(--color-action)]/30 text-xs font-semibold transition cursor-pointer whitespace-nowrap shrink-0"
                    >
                      {isRtl ? "الصفحة التالية" : "Load Next Page"}
                    </button>
                  )}

                  <button
                    type="button"
                    onClick={() =>
                      setCurrentPage((prev) => Math.max(prev - 1, 1))
                    }
                    disabled={validCurrentPage === 1}
                    className="p-1.5 rounded-lg bg-[var(--color-control)] border border-[var(--color-border)] text-[var(--color-text-muted)] hover:text-[var(--color-text-header)] disabled:opacity-40 disabled:cursor-not-allowed transition cursor-pointer"
                    title={isRtl ? "الصفحة السابقة" : "Previous page"}
                  >
                    {isRtl ? (
                      <ChevronRight className="w-4 h-4" />
                    ) : (
                      <ChevronLeft className="w-4 h-4" />
                    )}
                  </button>

                  <span className="text-xs font-mono text-[var(--color-text-header)] px-2">
                    {validCurrentPage} / {totalPages}
                  </span>

                  <button
                    type="button"
                    onClick={() =>
                      setCurrentPage((prev) => Math.min(prev + 1, totalPages))
                    }
                    disabled={validCurrentPage === totalPages}
                    className="p-1.5 rounded-lg bg-[var(--color-control)] border border-[var(--color-border)] text-[var(--color-text-muted)] hover:text-[var(--color-text-header)] disabled:opacity-40 disabled:cursor-not-allowed transition cursor-pointer"
                    title={isRtl ? "الصفحة التالية" : "Next page"}
                  >
                    {isRtl ? (
                      <ChevronLeft className="w-4 h-4" />
                    ) : (
                      <ChevronRight className="w-4 h-4" />
                    )}
                  </button>
                </div>
              </div>
            )}
          </div>
        )}
      </main>

      {/* Professional Management Modal: 4-Card Options Grid + Essential Designer ~800 Configurator */}
      {showRestoreModal &&
        renderModal(
          <div
            data-testid="restore-manage-fonts-modal"
            className="fixed inset-0 z-[100] bg-black/75 backdrop-blur-xs flex items-center justify-center p-3 sm:p-4"
          >
            <div
              className={`w-full max-w-[calc(100vw-1.5rem)] ${
                restoreModalView === "essential_designer"
                  ? "sm:max-w-3xl lg:max-w-4xl"
                  : "sm:max-w-2xl lg:max-w-3xl"
              } bg-[var(--color-back-card)] border border-[var(--color-border)] rounded-2xl sm:rounded-3xl shadow-2xl animate-in zoom-in-95 max-h-[88dvh] flex flex-col overflow-hidden`}
              dir={isRtl ? "rtl" : "ltr"}
            >
              {/* Modal Header */}
              <div className="px-4 sm:px-6 py-4 flex items-center justify-between gap-3 border-b border-[var(--color-border)] shrink-0 min-w-0">
                <div className="flex items-center gap-3 min-w-0 flex-1">
                  <div className="w-9 h-9 sm:w-10 sm:h-10 rounded-xl sm:rounded-2xl bg-[var(--color-action)]/15 border border-[var(--color-action)]/30 flex items-center justify-center text-[var(--color-action)] shrink-0">
                    {restoreModalView === "essential_designer" ? (
                      <Palette className="w-4 h-4 sm:w-5 sm:h-5" />
                    ) : (
                      <RotateCcw className="w-4 h-4 sm:w-5 sm:h-5" />
                    )}
                  </div>
                  <div className="min-w-0">
                    <h3 className="text-sm sm:text-base font-black text-[var(--color-text-header)] leading-tight">
                      {restoreModalView === "essential_designer"
                        ? isRtl
                          ? "تثبيت حزمة المصمم الأساسية (~800 خط)"
                          : "Essential Designer 800 Setup"
                        : isRtl
                          ? "استعادة وإدارة الخطوط"
                          : "Restore & Manage Fonts"}
                    </h3>
                    <span className="text-[11px] sm:text-xs text-[var(--color-text-muted)] block mt-0.5">
                      {restoreModalView === "essential_designer"
                        ? isRtl
                          ? "الوصول السريع لمحطة عمل مثالية (~200 ويندوز أصلي + ~800 تصميم = ~1,000 خط)"
                          : "Build the ideal workstation (~200 Windows Core + ~800 Design = ~1,000 fonts)"
                        : isRtl
                          ? "اختر الإجراء المناسب لتنظيف أو استعادة خطوط ويندوز أو تثبيت حزمة المصمم الأساسية"
                          : "Choose a cleanup, factory restoration, or Essential Designer pack setup option"}
                    </span>
                  </div>
                </div>

                <button
                  type="button"
                  onClick={() => {
                    setShowRestoreModal(false);
                    setRestoreModalView("options");
                  }}
                  className="text-[var(--color-text-muted)] hover:text-[var(--color-text-header)] p-1.5 rounded-lg hover:bg-[var(--color-control)] transition cursor-pointer shrink-0"
                  aria-label={isRtl ? "إغلاق" : "Close"}
                >
                  ✕
                </button>
              </div>

              {restoreModalView === "options" ? (
                <>
                  <div className="flex-1 min-h-0 overflow-y-auto p-4 sm:p-6 space-y-4 sm:space-y-5">
                    {/* 4-Card 2x2 Management Grid */}
                    <div
                      data-testid="restore-modal-options-grid"
                      className="grid grid-cols-1 md:grid-cols-2 gap-4"
                    >
                      {/* Option 1: Clean User Fonts Only (Fast, Zero UAC) */}
                      <div className="p-4 sm:p-5 rounded-2xl bg-sky-500/5 border border-sky-500/35 hover:border-sky-400 transition space-y-3 flex flex-col justify-between min-w-0">
                        <div className="space-y-2 min-w-0">
                          <div className="flex flex-wrap items-center justify-between gap-2 min-w-0">
                            <div className="flex items-center gap-2 min-w-0">
                              <Trash2 className="w-5 h-5 text-sky-400 shrink-0" />
                              <h4 className="text-xs font-bold text-[var(--color-text-header)] leading-snug">
                                {isRtl
                                  ? "تنظيف خطوط المستخدم فقط"
                                  : "Clean User Fonts Only"}
                              </h4>
                            </div>
                            <span className="text-[10px] font-mono px-2 py-0.5 rounded-full bg-sky-500/15 text-sky-300 border border-sky-500/30 whitespace-nowrap shrink-0">
                              {isRtl ? "بدون UAC" : "No UAC"}
                            </span>
                          </div>

                          <p className="text-[11px] text-[var(--color-text-muted)] leading-relaxed">
                            {isRtl
                              ? "ينقل ويزيل الخطوط المثبتة في مجلد المستخدم (AppData / HKCU) فقط مع نسخة احتياطية، دون المساس بمجلد C:\\Windows\\Fonts."
                              : "Backs up and cleans per-user fonts in AppData / HKCU only without touching C:\\Windows\\Fonts or prompting UAC."}
                          </p>
                        </div>

                        <button
                          type="button"
                          onClick={() =>
                            handleRestoreWithProfile("user_fonts_only")
                          }
                          disabled={isRestoring}
                          className="w-full min-h-9 py-2 px-3 rounded-xl bg-sky-500/15 hover:bg-sky-500 text-sky-200 hover:text-white border border-sky-500/35 text-xs font-bold transition cursor-pointer flex items-center justify-center gap-2"
                        >
                          <Trash2 className="w-3.5 h-3.5 shrink-0" />
                          <span>
                            {isRtl ? "تنظيف خطوط المستخدم" : "Clean User Fonts"}
                          </span>
                        </button>
                      </div>

                      {/* Option 2: Pure Windows Defaults */}
                      <div className="p-4 sm:p-5 rounded-2xl bg-[var(--color-control)]/40 border border-[var(--color-border)] hover:border-[#B7A1D9]/60 transition space-y-3 flex flex-col justify-between min-w-0">
                        <div className="space-y-2 min-w-0">
                          <div className="flex flex-wrap items-center justify-between gap-2 min-w-0">
                            <div className="flex items-center gap-2 min-w-0">
                              <ShieldCheck className="w-5 h-5 text-[#B7A1D9] shrink-0" />
                              <h4 className="text-xs font-bold text-[var(--color-text-header)] leading-snug">
                                {isRtl
                                  ? "استعادة خطوط ويندوز الأصلية فقط"
                                  : "Factory Windows Core Only"}
                              </h4>
                            </div>
                            <span className="text-[10px] font-mono px-2 py-0.5 rounded-full bg-[#B7A1D9]/15 text-[#B7A1D9] border border-[#B7A1D9]/30 whitespace-nowrap shrink-0">
                              {isRtl ? "افتراضي" : "Clean Slate"}
                            </span>
                          </div>

                          <p className="text-[11px] text-[var(--color-text-muted)] leading-relaxed">
                            {isRtl
                              ? "استعادة خطوط ويندوز الرسمية فقط مع نقل الخطوط الإضافية بأمان إلى مجلد النسخ الاحتياطي."
                              : "Restores standard Windows OS core fonts only and backs up extra fonts safely."}
                          </p>
                        </div>

                        <button
                          type="button"
                          onClick={() =>
                            handleRestoreWithProfile("pure_windows")
                          }
                          disabled={isRestoring}
                          className="w-full min-h-9 py-2 px-3 rounded-xl bg-[var(--color-control)] hover:bg-[#B7A1D9] text-[var(--color-text-header)] hover:text-[#130C16] border border-[var(--color-border)] text-xs font-bold transition cursor-pointer flex items-center justify-center gap-2"
                        >
                          <RotateCcw className="w-3.5 h-3.5 shrink-0" />
                          <span>
                            {isRtl
                              ? "استعادة خطوط ويندوز فقط"
                              : "Restore Windows Only"}
                          </span>
                        </button>
                      </div>

                      {/* Option 3: Restore + Keep Studio Fonts */}
                      <div className="p-4 sm:p-5 rounded-2xl bg-amber-500/5 border border-amber-500/35 hover:border-amber-400 transition space-y-3 flex flex-col justify-between min-w-0">
                        <div className="space-y-2 min-w-0">
                          <div className="flex flex-wrap items-center justify-between gap-2 min-w-0">
                            <div className="flex items-center gap-2 min-w-0">
                              <Layers className="w-5 h-5 text-amber-400 shrink-0" />
                              <h4 className="text-xs font-bold text-[var(--color-text-header)] leading-snug">
                                {isRtl
                                  ? "استعادة مع الإبقاء على خطوط التصميم"
                                  : "Restore + Keep Studio Fonts"}
                              </h4>
                            </div>
                            <span className="text-[10px] font-mono px-2 py-0.5 rounded-full bg-amber-500/20 text-amber-300 border border-amber-500/30 font-semibold whitespace-nowrap shrink-0">
                              {isRtl ? "تنظيف آمن" : "Studio Clean"}
                            </span>
                          </div>

                          <p className="text-[11px] text-[var(--color-text-muted)] leading-relaxed">
                            {isRtl
                              ? "يحتفظ بخطوط ويندوز مع أشهر خطوط التصميم المثبتة مثل Cairo وTajawal وInter وRoboto ويزيل الفوضى الزائدة."
                              : "Retains Windows fonts plus essential studio typefaces for Adobe and Figma while cleaning bloat."}
                          </p>
                        </div>

                        <button
                          type="button"
                          onClick={() =>
                            handleRestoreWithProfile("essential_creative")
                          }
                          disabled={isRestoring}
                          className="w-full min-h-9 py-2 px-3 rounded-xl bg-amber-500/15 hover:bg-amber-500 text-amber-200 hover:text-[#130C16] border border-amber-500/35 text-xs font-bold transition cursor-pointer flex items-center justify-center gap-2"
                        >
                          <Layers className="w-3.5 h-3.5 shrink-0" />
                          <span>
                            {isRtl
                              ? "استعادة مع خطوط التصميم"
                              : "Restore + Keep Studio Fonts"}
                          </span>
                        </button>
                      </div>

                      {/* Option 4: Install Essential Designer Pack (~800 Fonts) */}
                      <div
                        data-testid="restore-option-essential-designer"
                        className="p-4 sm:p-5 rounded-2xl bg-[var(--color-action)]/8 border border-[var(--color-action)]/50 hover:border-[var(--color-action)] transition space-y-3 flex flex-col justify-between min-w-0"
                      >
                        <div className="space-y-2.5 min-w-0">
                          <div className="flex flex-wrap items-center justify-between gap-2 min-w-0">
                            <div className="flex items-center gap-2 min-w-0">
                              <Palette className="w-5 h-5 text-[var(--color-action)] shrink-0" />
                              <h4 className="text-xs font-bold text-[var(--color-text-header)] leading-snug">
                                {isRtl
                                  ? "تثبيت حزمة المصمم الأساسية (~800 خط)"
                                  : "Install Essential Designer Pack (~800 Fonts)"}
                              </h4>
                            </div>
                            <span className="text-[10px] font-mono px-2 py-0.5 rounded-full bg-[var(--color-action)] text-[#130C16] font-bold whitespace-nowrap shrink-0">
                              {isRtl ? "موصى به" : "Recommended"}
                            </span>
                          </div>

                          <p className="text-[11px] text-[var(--color-text-muted)] leading-relaxed">
                            {isRtl
                              ? "تخصيص وتثبيت أشهر 5 فئات للتصميم (واجهات، جرافيك، موشن، عربي، برمجة) لتصل لمحطة عمل مثالية (~1,000 خط)."
                              : "Customize and install 5 curated design categories (UI/UX, Branding, Motion, Arabic, Dev) for the ideal ~1,000-font workstation."}
                          </p>

                          {/* Workstation Progress Mini Summary */}
                          <div className="p-2.5 rounded-xl bg-[var(--color-back-main)]/70 border border-[var(--color-border-subtle)] space-y-1.5">
                            <div className="flex items-center justify-between gap-2 text-[11px]">
                              <span className="text-[var(--color-text-muted)]">
                                {isRtl ? "مثبت:" : "Installed:"}{" "}
                                <strong
                                  dir="ltr"
                                  className="font-mono tabular-nums text-[var(--color-text-header)]"
                                >
                                  {workstationCurrentCount.toLocaleString()} /{" "}
                                  {essentialTargetTotal.toLocaleString()}
                                </strong>
                              </span>
                              <span
                                dir="ltr"
                                className="font-mono tabular-nums font-bold text-[var(--color-action)]"
                              >
                                {workstationProgressPct}%
                              </span>
                            </div>
                            <div className="w-full h-1.5 rounded-full bg-[var(--color-control)] overflow-hidden flex gap-0.5">
                              {coreSegmentPct > 0 && (
                                <div
                                  className="h-full bg-emerald-400"
                                  style={{ width: `${coreSegmentPct}%` }}
                                />
                              )}
                              {essentialSegmentPct > 0 && (
                                <div
                                  className="h-full bg-[var(--color-action)]"
                                  style={{ width: `${essentialSegmentPct}%` }}
                                />
                              )}
                            </div>
                          </div>
                        </div>

                        <button
                          type="button"
                          data-testid="open-essential-configurator-btn"
                          onClick={() => {
                            setRestoreModalView("essential_designer");
                            if (!essentialCatalog) {
                              fetchEssentialDesigner();
                            }
                          }}
                          disabled={isInstallingEssential || isRestoring}
                          className="w-full min-h-9 py-2 px-3 rounded-xl bg-[var(--color-action)] hover:bg-[var(--color-action-hover)] text-[#130C16] text-xs font-black transition cursor-pointer flex items-center justify-center gap-2 disabled:opacity-50"
                        >
                          <Download className="w-3.5 h-3.5 shrink-0" />
                          <span>
                            {isRtl
                              ? "تخصيص وتثبيت الحزمة"
                              : "Configure & Install Pack"}
                          </span>
                        </button>
                      </div>
                    </div>

                    {/* Safety Note */}
                    <div className="p-3.5 rounded-xl bg-[var(--color-control)]/30 border border-[var(--color-border)] text-[11px] text-[var(--color-text-muted)] flex items-start gap-2.5">
                      <Info className="w-4 h-4 text-cyan-400 shrink-0 mt-0.5" />
                      <span>
                        {isRtl
                          ? "يتم أخذ نسخة احتياطية كاملة لكافة الخطوط المحذوفة في مجلد Fontivo، ويمكنك استرجاعها بضغطة زر في أي وقت."
                          : "A full backup of all uninstalled font files is automatically saved, and you can undo / restore at any time."}
                      </span>
                    </div>
                  </div>

                  <div className="px-4 sm:px-6 py-3.5 border-t border-[var(--color-border)] flex flex-wrap items-center justify-between gap-3 shrink-0">
                    <button
                      type="button"
                      data-testid="win-import-private-zip-btn"
                      onClick={handleImportPrivateZip}
                      disabled={isImportingZip || isRestoring || isInstallingEssential}
                      className="px-4 py-2 rounded-xl bg-[var(--color-action)]/15 hover:bg-[var(--color-action)]/25 border border-[var(--color-action)]/40 text-xs font-bold text-[var(--color-action)] flex items-center gap-2 transition cursor-pointer disabled:opacity-50"
                    >
                      <FileArchive className="w-3.5 h-3.5 shrink-0" />
                      <span>
                        {isRtl
                          ? "استيراد حزمة ZIP خاصة"
                          : "Import Private .ZIP Pack"}
                      </span>
                    </button>
                    <button
                      type="button"
                      onClick={() => {
                        setShowRestoreModal(false);
                        setRestoreModalView("options");
                      }}
                      className="px-5 py-2 rounded-xl bg-[var(--color-control)] hover:bg-[var(--color-control-hover)] text-xs font-semibold text-[var(--color-text-header)] transition cursor-pointer"
                    >
                      {isRtl ? "إبقاء الوضع الحالي" : "Keep Current (Cancel)"}
                    </button>
                  </div>
                </>
              ) : (
                /* View 2: Essential Designer 800 Setup View inside Restore & Manage Modal */
                <div
                  data-testid="essential-designer-modal-view"
                  className="flex-1 min-h-0 flex flex-col overflow-hidden"
                >
                  {/* Back Navigation Strip */}
                  <div className="px-4 sm:px-6 py-2.5 bg-[var(--color-back-subtle)] border-b border-[var(--color-border-subtle)] flex flex-wrap items-center justify-between gap-2 shrink-0">
                    <button
                      type="button"
                      data-testid="essential-back-to-options-btn"
                      onClick={() => setRestoreModalView("options")}
                      className="h-8 px-3 rounded-lg bg-[var(--color-control)] hover:bg-[var(--color-control-hover)] border border-[var(--color-border)] text-xs font-bold text-[var(--color-text-header)] inline-flex items-center gap-1.5 transition cursor-pointer whitespace-nowrap"
                    >
                      <span>
                        {isRtl
                          ? "← العودة لخيارات الإدارة"
                          : "← Back to Management Options"}
                      </span>
                    </button>

                    <span className="px-2.5 py-0.5 rounded-full bg-[var(--color-action)]/15 border border-[var(--color-action)]/30 text-[10px] font-mono font-bold tabular-nums text-[var(--color-action)] whitespace-nowrap">
                      {isRtl
                        ? `~200 ويندوز أصلي + ~${essentialTargetCount} تصميم = ~${essentialTargetTotal.toLocaleString()}`
                        : `~200 Windows Core + ~${essentialTargetCount} Design = ~${essentialTargetTotal.toLocaleString()}`}
                    </span>
                  </div>

                  {/* Scrollable Essential Configurator Body */}
                  <div className="flex-1 min-h-0 overflow-y-auto p-4 sm:p-6 space-y-4">
                    {/* Workstation ~1,000 Target Progress */}
                    <div
                      data-testid="workstation-target-progress"
                      className="p-3.5 rounded-xl bg-[var(--color-back-subtle)] border border-[var(--color-border-subtle)] space-y-2.5"
                    >
                      <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
                        <div className="flex flex-wrap items-center gap-x-4 gap-y-1">
                          <span className="font-bold text-[var(--color-text-header)]">
                            {isRtl
                              ? "تقدّم محطة العمل المثالية (~1,000 خط)"
                              : "Ideal ~1,000-Font Workstation Progress"}
                          </span>
                          <span className="text-[11px] text-emerald-400 font-medium">
                            {isRtl ? "ويندوز أصلي:" : "Windows Core:"}{" "}
                            <strong dir="ltr" className="font-mono tabular-nums">
                              {essentialWindowsCore.toLocaleString()}
                            </strong>
                          </span>
                          <span className="text-[11px] text-[var(--color-action)] font-medium">
                            {isRtl ? "تصميم أساسي مثبت:" : "Essential Installed:"}{" "}
                            <strong dir="ltr" className="font-mono tabular-nums">
                              {essentialInstalledCount.toLocaleString()} /{" "}
                              {essentialTargetCount.toLocaleString()}
                            </strong>
                          </span>
                        </div>

                        <span
                          dir="ltr"
                          className="font-mono tabular-nums font-black text-xs text-[var(--color-text-header)]"
                        >
                          {`${workstationCurrentCount.toLocaleString()} / ${essentialTargetTotal.toLocaleString()} (${workstationProgressPct}%)`}
                        </span>
                      </div>

                      <div className="w-full h-2.5 rounded-full bg-[var(--color-control)] overflow-hidden flex gap-0.5 p-0.5">
                        {coreSegmentPct > 0 && (
                          <div
                            className="h-full rounded-full bg-emerald-400 transition-all duration-500"
                            style={{ width: `${coreSegmentPct}%` }}
                            title={
                              isRtl
                                ? "خطوط ويندوز الأصلية"
                                : "Windows Core Fonts"
                            }
                          />
                        )}
                        {essentialSegmentPct > 0 && (
                          <div
                            className="h-full rounded-full bg-[var(--color-action)] transition-all duration-500"
                            style={{ width: `${essentialSegmentPct}%` }}
                            title={
                              isRtl
                                ? "خطوط التصميم الأساسية المثبتة"
                                : "Installed Essential Designer Fonts"
                            }
                          />
                        )}
                      </div>
                    </div>

                    {/* Transparent Pre-Install Source Breakdown Pills */}
                    <div
                      data-testid="essential-preinstall-breakdown"
                      className="flex flex-wrap items-center gap-2 text-[11px]"
                    >
                      <span
                        data-testid="breakdown-installed-pill"
                        className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-xl bg-emerald-500/12 border border-emerald-500/30 text-emerald-300 font-semibold"
                      >
                        <CheckCircle2 className="w-3.5 h-3.5 shrink-0" />
                        <span>
                          {isRtl
                            ? `مثبت بالفعل (${breakdownInstalledFamilies} عائلة)`
                            : `Already Installed (${breakdownInstalledFamilies} families)`}
                        </span>
                      </span>

                      <span
                        data-testid="breakdown-local-pill"
                        className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-xl bg-sky-500/12 border border-sky-500/30 text-sky-300 font-semibold"
                      >
                        <HardDrive className="w-3.5 h-3.5 shrink-0" />
                        <span>
                          {isRtl
                            ? `جاهز من مكتبة Fontivo المحلية (${breakdownLocalOnlyFamilies} عائلة / ${essentialLocalReadyCount.toLocaleString()} خط)`
                            : `Ready from Local Fontivo Library (${breakdownLocalOnlyFamilies} families / ${essentialLocalReadyCount.toLocaleString()} fonts)`}
                        </span>
                      </span>

                      <span
                        data-testid="breakdown-google-pill"
                        className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-xl bg-amber-500/12 border border-amber-500/30 text-amber-300 font-semibold"
                      >
                        <Download className="w-3.5 h-3.5 shrink-0" />
                        <span>
                          {isRtl
                            ? `سيتم تنزيلها من Google Fonts (${breakdownGoogleDownloadFamilies} عائلة)`
                            : `Will Download from Google Fonts (${breakdownGoogleDownloadFamilies} families)`}
                        </span>
                      </span>
                    </div>

                    {/* 5 Interactive Selectable Categories */}
                    {loadingEssentialCatalog && essentialCategories.length === 0 ? (
                      <div className="py-8 flex items-center justify-center gap-2 text-xs text-[var(--color-text-muted)]">
                        <RefreshCw className="w-4 h-4 animate-spin text-[var(--color-action)]" />
                        <span>
                          {isRtl
                            ? "جاري فحص كتالوج حزمة المصمم الأساسية..."
                            : "Loading Essential Designer 800 catalog..."}
                        </span>
                      </div>
                    ) : essentialCategories.length > 0 ? (
                      <div className="space-y-3">
                        <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
                          <span className="font-semibold text-[var(--color-text-muted)]">
                            {isRtl
                              ? `فئات التصميم الخمس (${selectedEssentialCategories.length} من ${essentialCategories.length} محددة)`
                              : `5 Curated Design Categories (${selectedEssentialCategories.length} of ${essentialCategories.length} selected)`}
                          </span>
                          <div className="flex items-center gap-2">
                            <button
                              type="button"
                              onClick={() =>
                                setSelectedEssentialCategories(
                                  essentialCategories.map((c) => c.id),
                                )
                              }
                              className="text-[11px] font-semibold text-[var(--color-action)] hover:underline cursor-pointer"
                            >
                              {isRtl ? "تحديد الكل" : "Select All"}
                            </button>
                            <span className="text-[var(--color-border)]">•</span>
                            <button
                              type="button"
                              onClick={() => setSelectedEssentialCategories([])}
                              className="text-[11px] font-semibold text-[var(--color-text-muted)] hover:text-[var(--color-text-header)] hover:underline cursor-pointer"
                            >
                              {isRtl ? "إلغاء التحديد" : "Clear"}
                            </button>
                          </div>
                        </div>

                        <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
                          {essentialCategories.map((cat) => {
                            const isSelected =
                              selectedEssentialCategories.includes(cat.id);
                            const isExpanded = Boolean(
                              expandedEssentialCategories[cat.id],
                            );
                            const catPct =
                              cat.familyCount > 0
                                ? Math.min(
                                    100,
                                    Math.round(
                                      (cat.installedFamiliesCount /
                                        cat.familyCount) *
                                        100,
                                    ),
                                  )
                                : 0;

                            return (
                              <div
                                key={cat.id}
                                data-testid={`essential-category-${cat.id}`}
                                className={`p-3.5 rounded-xl border transition flex flex-col justify-between gap-2.5 min-w-0 ${
                                  isSelected
                                    ? "bg-[var(--color-action)]/6 border-[var(--color-action)]/45"
                                    : "bg-[var(--color-back-subtle)] border-[var(--color-border-subtle)] opacity-75"
                                }`}
                              >
                                <div className="space-y-2 min-w-0">
                                  <div className="flex items-start justify-between gap-2 min-w-0">
                                    <button
                                      type="button"
                                      onClick={() =>
                                        handleToggleEssentialCategory(cat.id)
                                      }
                                      aria-pressed={isSelected}
                                      className="flex items-start gap-2.5 text-start min-w-0 flex-1 cursor-pointer"
                                    >
                                      <span
                                        className={`mt-0.5 w-4 h-4 rounded-md border flex items-center justify-center shrink-0 transition ${
                                          isSelected
                                            ? "bg-[var(--color-action)] border-[var(--color-action)] text-[#130C16]"
                                            : "bg-[var(--color-control)] border-[var(--color-border)]"
                                        }`}
                                      >
                                        {isSelected && (
                                          <Check className="w-3 h-3" />
                                        )}
                                      </span>
                                      <div className="min-w-0 flex-1">
                                        <div className="text-xs font-bold text-[var(--color-text-header)] leading-snug">
                                          {isRtl ? cat.nameAr : cat.nameEn}
                                        </div>
                                        {(isRtl
                                          ? cat.descriptionAr
                                          : cat.descriptionEn) && (
                                          <p className="text-[11px] text-[var(--color-text-muted)] line-clamp-2 mt-0.5 leading-snug">
                                            {isRtl
                                              ? cat.descriptionAr
                                              : cat.descriptionEn}
                                          </p>
                                        )}
                                      </div>
                                    </button>

                                    <span
                                      dir="ltr"
                                      className="px-2 py-0.5 rounded-full bg-[var(--color-control)] border border-[var(--color-border)] text-[10px] font-mono tabular-nums font-bold text-[var(--color-text-muted)] whitespace-nowrap shrink-0"
                                    >
                                      {`~${cat.estimatedFonts}`}
                                    </span>
                                  </div>

                                  {/* Category progress */}
                                  <div className="space-y-1">
                                    <div className="flex items-center justify-between text-[10px] text-[var(--color-text-muted)] font-mono tabular-nums">
                                      <span>
                                        {isRtl ? "مثبت:" : "Installed:"}{" "}
                                        <bdi
                                          dir="ltr"
                                          className="text-[var(--color-text-header)] font-bold"
                                        >
                                          {cat.installedFamiliesCount} /{" "}
                                          {cat.familyCount}
                                        </bdi>{" "}
                                        {isRtl ? "عائلة" : "families"}
                                      </span>
                                      <span dir="ltr">{catPct}%</span>
                                    </div>
                                    <div className="w-full h-1.5 rounded-full bg-[var(--color-control)] overflow-hidden">
                                      <div
                                        className="h-full bg-emerald-400 transition-all duration-300"
                                        style={{ width: `${catPct}%` }}
                                      />
                                    </div>
                                  </div>
                                </div>

                                {/* Expandable Family List with Explicit Source Badges */}
                                {cat.families.length > 0 && (
                                  <div className="pt-1 border-t border-[var(--color-border-subtle)]/70 space-y-2">
                                    <button
                                      type="button"
                                      data-testid={`essential-category-expand-${cat.id}`}
                                      onClick={() =>
                                        handleToggleExpandEssentialCategory(
                                          cat.id,
                                        )
                                      }
                                      className="w-full flex items-center justify-between text-[11px] font-semibold text-[var(--color-text-muted)] hover:text-[var(--color-text-header)] transition cursor-pointer"
                                    >
                                      <span>
                                        {isRtl
                                          ? `معاينة العائلات (${cat.families.length})`
                                          : `Preview Families (${cat.families.length})`}
                                      </span>
                                      {isExpanded ? (
                                        <ChevronUp className="w-3.5 h-3.5 shrink-0" />
                                      ) : (
                                        <ChevronDown className="w-3.5 h-3.5 shrink-0" />
                                      )}
                                    </button>

                                    {isExpanded && (
                                      <div className="space-y-1 max-h-40 overflow-y-auto pt-1 pe-1">
                                        {cat.families.map((fam) => (
                                          <div
                                            key={fam.name}
                                            className="flex items-center justify-between gap-2 px-2 py-1 rounded-lg bg-[var(--color-back-main)]/75 border border-[var(--color-border-subtle)] text-[10px]"
                                          >
                                            <span
                                              dir="ltr"
                                              className="font-mono font-semibold text-[var(--color-text-header)] truncate"
                                            >
                                              {fam.name}
                                            </span>
                                            {fam.installed ? (
                                              <span className="px-1.5 py-0.5 rounded bg-emerald-500/15 text-emerald-300 border border-emerald-500/30 font-bold whitespace-nowrap shrink-0">
                                                {isRtl ? "مثبت" : "Installed"}
                                              </span>
                                            ) : fam.localAvailable ? (
                                              <span className="px-1.5 py-0.5 rounded bg-sky-500/15 text-sky-300 border border-sky-500/30 font-bold whitespace-nowrap shrink-0">
                                                {isRtl
                                                  ? "متاح محلياً"
                                                  : "Local"}
                                              </span>
                                            ) : (
                                              <span className="px-1.5 py-0.5 rounded bg-amber-500/15 text-amber-300 border border-amber-500/30 font-bold whitespace-nowrap shrink-0">
                                                Google Fonts
                                              </span>
                                            )}
                                          </div>
                                        ))}
                                      </div>
                                    )}
                                  </div>
                                )}
                              </div>
                            );
                          })}
                        </div>
                      </div>
                    ) : null}
                  </div>

                  {/* Scope Selector + 1-Click Install CTA Footer */}
                  <div className="px-4 sm:px-6 py-3.5 border-t border-[var(--color-border)] bg-[var(--color-back-header)]/45 flex flex-col md:flex-row md:items-center justify-between gap-3 shrink-0">
                    <div
                      data-testid="essential-install-scope-toggle"
                      className="inline-flex flex-wrap items-center gap-1 p-1 rounded-xl bg-[var(--color-control)] border border-[var(--color-border)] text-xs self-start"
                    >
                      <button
                        type="button"
                        data-testid="essential-scope-system-btn"
                        onClick={() => setEssentialInstallScope("system")}
                        className={`h-8 px-3 rounded-lg font-semibold transition cursor-pointer whitespace-nowrap ${
                          essentialInstallScope === "system"
                            ? "bg-[var(--color-action)] text-[#130C16] shadow-2xs"
                            : "text-[var(--color-text-muted)] hover:text-[var(--color-text-header)]"
                        }`}
                      >
                        {isRtl
                          ? "النظام بالكامل (C:\\Windows\\Fonts)"
                          : "System-wide (C:\\Windows\\Fonts)"}
                      </button>
                      <button
                        type="button"
                        data-testid="essential-scope-user-btn"
                        onClick={() => setEssentialInstallScope("user")}
                        className={`h-8 px-3 rounded-lg font-semibold transition cursor-pointer whitespace-nowrap ${
                          essentialInstallScope === "user"
                            ? "bg-[var(--color-action)] text-[#130C16] shadow-2xs"
                            : "text-[var(--color-text-muted)] hover:text-[var(--color-text-header)]"
                        }`}
                      >
                        {isRtl
                          ? "المستخدم الحالي (AppData · بدون UAC)"
                          : "Current User (AppData · No UAC)"}
                      </button>
                    </div>

                    <button
                      type="button"
                      data-testid="install-essential-designer-btn"
                      onClick={handleInstallEssentialDesigner}
                      disabled={
                        isInstallingEssential ||
                        isRestoring ||
                        (essentialCategories.length > 0 &&
                          selectedEssentialCategories.length === 0)
                      }
                      className="h-10 px-5 rounded-xl bg-[var(--color-action)] hover:bg-[var(--color-action-hover)] text-[#130C16] text-xs font-black shadow-sm inline-flex items-center justify-center gap-2 transition cursor-pointer disabled:opacity-45 whitespace-nowrap shrink-0"
                    >
                      {isInstallingEssential ? (
                        <RefreshCw className="w-4 h-4 animate-spin shrink-0" />
                      ) : (
                        <Download className="w-4 h-4 shrink-0" />
                      )}
                      <span>
                        {isInstallingEssential
                          ? isRtl
                            ? "جاري بدء التثبيت..."
                            : "Starting Installation..."
                          : isRtl
                            ? `ابدأ التثبيت الآن (~${installTargetLabel} خط)`
                            : `Start Installing Now (~${installTargetLabel} fonts)`}
                      </span>
                    </button>
                  </div>
                </div>
              )}
            </div>
          </div>,
        )}

      {/* Backups History Modal */}
      {showBackupsModal &&
        renderModal(
          <div className="fixed inset-0 z-[100] bg-black/75 backdrop-blur-xs flex items-center justify-center p-3 sm:p-4">
            <div
              className="w-full max-w-[calc(100vw-1.5rem)] sm:max-w-2xl lg:max-w-3xl bg-[var(--color-back-card)] border border-[var(--color-border)] rounded-2xl sm:rounded-3xl shadow-2xl animate-in zoom-in-95 max-h-[88dvh] flex flex-col overflow-hidden"
              dir={isRtl ? "rtl" : "ltr"}
            >
              <div className="px-4 sm:px-6 py-4 flex items-center justify-between gap-3 border-b border-[var(--color-border)] shrink-0 min-w-0">
                <div className="flex items-center gap-2.5 min-w-0">
                  <History className="w-5 h-5 text-[var(--color-action)] shrink-0" />
                  <h3 className="text-sm sm:text-base font-bold text-[var(--color-text-header)] truncate">
                    {isRtl
                      ? "سجل النسخ الاحتياطية لخطوط ويندوز"
                      : "Windows Fonts Backup History"}
                  </h3>
                </div>
                <button
                  type="button"
                  onClick={() => setShowBackupsModal(false)}
                  className="text-[var(--color-text-muted)] hover:text-[var(--color-text-header)] p-1.5 rounded-lg hover:bg-[var(--color-control)] transition cursor-pointer shrink-0"
                >
                  ✕
                </button>
              </div>

              <div className="flex-1 min-h-0 overflow-y-auto p-4 sm:p-6 space-y-3">
                {backups.length === 0 ? (
                  <div className="py-10 text-center text-xs text-[var(--color-text-muted)]">
                    {isRtl
                      ? "لا توجد نسخ احتياطية محفوظة حالياً."
                      : "No backups stored yet."}
                  </div>
                ) : (
                  backups.map((b) => {
                    const totalBackedUp = Number(b.totalFonts || 0);
                    const rebootQueued = Number(b.scheduledRebootCount || 0);
                    return (
                      <div
                        key={b.id}
                        className="p-3.5 sm:p-4 rounded-2xl bg-[var(--color-back-subtle)] border border-[var(--color-border)] flex flex-col md:flex-row md:items-center justify-between gap-3 min-w-0"
                      >
                        <div className="space-y-1.5 min-w-0 flex-1">
                          <div className="flex flex-wrap items-center gap-2 min-w-0">
                            <span
                              className="text-xs font-bold font-mono text-[var(--color-text-header)] break-words [overflow-wrap:anywhere]"
                              dir="ltr"
                            >
                              {b.id}
                            </span>
                            <span className="text-[10px] font-mono px-2 py-0.5 rounded-full bg-[var(--color-action)]/12 text-[var(--color-action)] border border-[var(--color-action)]/30 whitespace-nowrap shrink-0">
                              {b.profile === "essential_creative"
                                ? isRtl
                                  ? "حزمة التصميم"
                                  : "Studio Pack"
                                : isRtl
                                  ? "ضبط المصنع"
                                  : "Pure Defaults"}
                            </span>
                            {rebootQueued > 0 && (
                              <span className="text-[10px] font-mono px-2 py-0.5 rounded-full bg-amber-500/12 text-amber-300 border border-amber-500/30 whitespace-nowrap shrink-0">
                                {isRtl
                                  ? `${rebootQueued} بانتظار إعادة التشغيل`
                                  : `${rebootQueued} pending reboot`}
                              </span>
                            )}
                          </div>
                          <div className="text-[11px] text-[var(--color-text-muted)] font-mono flex flex-wrap items-center gap-2">
                            <span>
                              {isRtl
                                ? `تم حفظ ${totalBackedUp} خطاً`
                                : `${totalBackedUp} fonts backed up`}
                            </span>
                          </div>
                        </div>

                        <div className="flex flex-wrap items-center gap-2 w-full md:w-auto justify-end shrink-0">
                          <button
                            type="button"
                            onClick={() => handleOpenBackupFolder(b.path)}
                            className="h-8 px-3 rounded-lg bg-[var(--color-control)] hover:bg-[var(--color-control-hover)] text-xs text-[var(--color-text-header)] flex items-center gap-1.5 border border-[var(--color-border)] transition cursor-pointer whitespace-nowrap shrink-0"
                            title={
                              isRtl
                                ? "فتح مجلد النسخة في File Explorer"
                                : "Open in File Explorer"
                            }
                          >
                            <FolderOpen className="w-3.5 h-3.5 text-[#B7A1D9] shrink-0" />
                            <span>{isRtl ? "فتح المجلد" : "Open"}</span>
                          </button>
                          <button
                            type="button"
                            onClick={() => handleUndoBackup(b.id)}
                            className="h-8 px-3 rounded-lg bg-[var(--color-action)] hover:bg-[var(--color-action-hover)] text-xs text-[#130C16] flex items-center gap-1.5 transition cursor-pointer font-bold shadow-2xs whitespace-nowrap shrink-0"
                            title={
                              isRtl
                                ? "استرجاع كافة الخطوط من هذه النسخة وتثبيتها مرة أخرى"
                                : "Undo and restore all fonts"
                            }
                          >
                            <Undo2 className="w-3.5 h-3.5 shrink-0" />
                            <span>{isRtl ? "استرجاع" : "Restore"}</span>
                          </button>
                          <button
                            type="button"
                            onClick={() => handleDeleteBackup(b.id)}
                            className="h-8 px-2.5 rounded-lg bg-rose-500/10 hover:bg-rose-500 text-rose-400 hover:text-white border border-rose-500/25 text-xs flex items-center gap-1 transition cursor-pointer whitespace-nowrap shrink-0"
                            title={
                              isRtl
                                ? "حذف هذه النسخة الاحتياطية من القرص"
                                : "Delete this backup folder"
                            }
                          >
                            <Trash2 className="w-3.5 h-3.5 shrink-0" />
                          </button>
                        </div>
                      </div>
                    );
                  })
                )}
              </div>

              <div className="px-4 sm:px-6 py-3.5 border-t border-[var(--color-border)] flex justify-end shrink-0">
                <button
                  type="button"
                  onClick={() => setShowBackupsModal(false)}
                  className="px-4 py-2 rounded-xl bg-[var(--color-control)] hover:bg-[var(--color-control-hover)] text-xs text-[var(--color-text-muted)] hover:text-[var(--color-text-header)] transition cursor-pointer"
                >
                  {isRtl ? "إغلاق" : "Close"}
                </button>
              </div>
            </div>
          </div>,
        )}
    </div>
  );
}
