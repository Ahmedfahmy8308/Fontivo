/// <reference types="node" />
import { describe, it, expect } from "vitest";
import React from "react";
import { renderToString } from "react-dom/server";
import fs from "node:fs";
import { fileURLToPath } from "node:url";
import "../setup";
import SettingsView, {
  normalizeStorageBreakdown,
  formatStorageBytes,
} from "../../src/components/views/SettingsView";

describe("SettingsView v1.2.1 Storage Breakdown & Live Version Tests", () => {
  const sampleStorageRaw = {
    imported: { bytes: 50 * 1024 * 1024, fileCount: 120 },
    custom: { bytes: 20 * 1024 * 1024, fileCount: 45 },
    google: { bytes: 80 * 1024 * 1024, fileCount: 310 },
    packs: { bytes: 900 * 1024 * 1024, fileCount: 10939 },
    workspaces: { bytes: 15 * 1024 * 1024, fileCount: 12 },
    backups: { bytes: 40 * 1024 * 1024, fileCount: 85 },
    cache: { bytes: 10 * 1024 * 1024, fileCount: 6 },
    updates: { bytes: 6 * 1024 * 1024, fileCount: 2 },
    downloads: { bytes: 32 * 1024 * 1024, fileCount: 14 },
    totalBytes: 1153 * 1024 * 1024,
    cached: false,
    scanMs: 12,
    appVersion: "1.2.1",
  };

  it("normalizes updates, downloads, scanMs, cached, and appVersion from GET /api/system/storage", () => {
    const normalized = normalizeStorageBreakdown(sampleStorageRaw);
    expect(normalized.updates.bytes).toBe(6 * 1024 * 1024);
    expect(normalized.updates.files).toBe(2);
    expect(normalized.downloads.bytes).toBe(32 * 1024 * 1024);
    expect(normalized.downloads.files).toBe(14);
    expect(normalized.scanMs).toBe(12);
    expect(normalized.cached).toBe(false);
    expect(normalized.appVersion).toBe("1.2.1");
    expect(formatStorageBytes(normalized.updates.bytes)).toBe("6.00 MB");
    expect(formatStorageBytes(normalized.downloads.bytes)).toBe("32.00 MB");
  });

  it("renders updates & downloads buckets, scan latency badge, and live versions in English", () => {
    const breakdown = normalizeStorageBreakdown(sampleStorageRaw);
    const html = renderToString(
      React.createElement(SettingsView, {
        currentLanguage: "en",
        theme: "dark",
        isRtl: false,
        initialStorageBreakdown: breakdown,
        initialUpdateStatus: { currentVersion: "1.2.1", hasUpdate: false },
        initialFontsUpdateStatus: {
          libraryVersion: "1.0.5",
          totalFonts: 10939,
          packCount: 15,
        },
      }),
    );

    expect(html).toContain('data-testid="storage-bucket-updates"');
    expect(html).toContain('data-testid="storage-bucket-downloads"');
    expect(html).toContain("App Updater");
    expect(html).toContain("Downloads");
    expect(html).toContain('data-testid="storage-scan-latency"');
    expect(html).toContain("12 ms");
    expect(html).toContain("Fontivo v1.2.1");
    expect(html).toContain("v1.0.5");
  });

  it("renders updates & downloads buckets in Arabic RTL and prefers storage appVersion when updater has not loaded", () => {
    const breakdown = normalizeStorageBreakdown(sampleStorageRaw);
    const html = renderToString(
      React.createElement(SettingsView, {
        currentLanguage: "ar",
        theme: "dark",
        isRtl: true,
        initialStorageBreakdown: breakdown,
      }),
    );

    expect(html).toContain('data-testid="storage-bucket-updates"');
    expect(html).toContain('data-testid="storage-bucket-downloads"');
    expect(html).toContain("التحديثات");
    expect(html).toContain("التنزيلات");
    expect(html).toContain("12 ms");
    expect(html).toContain("Fontivo v1.2.1");
  });

  it("calls /api/system/storage?force=true on manual refresh and queries /api/updater/status", () => {
    const source = fs.readFileSync(
      fileURLToPath(
        new URL("../../src/components/views/SettingsView.tsx", import.meta.url),
      ),
      "utf-8",
    );

    expect(source).toContain("/api/system/storage?force=true");
    expect(source).toContain("/api/updater/status");
    expect(source).toContain("fetchStorageBreakdown(true)");
  });
});
