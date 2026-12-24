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

describe("SystemHealthView v1.2.1 Multi-GPU, Real Fontivo RAM & Zero-Lag Polling Tests", () => {
  const multiGpuRamPayload = {
    processRamMb: 92,
    ramMb: 92,
    engineRamMb: 24,
    webviewRamMb: 68,
    systemUsedMb: 10240,
    systemTotalMb: 32768,
    systemPercent: 31,
    cpuPercent: 14,
    cpuCores: 16,
    cpuModel: "Intel Core i7-13700H",
    gpuName: "NVIDIA GeForce RTX 4060 Laptop GPU",
    gpuPercent: 27,
    vramUsedMb: 1840,
    vramTotalMb: 8192,
    gpus: [
      {
        name: "Intel(R) Iris(R) Xe Graphics",
        vendor: "Intel",
        luid: "0x00000000_00010A42",
        isDiscrete: false,
        usagePercent: 8,
        vramUsedMb: 128,
        vramTotalMb: 1024,
        sharedVramMb: 420,
        telemetrySource: "dxgi+pdh",
      },
      {
        name: "NVIDIA GeForce RTX 4060 Laptop GPU",
        vendor: "NVIDIA",
        luid: "0x00000000_00011B90",
        isDiscrete: true,
        usagePercent: 27,
        vramUsedMb: 1840,
        vramTotalMb: 8192,
        sharedVramMb: 96,
        telemetrySource: "dxgi+pdh",
      },
    ],
    sampledAtMs: 1735000000000,
    isRealTime: true,
    gdiHandlesCount: 164,
    topProcesses: [
      { name: "Photoshop.exe", pid: 4120, ramMb: 3200, cpuPercent: 12.4 },
      { name: "Fontivo.exe", pid: 8821, ramMb: 24, cpuPercent: 0.3 },
    ],
  };

  it("normalizes Multi-GPU arrays and Engine + WebView2 RAM breakdown accurately", () => {
    const normalized = normalizeResourcesPayload(multiGpuRamPayload);
    expect(normalized.processRamMb).toBe(92);
    expect(normalized.engineRamMb).toBe(24);
    expect(normalized.webviewRamMb).toBe(68);
    expect(normalized.isRealTime).toBe(true);
    expect(normalized.gpus).toHaveLength(2);
    expect(normalized.gpus?.[0].isDiscrete).toBe(false);
    expect(normalized.gpus?.[0].usagePercent).toBe(8);
    expect(normalized.gpus?.[1].isDiscrete).toBe(true);
    expect(normalized.gpus?.[1].usagePercent).toBe(27);
    expect(normalized.gpus?.[1].vramUsedMb).toBe(1840);
    expect(normalized.gpus?.[1].vramTotalMb).toBe(8192);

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

  it("renders Multi-GPU strip with Integrated & Discrete GPUs and real Engine/UI RAM in English", () => {
    const html = renderToString(
      React.createElement(SystemHealthView, {
        isRtl: false,
        initialRamData: multiGpuRamPayload,
        initialHealthData: { deadEntries: [] },
      }),
    );

    expect(html).toContain('data-testid="multi-gpu-strip"');
    expect(html).toContain('data-testid="gpu-adapter-card-0"');
    expect(html).toContain('data-testid="gpu-adapter-card-1"');
    expect(html).toContain("Intel(R) Iris(R) Xe Graphics");
    expect(html).toContain("NVIDIA GeForce RTX 4060 Laptop GPU");
    expect(html).toContain("Integrated");
    expect(html).toContain("Discrete");
    expect(html).toContain("27%");
    expect(html).toContain("8%");
    expect(html).toContain("1,840 / 8,192 MB");
    expect(html).toContain('data-testid="fontivo-ram-breakdown"');
    expect(html).toContain("Engine: 24 MB • UI: 68 MB");
    expect(html).toContain('data-testid="realtime-telemetry-dot"');
    expect(html).toContain("Live (1.5s)");
  });

  it("renders full Arabic RTL Multi-GPU labels and Engine/UI RAM breakdown without untranslated English leaks", () => {
    const html = renderToString(
      React.createElement(SystemHealthView, {
        isRtl: true,
        initialRamData: multiGpuRamPayload,
        initialHealthData: { deadEntries: [] },
      }),
    );

    expect(html).toContain('data-testid="multi-gpu-strip"');
    expect(html).toContain("مدمج");
    expect(html).toContain("منفصل");
    expect(html).toContain("كروت شاشة");
    expect(html).toContain("المحرك (Rust):");
    expect(html).toContain("24 MB");
    expect(html).toContain("الواجهة (UI):");
    expect(html).toContain("68 MB");
    expect(html).toContain("مراقبة حية (1.5ث)");
  });

  it("renders single GPU cleanly inside the GPU card without redundant Multi-GPU strip", () => {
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

    expect(html).toContain('data-testid="gpu-telemetry-card"');
    expect(html).not.toContain('data-testid="multi-gpu-strip"');
    expect(html).toContain("NVIDIA GeForce RTX 4060 Laptop GPU");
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
