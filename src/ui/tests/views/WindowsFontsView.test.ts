import { describe, it, expect } from "vitest";
import React from "react";
import { renderToString } from "react-dom/server";
import "../setup";
import WindowsFontsView, {
  classifyWindowsFont,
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

  it("keeps Essential Designer panel OUT of main page body and places it as 4th option inside Restore & Manage modal with configurator, breakdown pills, and backend isEssentialCreative classification", () => {
    const sampleCatalog = normalizeEssentialDesignerCatalog({
      success: true,
      targetTotalFonts: 1000,
      windowsCoreCount: 192,
      essentialInstalledCount: 210,
      essentialTargetCount: 800,
      localReadyCount: 420,
      totalCatalogFamilies: 135,
      installedFamiliesCount: 38,
      localOnlyFamiliesCount: 64,
      googleDownloadFamiliesCount: 33,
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
          localOnlyFamiliesCount: 14,
          googleDownloadFamiliesCount: 4,
          families: [
            { name: "Inter", installed: true, localAvailable: true },
            { name: "DM Sans", installed: false, localAvailable: true },
            { name: "Geist", installed: false, localAvailable: false },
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
          localOnlyFamiliesCount: 20,
          googleDownloadFamiliesCount: 10,
          families: [
            { name: "Montserrat", installed: true, localAvailable: true },
          ],
        },
        {
          id: "motion_video",
          nameEn: "Motion Graphics & Video",
          nameAr: "المونتاج والموشن جرافيكس",
          familyCount: 25,
          estimatedFonts: 140,
          installedFamiliesCount: 5,
          installedFontsCount: 25,
          localOnlyFamiliesCount: 12,
          googleDownloadFamiliesCount: 8,
          families: [
            { name: "Bebas Neue", installed: false, localAvailable: true },
          ],
        },
        {
          id: "arabic_essential",
          nameEn: "Arabic Design & Typography",
          nameAr: "الخطوط العربية الأساسية للتصميم",
          familyCount: 30,
          estimatedFonts: 180,
          installedFamiliesCount: 8,
          installedFontsCount: 48,
          localOnlyFamiliesCount: 14,
          googleDownloadFamiliesCount: 8,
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
          localOnlyFamiliesCount: 4,
          googleDownloadFamiliesCount: 3,
          families: [
            { name: "JetBrains Mono", installed: true, localAvailable: true },
          ],
        },
      ],
    });

    expect(sampleCatalog).not.toBeNull();
    expect(sampleCatalog?.categories).toHaveLength(5);
    expect(sampleCatalog?.installedFamiliesCount).toBe(38);
    expect(sampleCatalog?.localOnlyFamiliesCount).toBe(64);
    expect(sampleCatalog?.googleDownloadFamiliesCount).toBe(33);

    const payload = buildEssentialInstallPayload({
      scope: "system",
      categories: ["ui_ux", "arabic_essential"],
    });
    expect(payload).toEqual({
      scope: "system",
      categories: ["ui_ux", "arabic_essential"],
      async: true,
    });

    // 1. Default main page body MUST NOT contain Essential Designer panel
    const mainPageHtml = renderToString(
      React.createElement(WindowsFontsView, {
        onRefreshStats: () => {},
        t: {},
        isRtl: true,
        initialEssentialCatalog: sampleCatalog,
      }),
    );
    expect(mainPageHtml).not.toContain('data-testid="essential-designer-panel"');
    expect(mainPageHtml).not.toContain(
      'data-testid="essential-designer-modal-view"',
    );
    expect(mainPageHtml).toContain("استعادة وإدارة الخطوط");

    // 2. Backend isEssentialCreative: true classifies font into Essential Design filter
    const classifiedCustom = classifyWindowsFont({
      id: "custom-backend-1",
      name: "SpecialStudioDisplay-Regular",
      family: "Special Studio Display",
      path: "C:\\Windows\\Fonts\\special.ttf",
      isSystemCore: false,
      isEssentialCreative: true,
    });
    expect(classifiedCustom.isCreative).toBe(true);
    expect(classifiedCustom.isEssentialCreative).toBe(true);

    const stripComments = (html: string) => html.replace(/<!--\s*-->/g, "");

    const viewWithBackendFonts = stripComments(
      renderToString(
        React.createElement(WindowsFontsView, {
          onRefreshStats: () => {},
          t: {},
          isRtl: true,
          initialFonts: [
            {
              id: "f-core",
              name: "Segoe UI",
              family: "Segoe UI",
              isSystemCore: true,
              isEssentialCreative: false,
            },
            {
              id: "f-ess",
              name: "BrandNewBackendCreative",
              family: "BrandNewBackendCreative",
              isSystemCore: false,
              isEssentialCreative: true,
            },
            {
              id: "f-ext",
              name: "RandomUserFont",
              family: "RandomUserFont",
              isSystemCore: false,
              isEssentialCreative: false,
            },
          ],
        }),
      ),
    );
    expect(viewWithBackendFonts).toContain('data-testid="win-filter-creative"');
    expect(viewWithBackendFonts).toContain("خطوط التصميم الأساسية (1)");
    expect(viewWithBackendFonts).toContain("خطوط خارجية أخرى (1)");

    // 3. Restore & Manage modal (options view) renders 4-option 2x2 grid with Essential Designer 4th option
    const modalOptionsHtmlAr = stripComments(
      renderToString(
        React.createElement(WindowsFontsView, {
          onRefreshStats: () => {},
          t: {},
          isRtl: true,
          initialEssentialCatalog: sampleCatalog,
          initialShowRestoreModal: true,
          initialRestoreModalView: "options",
        }),
      ),
    );
    expect(modalOptionsHtmlAr).toContain(
      'data-testid="restore-modal-options-grid"',
    );
    expect(modalOptionsHtmlAr).toContain("md:grid-cols-2");
    expect(modalOptionsHtmlAr).toContain("تنظيف خطوط المستخدم فقط");
    expect(modalOptionsHtmlAr).toContain("استعادة خطوط ويندوز الأصلية فقط");
    expect(modalOptionsHtmlAr).toContain("استعادة مع الإبقاء على خطوط التصميم");
    expect(modalOptionsHtmlAr).toContain(
      'data-testid="restore-option-essential-designer"',
    );
    expect(modalOptionsHtmlAr).toContain("تثبيت حزمة المصمم الأساسية (~800 خط)");
    expect(modalOptionsHtmlAr).toContain("402 / 1,000");
    expect(modalOptionsHtmlAr).toContain(
      'data-testid="open-essential-configurator-btn"',
    );
    expect(modalOptionsHtmlAr).toContain("تخصيص وتثبيت الحزمة");

    // 4. Essential Designer Setup View inside modal renders Back button, pre-install breakdown pills, 5 categories & install trigger
    const modalEssentialHtmlAr = renderToString(
      React.createElement(WindowsFontsView, {
        onRefreshStats: () => {},
        t: {},
        isRtl: true,
        initialEssentialCatalog: sampleCatalog,
        initialShowRestoreModal: true,
        initialRestoreModalView: "essential_designer",
      }),
    );
    expect(modalEssentialHtmlAr).toContain(
      'data-testid="essential-designer-modal-view"',
    );
    expect(modalEssentialHtmlAr).toContain(
      'data-testid="essential-back-to-options-btn"',
    );
    expect(modalEssentialHtmlAr).toContain("← العودة لخيارات الإدارة");
    expect(modalEssentialHtmlAr).toContain(
      'data-testid="essential-preinstall-breakdown"',
    );
    expect(modalEssentialHtmlAr).toContain("مثبت بالفعل (38 عائلة)");
    expect(modalEssentialHtmlAr).toContain(
      "جاهز من مكتبة Fontivo المحلية (64 عائلة / 420 خط)",
    );
    expect(modalEssentialHtmlAr).toContain(
      "سيتم تنزيلها من Google Fonts (33 عائلة)",
    );
    expect(modalEssentialHtmlAr).toContain(
      'data-testid="essential-category-ui_ux"',
    );
    expect(modalEssentialHtmlAr).toContain(
      'data-testid="essential-category-graphic_branding"',
    );
    expect(modalEssentialHtmlAr).toContain(
      'data-testid="essential-category-motion_video"',
    );
    expect(modalEssentialHtmlAr).toContain(
      'data-testid="essential-category-arabic_essential"',
    );
    expect(modalEssentialHtmlAr).toContain(
      'data-testid="essential-category-monospace_dev"',
    );
    expect(modalEssentialHtmlAr).toContain(
      'data-testid="install-essential-designer-btn"',
    );
    expect(modalEssentialHtmlAr).toContain("ابدأ التثبيت الآن (~800 خط)");
    expect(modalEssentialHtmlAr).toContain(
      "النظام بالكامل (C:\\Windows\\Fonts)",
    );

    const modalEssentialHtmlEn = renderToString(
      React.createElement(WindowsFontsView, {
        onRefreshStats: () => {},
        t: {},
        isRtl: false,
        initialEssentialCatalog: sampleCatalog,
        initialShowRestoreModal: true,
        initialRestoreModalView: "essential_designer",
      }),
    );
    expect(modalEssentialHtmlEn).toContain("← Back to Management Options");
    expect(modalEssentialHtmlEn).toContain("Already Installed (38 families)");
    expect(modalEssentialHtmlEn).toContain(
      "Ready from Local Fontivo Library (64 families / 420 fonts)",
    );
    expect(modalEssentialHtmlEn).toContain(
      "Will Download from Google Fonts (33 families)",
    );
    expect(modalEssentialHtmlEn).toContain("UI/UX &amp; Frontend");
    expect(modalEssentialHtmlEn).toContain("Start Installing Now (~800 fonts)");
  });

  it("renders multi-step live progress and post-install failedFamilies report in BatchJobProgressCard", () => {
    // 1. Live multi-step progress during Google Fonts download phase
    const liveHtmlAr = renderToString(
      React.createElement(BatchJobProgressCard, {
        isRtl: true,
        onCancel: () => {},
        job: {
          jobId: "batch-essential-live",
          kind: "install_essential_designer",
          scope: "system",
          status: "running",
          phase: "downloading",
          stepIndex: 2,
          stepTotal: 3,
          localReadyCount: 410,
          downloadedCount: 85,
          alreadyInstalledCount: 28,
          total: 33,
          processed: 14,
          succeeded: 14,
          skipped: 0,
          failed: 0,
          scheduledReboot: 0,
          percent: 42,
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
    expect(liveHtmlAr).toContain('data-testid="essential-job-steps"');
    expect(liveHtmlAr).toContain("1. فحص المكتبة المحلية");
    expect(liveHtmlAr).toContain("2. تنزيل من Google Fonts");
    expect(liveHtmlAr).toContain("3. التثبيت في ويندوز");
    expect(liveHtmlAr).toContain("IBM Plex Sans Arabic");
    expect(liveHtmlAr).toContain('data-testid="essential-source-counters"');
    expect(liveHtmlAr).toContain("من المكتبة المحلية:");
    expect(liveHtmlAr).toContain("من Google Fonts:");
    expect(liveHtmlAr).toContain("مثبت مسبقاً:");

    // 2. Post-install summary report with explicit failedFamilies warning list
    const doneHtmlAr = renderToString(
      React.createElement(BatchJobProgressCard, {
        isRtl: true,
        onDismiss: () => {},
        job: {
          jobId: "batch-essential-done",
          kind: "install_essential_designer",
          scope: "system",
          status: "completed",
          phase: "done",
          stepIndex: 3,
          stepTotal: 3,
          localReadyCount: 410,
          downloadedCount: 190,
          alreadyInstalledCount: 28,
          failedFamilies: [
            {
              family: "ExampleMissingFont",
              reason: "Download failed or no valid font files returned",
            },
          ],
          total: 600,
          processed: 600,
          succeeded: 598,
          skipped: 2,
          failed: 1,
          scheduledReboot: 0,
          percent: 100,
          fontsPerSec: 0,
          etaSeconds: 0,
          elapsedSeconds: 8.4,
          currentFont: "",
          elevated: true,
          cancelled: false,
          message: "Completed",
          startedAt: 1700000000,
          updatedAt: 1700000008,
        },
      }),
    );
    expect(doneHtmlAr).toContain('data-testid="batch-job-post-install-summary"');
    expect(doneHtmlAr).toContain("ثُبّت محلياً");
    expect(doneHtmlAr).toContain("نُزّل من Google Fonts");
    expect(doneHtmlAr).toContain("تم التثبيت بنجاح");
    expect(doneHtmlAr).toContain("تم تخطيه (مثبت مسبقاً)");
    expect(doneHtmlAr).toContain('data-testid="batch-job-failed-families"');
    expect(doneHtmlAr).toContain("ExampleMissingFont");
    expect(doneHtmlAr).toContain(
      "Download failed or no valid font files returned",
    );

    // 3. Restore & Manage modal includes Import Private .ZIP Pack button
    const modalHtmlAr = renderToString(
      React.createElement(WindowsFontsView, {
        isRtl: true,
        initialShowRestoreModal: true,
        initialRestoreModalView: "options",
      }),
    );
    expect(modalHtmlAr).toContain('data-testid="win-import-private-zip-btn"');
    expect(modalHtmlAr).toContain("استيراد حزمة ZIP خاصة");
  });
});
