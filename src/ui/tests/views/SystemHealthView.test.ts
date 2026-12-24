/// <reference types="node" />
import { describe, it, expect } from "vitest";
import React from "react";
import { renderToString } from "react-dom/server";
import fs from "node:fs";
import { fileURLToPath } from "node:url";
import "../setup";
import SystemHealthView, {
  RAM_POLL_INTERVAL_MS,
  TELEMETRY_POLL_INTERVAL_MS,
  normalizeGpuTelemetry,
  normalizeResourcesPayload,
} from "../../src/components/views/SystemHealthView";

describe("SystemHealthView v1.2.2 Deduplicated Multi-GPU, Non-Truncated Fontivo RAM & Zero-Lag Polling Tests", () => {
  const multiGpuRamPayload = {
    processRamMb: 679,
    ramMb: 679,
    engineRamMb: 90,
    webviewRamMb: 589,
    systemUsedMb: 10240,
    systemTotalMb: 32768,
    systemPercent: 31,
    cpuPercent: 14,
    cpuCores: 16,
    cpuModel: "Intel Core i7-13700H",
    gpuName: "NVIDIA GeForce RTX 3050 Laptop GPU",
    gpuPercent: 27,
    vramUsedMb: 1840,
    vramTotalMb: 4096,
    gpus: [
      {
        name: "Intel(R) UHD Graphics",
        vendor: "Intel",
        luid: "0x00000000_00010A42",
        isDiscrete: false,
        usagePercent: 8,
        vramUsedMb: 128,
        vramTotalMb: 1024,
        sharedVramMb: 1156,
        telemetrySource: "dxgi+pdh",
      },
      {
        name: "NVIDIA GeForce RTX 3050 Laptop GPU",
        vendor: "NVIDIA",
        luid: "0x00000000_00011B90",
        isDiscrete: true,
        usagePercent: 27,
        vramUsedMb: 1840,
        vramTotalMb: 4096,
        sharedVramMb: 96,
        telemetrySource: "dxgi+pdh",
      },
    ],
    sampledAtMs: 1735000000000,
    isRealTime: true,
    gdiHandlesCount: 164,
    topProcesses: [
      { name: "Photoshop.exe", pid: 4120, ramMb: 3200, cpuPercent: 12.4 },
      { name: "Fontivo.exe", pid: 8821, ramMb: 90, cpuPercent: 0.3 },
    ],
  };

  it("normalizes Multi-GPU arrays and Engine + WebView2 RAM breakdown accurately", () => {
    const normalized = normalizeResourcesPayload(multiGpuRamPayload);
    expect(normalized.processRamMb).toBe(679);
    expect(normalized.engineRamMb).toBe(90);
    expect(normalized.webviewRamMb).toBe(589);
    expect(normalized.isRealTime).toBe(true);
    expect(normalized.gpus).toHaveLength(2);
    expect(normalized.gpus?.[0].isDiscrete).toBe(false);
    expect(normalized.gpus?.[0].usagePercent).toBe(8);
    expect(normalized.gpus?.[0].sharedVramMb).toBe(1156);
    expect(normalized.gpus?.[1].isDiscrete).toBe(true);
    expect(normalized.gpus?.[1].usagePercent).toBe(27);
    expect(normalized.gpus?.[1].vramUsedMb).toBe(1840);
    expect(normalized.gpus?.[1].vramTotalMb).toBe(4096);

    const singleFallback = normalizeGpuTelemetry([], {
      gpuName: "AMD Radeon RX 7800 XT",
      gpuPercent: 41,
      vramUsedMb: 3100,
      vramTotalMb: 16384,
    });
    expect(singleFallback).toHaveLength(1);
    expect(singleFallback[0].isDiscrete).toBe(true);
    expect(singleFallback[0].usagePercent).toBe(41);
  });

  it("renders 2 GPUs with 3-card top row + dedicated 2-GPU strip so RTX 3050 appears EXACTLY ONCE, plus non-truncated Fontivo chips and clear Shared VRAM label (English)", () => {
    const html = renderToString(
      React.createElement(SystemHealthView, {
        isRtl: false,
        initialRamData: multiGpuRamPayload,
        initialHealthData: { deadEntries: [] },
      }),
    );

    // Top row is 3-column (RAM, CPU, Fontivo) — NO duplicate GPU summary card!
    expect(html).toContain(
      'data-testid="telemetry-kpi-grid" class="grid grid-cols-1 md:grid-cols-3 gap-3.5"',
    );
    expect(html).not.toContain('data-testid="gpu-telemetry-card"');

    // Dedicated Multi-GPU section renders each GPU EXACTLY ONCE
    expect(html).toContain('data-testid="multi-gpu-strip"');
    expect(html).toContain("Graphics Adapters (2)");
    expect(html).toContain('data-testid="gpu-adapter-card-0"');
    expect(html).toContain('data-testid="gpu-adapter-card-1"');

    // Verify RTX 3050 visible label appears EXACTLY ONCE (not duplicated!)
    const rtxVisibleMatches = html.match(
      />NVIDIA GeForce RTX 3050 Laptop GPU</g,
    );
    expect(rtxVisibleMatches).toHaveLength(1);

    const intelVisibleMatches = html.match(/>Intel\(R\) UHD Graphics</g);
    expect(intelVisibleMatches).toHaveLength(1);

    expect(html).toContain("Integrated");
    expect(html).toContain("Discrete");
    expect(html).toContain("27%");
    expect(html).toContain("8%");
    expect(html).toContain("1,840 / 4,096 MB VRAM");

    // Clear Shared VRAM label (no cryptic "+1,156 MB")
    expect(html).toContain("Shared:");
    expect(html).toContain("1,156 MB");
    expect(html).not.toContain("+1,156 MB");

    // Non-truncating flex-wrap chips for Fontivo Engine & UI RAM
    expect(html).toContain('data-testid="fontivo-ram-breakdown"');
    expect(html).toContain('data-testid="fontivo-engine-ram-chip"');
    expect(html).toContain('data-testid="fontivo-ui-ram-chip"');
    expect(html).toContain("Engine:");
    expect(html).toContain("90 MB");
    expect(html).toContain("UI:");
    expect(html).toContain("589 MB");
    expect(html).toContain('data-testid="realtime-telemetry-dot"');
    expect(html).toContain("Live (1.5s)");
  });

  it("renders full Arabic RTL Multi-GPU labels, Shared VRAM label, and non-truncated Engine/UI chips without untranslated leaks", () => {
    const html = renderToString(
      React.createElement(SystemHealthView, {
        isRtl: true,
        initialRamData: multiGpuRamPayload,
        initialHealthData: { deadEntries: [] },
      }),
    );

    expect(html).not.toContain('data-testid="gpu-telemetry-card"');
    expect(html).toContain('data-testid="multi-gpu-strip"');
    expect(html).toContain("معالجات الرسوميات (2)");
    expect(html).toContain("مدمج");
    expect(html).toContain("منفصل");
    expect(html).toContain("ذاكرة مشتركة:");
    expect(html).toContain("1,156 MB");
    expect(html).not.toContain("+1,156 MB");
    expect(html).toContain("المحرك (Rust):");
    expect(html).toContain("90 MB");
    expect(html).toContain("الواجهة (UI):");
    expect(html).toContain("589 MB");
    expect(html).toContain("مراقبة حية (1.5ث)");

    // RTX 3050 rendered EXACTLY ONCE in Arabic mode too
    const rtxVisibleMatches = html.match(
      />NVIDIA GeForce RTX 3050 Laptop GPU</g,
    );
    expect(rtxVisibleMatches).toHaveLength(1);
  });

  it("renders single GPU cleanly inside a 4-card top grid without duplicate Multi-GPU strip", () => {
    const singleGpuPayload = {
      ...multiGpuRamPayload,
      gpus: [multiGpuRamPayload.gpus[1]],
    };
    const html = renderToString(
      React.createElement(SystemHealthView, {
        isRtl: false,
        initialRamData: singleGpuPayload,
      }),
    );

    expect(html).toContain(
      'data-testid="telemetry-kpi-grid" class="grid grid-cols-1 sm:grid-cols-2 xl:grid-cols-4 gap-3.5"',
    );
    expect(html).toContain('data-testid="gpu-telemetry-card"');
    expect(html).not.toContain('data-testid="multi-gpu-strip"');
    expect(html).toContain("NVIDIA GeForce RTX 3050 Laptop GPU");
    expect(html).toContain("Discrete");
  });

  it("polls ONLY /api/system/resources every 1500ms with in-flight guard and NEVER polls /api/system/health on interval", () => {
    expect(RAM_POLL_INTERVAL_MS).toBe(1500);
    expect(TELEMETRY_POLL_INTERVAL_MS).toBe(1500);

    const source = fs.readFileSync(
      fileURLToPath(
        new URL("../../src/components/views/SystemHealthView.tsx", import.meta.url),
      ),
      "utf-8",
    );

    // Must use in-flight guard for resources telemetry
    expect(source).toContain("telemetryInFlightRef");
    // Interval must call fetchResourcesTelemetry ONLY
    expect(source).toMatch(
      /setInterval\(\s*fetchResourcesTelemetry,\s*TELEMETRY_POLL_INTERVAL_MS/,
    );
    // Manual refresh must pass ?force=true to /api/system/health
    expect(source).toContain("/api/system/health?force=true");
    // /api/system/ram-status is no longer double-polled inside SystemHealthView
    expect(source).not.toContain("/api/system/ram-status");
  });
});
