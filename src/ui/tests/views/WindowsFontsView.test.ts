import { describe, it, expect } from "vitest";
import React from "react";
import { renderToString } from "react-dom/server";
import "../setup";
import WindowsFontsView, {
  normalizeEssentialDesignerCatalog,
  buildEssentialInstallPayload,
} from "../../src/components/views/WindowsFontsView";
import BatchJobProgressCard from "../../src/components/common/BatchJobProgressCard";

describe("WindowsFontsView Component & Logic Tests", () => {
  const CORE_FAMILIES = new Set([
    "segoe ui",
    "arial",
    "tahoma",
    "times new roman",
    "calibri",
    "consolas",
    "courier new",
    "verdana",
    "georgia",
  ]);

  const mockSystemFonts = [
    {
      id: "win-1",
      name: "Segoe UI Regular",
      family: "Segoe UI",
      format: "TTF",
      path: "C:\\Windows\\Fonts\\segoeui.ttf",
      isSystem: true,
    },
    {
      id: "win-2",
      name: "Arial Bold",
      family: "Arial",
      format: "TTF",
      path: "C:\\Windows\\Fonts\\arialbd.ttf",
      isSystem: true,
    },
    {
      id: "win-3",
      name: "Calibri",
      family: "Calibri",
      format: "TTF",
      path: "C:\\Windows\\Fonts\\calibri.ttf",
      isSystem: true,
    },
    {
      id: "win-4",
      name: "Amiri Custom",
      family: "Amiri",
      format: "OTF",
      path: "C:\\Users\\User\\AppData\\Local\\Microsoft\\Windows\\Fonts\\amiri.otf",
      isSystem: false,
    },
    {
      id: "win-5",
      name: "Cairo Light",
      family: "Cairo",
      format: "TTF",
      path: "C:\\Windows\\Fonts\\cairo-light.ttf",
      isSystem: false,
    },
  ];

  it("correctly identifies protected core Windows fonts vs user-installed fonts", () => {
    const isProtected = (font: any) => {
      const fam = (font.family || "").toLowerCase().trim();
      return CORE_FAMILIES.has(fam);
    };

    expect(isProtected(mockSystemFonts[0])).toBe(true); // Segoe UI
    expect(isProtected(mockSystemFonts[1])).toBe(true); // Arial
    expect(isProtected(mockSystemFonts[2])).toBe(true); // Calibri
    expect(isProtected(mockSystemFonts[3])).toBe(false); // Amiri Custom
    expect(isProtected(mockSystemFonts[4])).toBe(false); // Cairo Light
  });

  it("paginates system font collections with correct boundary mathematics", () => {
    const PAGE_SIZE = 36;
    const totalFonts = 250;
    const totalPages = Math.ceil(totalFonts / PAGE_SIZE);

    expect(totalPages).toBe(7);

    // Page 1: 0 to 36
    const p1Start = (1 - 1) * PAGE_SIZE;
    const p1End = Math.min(p1Start + PAGE_SIZE, totalFonts);
    expect(p1Start).toBe(0);
    expect(p1End).toBe(36);
    expect(p1End - p1Start).toBe(36);

    // Page 7 (last page): 216 to 250 (34 items)
    const p7Start = (7 - 1) * PAGE_SIZE;
    const p7End = Math.min(p7Start + PAGE_SIZE, totalFonts);
    expect(p7Start).toBe(216);
    expect(p7End).toBe(250);
    expect(p7End - p7Start).toBe(34);
  });

  it("handles single-page and zero-item edge cases cleanly", () => {
    const PAGE_SIZE = 36;
    const emptyFonts = 0;
    const singlePageFonts = 12;

    expect(Math.max(1, Math.ceil(emptyFonts / PAGE_SIZE))).toBe(1);
    expect(Math.max(1, Math.ceil(singlePageFonts / PAGE_SIZE))).toBe(1);
  });

  it("filters system fonts by search term across family, name and format", () => {
    const filterFonts = (list: any[], query: string) => {
      if (!query.trim()) return list;
      const q = query.toLowerCase().trim();
      return list.filter(
        (f) =>
          (f.name && f.name.toLowerCase().includes(q)) ||
          (f.family && f.family.toLowerCase().includes(q)) ||
          (f.format && f.format.toLowerCase().includes(q)),
      );
    };

    expect(filterFonts(mockSystemFonts, "segoe").length).toBe(1);
    expect(filterFonts(mockSystemFonts, "otf").length).toBe(1);
    expect(filterFonts(mockSystemFonts, "ttf").length).toBe(4);
    expect(filterFonts(mockSystemFonts, "cairo").length).toBe(1);
    expect(filterFonts(mockSystemFonts, "nonexistent").length).toBe(0);
  });

  it("generates unique keys even when IDs or paths are missing", () => {
    const edgeFonts = [
      { id: "font-1", name: "Font A", path: "C:\\pathA" },
      { id: null, name: "Font B", path: "C:\\pathB" },
      { id: null, name: "", path: "C:\\pathC" },
      { id: null, name: "", path: "" },
    ];

    const keys = edgeFonts.map(
      (f, i) => f.id || f.name || f.path || `win-fallback-${i}`,
    );
    expect(keys[0]).toBe("font-1");
    expect(keys[1]).toBe("Font B");
    expect(keys[2]).toBe("C:\\pathC");
    expect(keys[3]).toBe("win-fallback-3");
    expect(new Set(keys).size).toBe(4);
  });

  it("renders initial view container with Clean User Fonts button and User Dir filter", () => {
    const html = renderToString(
      React.createElement(WindowsFontsView, {
        onRefreshStats: () => {},
        t: {},
        isRtl: true,
      }),
    );

    expect(html).toBeDefined();
    expect(typeof html).toBe("string");
    expect(html).toContain('data-testid="win-clean-user-fonts-btn"');
    expect(html).toContain("تنظيف خطوط المستخدم");
    expect(html).toContain("مجلد المستخدم (AppData)");
  });

  it("renders BatchJobProgressCard with live telemetry, ETA, speed, and cancel control", () => {
    const html = renderToString(
      React.createElement(BatchJobProgressCard, {
        isRtl: true,
        onCancel: () => {},
        job: {
          jobId: "batch-test-1",
          kind: "install_all_system",
          scope: "system",
          status: "running",
          phase: "processing",
          total: 10939,
          processed: 4200,
          succeeded: 4100,
          skipped: 100,
          failed: 0,
          scheduledReboot: 0,
          percent: 38,
          fontsPerSec: 1850,
          etaSeconds: 4,
          elapsedSeconds: 2.3,
          currentFont: "Cairo-Bold.ttf",
          elevated: true,
          cancelled: false,
          message: "Installing...",
          error: null,
          backupId: null,
          startedAt: 1700000000,
          updatedAt: 1700000002,
        },
      }),
    );

    expect(html).toContain('data-testid="batch-job-progress-card"');
    expect(html).toContain('data-testid="batch-job-cancel-btn"');
    expect(html).toContain("38%");
    expect(html).toContain("Cairo-Bold.ttf");
    expect(html).toContain("صلاحيات النظام (UAC)");
  });

  it("normalizes and renders Essential Designer 800 categories, ~1,000 workstation progress, and 1-click install trigger", () => {
    const sampleCatalog = normalizeEssentialDesignerCatalog({
      success: true,
      targetTotalFonts: 1000,
      windowsCoreCount: 192,
      essentialInstalledCount: 210,
      essentialTargetCount: 800,
      localReadyCount: 420,
      totalCatalogFamilies: 135,
      categories: [
        {
          id: "ui_ux",
          nameEn: "UI/UX & Frontend",
          nameAr: "واجهات المستخدم وتطوير الويب",
          descriptionEn: "Clean interface sans-serifs",
          descriptionAr: "خطوط واجهات نظيفة",
          familyCount: 30,
          estimatedFonts: 180,
          installedFamiliesCount: 12,
          installedFontsCount: 64,
          families: [
            { name: "Inter", installed: true, localAvailable: true },
            { name: "DM Sans", installed: false, localAvailable: true },
          ],
        },
        {
          id: "graphic_branding",
          nameEn: "Graphic Design & Branding",
          nameAr: "الجرافيك والهويات البصرية",
          familyCount: 40,
          estimatedFonts: 240,
          installedFamiliesCount: 10,
          installedFontsCount: 55,
          families: [{ name: "Montserrat", installed: true, localAvailable: true }],
        },
        {
          id: "motion_video",
          nameEn: "Motion Graphics & Video",
          nameAr: "المونتاج والموشن جرافيكس",
          familyCount: 25,
          estimatedFonts: 140,
          installedFamiliesCount: 5,
          installedFontsCount: 25,
          families: [{ name: "Bebas Neue", installed: false, localAvailable: true }],
        },
        {
          id: "arabic_essential",
          nameEn: "Arabic Design & Typography",
          nameAr: "الخطوط العربية الأساسية للتصميم",
          familyCount: 30,
          estimatedFonts: 180,
          installedFamiliesCount: 8,
          installedFontsCount: 48,
          families: [{ name: "Cairo", installed: true, localAvailable: true }],
        },
        {
          id: "monospace_dev",
          nameEn: "Monospace & Tech HUD",
          nameAr: "خطوط البرمجة والبيانات التقنية",
          familyCount: 10,
          estimatedFonts: 60,
          installedFamiliesCount: 3,
          installedFontsCount: 18,
          families: [{ name: "JetBrains Mono", installed: true, localAvailable: true }],
        },
      ],
    });

    expect(sampleCatalog).not.toBeNull();
    expect(sampleCatalog?.categories).toHaveLength(5);

    const payload = buildEssentialInstallPayload({
      scope: "system",
      categories: ["ui_ux", "arabic_essential"],
    });
    expect(payload).toEqual({
      scope: "system",
      categories: ["ui_ux", "arabic_essential"],
      async: true,
    });

    const htmlAr = renderToString(
      React.createElement(WindowsFontsView, {
        onRefreshStats: () => {},
        t: {},
        isRtl: true,
        initialEssentialCatalog: sampleCatalog,
      }),
    );

    expect(htmlAr).toContain('data-testid="essential-designer-panel"');
    expect(htmlAr).toContain("حزمة المصمم الأساسية (~800 خط)");
    expect(htmlAr).toContain('data-testid="essential-category-ui_ux"');
    expect(htmlAr).toContain('data-testid="essential-category-graphic_branding"');
    expect(htmlAr).toContain('data-testid="essential-category-motion_video"');
    expect(htmlAr).toContain('data-testid="essential-category-arabic_essential"');
    expect(htmlAr).toContain('data-testid="essential-category-monospace_dev"');
    expect(htmlAr).toContain("واجهات المستخدم وتطوير الويب");
    expect(htmlAr).toContain("الخطوط العربية الأساسية للتصميم");
    expect(htmlAr).toContain('data-testid="install-essential-designer-btn"');
    expect(htmlAr).toContain("تثبيت خطوط التصميم الأساسية (~800 خط)");
    expect(htmlAr).toContain("النظام بالكامل (C:\\Windows\\Fonts)");

    const htmlEn = renderToString(
      React.createElement(WindowsFontsView, {
        onRefreshStats: () => {},
        t: {},
        isRtl: false,
        initialEssentialCatalog: sampleCatalog,
      }),
    );
    expect(htmlEn).toContain("Essential Designer 800");
    expect(htmlEn).toContain("UI/UX &amp; Frontend");
    expect(htmlEn).toContain("Install Essential Designer Fonts (~800)");

    // Verify BatchJobProgressCard supports install_essential_designer downloading phase
    const jobHtml = renderToString(
      React.createElement(BatchJobProgressCard, {
        isRtl: true,
        onCancel: () => {},
        job: {
          jobId: "batch-essential-1",
          kind: "install_essential_designer",
          scope: "system",
          status: "running",
          phase: "downloading",
          total: 800,
          processed: 200,
          succeeded: 195,
          skipped: 5,
          failed: 0,
          scheduledReboot: 0,
          percent: 25,
          fontsPerSec: 120,
          etaSeconds: 5,
          elapsedSeconds: 1.7,
          currentFont: "IBM Plex Sans Arabic",
          elevated: false,
          cancelled: false,
          message: "Downloading...",
          startedAt: 1700000000,
          updatedAt: 1700000002,
        },
      }),
    );
    expect(jobHtml).toContain("تثبيت حزمة المصمم الأساسية (~800 خط)");
    expect(jobHtml).toContain("جاري تنزيل عائلات التصميم المفقودة بالتوازي...");
  });
});
