export interface NetworkStatus {
  online: boolean;
  latencyMs: number;
}

export interface ProcessResourceInfo {
  name: string;
  pid: number;
  ramMb: number;
  cpuPercent: number;
  status?: string;
}

export interface GpuTelemetryItem {
  name: string;
  vendor?: string;
  luid?: string;
  isDiscrete?: boolean;
  usagePercent: number;
  vramUsedMb: number;
  vramTotalMb: number;
  sharedVramMb?: number;
  telemetrySource?: string;
}

export interface RamData {
  processRamMb?: number;
  ramMb?: number;
  engineRamMb?: number;
  webviewRamMb?: number;
  systemUsedMb?: number;
  systemTotalMb?: number;
  systemCachedMb?: number;
  systemPercent?: number;
  cpuPercent?: number;
  cpuCores?: number;
  cpuModel?: string;
  gpuName?: string;
  gpuPercent?: number;
  vramUsedMb?: number;
  vramTotalMb?: number;
  gpus?: GpuTelemetryItem[];
  sampledAtMs?: number;
  isRealTime?: boolean;
  gdiHandlesCount?: number;
  fontCacheMb?: number;
  topProcesses?: ProcessResourceInfo[];
  [key: string]: unknown;
}

export interface EssentialDesignerFamilyItem {
  name: string;
  installed: boolean;
  localAvailable: boolean;
}

export interface EssentialDesignerCategory {
  id: string;
  nameEn: string;
  nameAr: string;
  descriptionEn?: string;
  descriptionAr?: string;
  familyCount: number;
  estimatedFonts: number;
  installedFamiliesCount: number;
  installedFontsCount: number;
  localOnlyFamiliesCount?: number;
  googleDownloadFamiliesCount?: number;
  families: EssentialDesignerFamilyItem[];
}

export interface EssentialDesignerCatalogResponse {
  success?: boolean;
  targetTotalFonts: number;
  windowsCoreCount: number;
  essentialInstalledCount: number;
  essentialTargetCount: number;
  localReadyCount: number;
  totalCatalogFamilies: number;
  installedFamiliesCount?: number;
  localOnlyFamiliesCount?: number;
  googleDownloadFamiliesCount?: number;
  categories: EssentialDesignerCategory[];
}

export interface SystemHealthCheck {
  name: string;
  status: "ok" | "warning" | "error" | string;
  message?: string;
}

export interface SystemHealth {
  status: string;
  registryIssues?: number;
  memoryStatus?: string;
  fontServiceStatus?: string;
  checks?: SystemHealthCheck[];
  details?: Record<string, unknown>;
  [key: string]: unknown;
}

export interface WindowsFont {
  id?: string;
  name: string;
  family?: string;
  path?: string;
  file?: string;
  format?: string;
  hive?: string;
  isSystemCore?: boolean;
  isEssentialCreative?: boolean;
  pendingRebootDelete?: boolean;
  [key: string]: unknown;
}

export interface AdobeStatus {
  photoshopRunning?: boolean;
  illustratorRunning?: boolean;
  indesignRunning?: boolean;
  bridgeInstalled?: boolean;
  maxFileSizeGb?: number;
  supportsPsb?: boolean;
  smartPsdSeeker?: boolean;
  parallelWorkers?: number;
  scanningCount?: number;
  [key: string]: unknown;
}
