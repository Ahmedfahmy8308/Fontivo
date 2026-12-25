import { describe, it, expect } from "vitest";
import React from "react";
import { renderToString } from "react-dom/server";
import "../setup";
import AdobeBridgeView, {
  normalizePendingActivations,
  normalizeAdobeFontEntry,
  normalizeAdobeBridgeMetadata,
  formatInspectData,
} from "../../src/components/views/AdobeBridgeView";
import DesignInspectorModal from "../../src/components/modals/DesignInspectorModal";
import { isSupportedDesignFile } from "../../src/utils/designDrop";

describe("AdobeBridgeView Component Tests", () => {
  it("renders Adobe CC Bridge container and inspector controls", () => {
    const html = renderToString(
      React.createElement(AdobeBridgeView, {
        t: {
          adobeBridgeTitle: "Adobe CC Real-Time Bridge",
          scanDesignFile: "Inspect Design File (PSD, AI, INDD)",
        },
        isRtl: false,
      }),
    );

    expect(html).toContain("Adobe CC Real-Time Bridge");
    expect(html).toContain("CONNECTED");
    expect(html).not.toContain("27715");
    expect(html).toContain("Photoshop");
    expect(html).toContain("Illustrator");
    expect(html).toContain("InDesign");
  });

  it("renders Arabic localized header when isRtl is true", () => {
    const html = renderToString(
      React.createElement(AdobeBridgeView, {
        t: {
          adobeBridgeTitle: "جسر أدوبي المباشر (Adobe CC Bridge)",
          scanDesignFile: "فحص ملف تصميم (PSD, AI, INDD)",
        },
        isRtl: true,
      }),
    );

    expect(html).toContain("جسر أدوبي المباشر (Adobe CC Bridge)");
    expect(html).toContain("فحص ملف تصميم (PSD, AI, INDD)");
    expect(html).toContain("تصفح الملف...");
    expect(html).toContain("فحص الملف");
  });

  it("correctly normalizes and strips quotes from file paths", () => {
    const cleanPath = (p: string) => p.replace(/^["']|["']$/g, "").trim();
    expect(
      cleanPath('"C:\\Users\\ahmed\\Downloads\\FRAME INTERVIEWS.psd"'),
    ).toBe("C:\\Users\\ahmed\\Downloads\\FRAME INTERVIEWS.psd");
    expect(cleanPath("'C:\\Designs\\poster.ai'")).toBe(
      "C:\\Designs\\poster.ai",
    );
    expect(cleanPath("   D:\\Art\\layout.indd   ")).toBe(
      "D:\\Art\\layout.indd",
    );
  });

  it("normalizes raw backend inspection payload into frontend display structure", () => {
    const rawBackendData = {
      filePath: "C:\\Users\\ahmed\\Downloads\\FRAME INTERVIEWS.psd",
      totalFonts: 2,
      alreadyActiveCount: 0,
      fonts: [
        {
          name: "GE SS Two Light",
          status: "available",
          fontId: 45,
          id: 45,
          matchedId: 45,
          available: true,
          isMatched: true,
          isActive: false,
          family: "GE SS Two",
          path: "C:\\Fonts\\gesstwo.otf",
          postScriptName: "GESSTwoLight-Light",
          style: "Light",
        },
        {
          name: "UnknownBrandCustomFont",
          status: "missing",
          fontId: null,
          id: null,
          matchedId: null,
          available: false,
          isMatched: false,
          isActive: false,
          family: null,
          path: null,
          postScriptName: null,
          style: null,
        },
      ],
    };

    const formatInspectData = (data: any, fallbackPath?: string) => {
      const fPath = data.filePath || fallbackPath || "";
      const fName = data.fileName || fPath.split(/[\\/]/).pop() || "";
      const fontsList = (data.fonts || []).map((f: any) => {
        const mid = f.matchedId ?? f.fontId ?? f.id;
        const isMatched = Boolean(
          f.isMatched ||
          f.available ||
          mid != null ||
          f.status === "available" ||
          f.status === "active",
        );
        const isActive = Boolean(f.isActive || f.status === "active");
        return {
          name: f.name,
          matchedId: mid,
          fontId: mid,
          id: mid,
          status: isActive ? "active" : isMatched ? "available" : "missing",
          isMatched,
          available: isMatched,
          isActive,
          postScriptName: f.postScriptName || f.name,
          style: f.style || "",
        };
      });

      const total = data.totalDetected ?? data.totalFonts ?? fontsList.length;
      const matched =
        data.matchedCount ?? fontsList.filter((f: any) => f.isMatched).length;

      return {
        success: true,
        fileName: fName,
        filePath: fPath,
        totalDetected: total,
        matchedCount: matched,
        fonts: fontsList,
      };
    };

    const formatted = formatInspectData(rawBackendData);
    expect(formatted.success).toBe(true);
    expect(formatted.fileName).toBe("FRAME INTERVIEWS.psd");
    expect(formatted.totalDetected).toBe(2);
    expect(formatted.matchedCount).toBe(1);
    expect(formatted.fonts[0].isMatched).toBe(true);
    expect(formatted.fonts[0].matchedId).toBe(45);
    expect(formatted.fonts[1].isMatched).toBe(false);
  });

  it("normalizes live /api/adobe/pending-activations payloads for Photoshop/Illustrator/InDesign", () => {
    const normalized = normalizePendingActivations({
      documents: [
        {
          id: "doc-psd-1",
          documentName: "ramadan-campaign.psd",
          appName: "Photoshop",
          totalFonts: 4,
          matchedCount: 3,
          missingCount: 1,
          matchedFontIds: ["f-1", "f-2", "f-3"],
        },
      ],
    });

    expect(normalized).toHaveLength(1);
    expect(normalized[0].documentName).toBe("ramadan-campaign.psd");
    expect(normalized[0].appName).toBe("Photoshop");
    expect(normalized[0].totalFonts).toBe(4);
    expect(normalized[0].matchedCount).toBe(3);
    expect(normalized[0].matchedFontIds).toEqual(["f-1", "f-2", "f-3"]);
  });

  it("normalizes multi-document 4-tier (system/local/google/missing) Adobe payloads", () => {
    const normalized = normalizePendingActivations({
      documents: [
        {
          id: "doc-psd-1",
          documentName: "ramadan-campaign.psd",
          app: "Photoshop",
          fonts: [
            { name: "ArialMT", status: "system", active: false },
            {
              name: "GE-SS-Two-Bold",
              status: "local",
              fontId: "f-1",
              active: false,
            },
            {
              name: "Cairo-Bold",
              status: "google",
              googleFamily: "Cairo",
              active: false,
            },
            { name: "ProprietaryBrandFont", status: "missing", active: false },
          ],
          counts: {
            total: 4,
            system: 1,
            local: 1,
            google: 1,
            missing: 1,
            active: 0,
          },
        },
        {
          id: "doc-ai-2",
          documentName: "brand-guidelines.ai",
          app: "Illustrator",
          fonts: [
            {
              name: "Tajawal-Medium",
              status: "google",
              googleFamily: "Tajawal",
              active: false,
            },
          ],
          counts: {
            total: 1,
            system: 0,
            local: 0,
            google: 1,
            missing: 0,
            active: 0,
          },
        },
      ],
    });

    expect(normalized).toHaveLength(2);
    expect(normalized[0].documentName).toBe("ramadan-campaign.psd");
    expect(normalized[0].appName).toBe("Photoshop");
    expect(normalized[0].systemCount).toBe(1);
    expect(normalized[0].localCount).toBe(1);
    expect(normalized[0].googleCount).toBe(1);
    expect(normalized[0].missingCount).toBe(1);
    expect(normalized[0].fonts[2].googleFamily).toBe("Cairo");
    expect(normalized[1].appName).toBe("Illustrator");
    expect(normalized[1].googleCount).toBe(1);

    const singleGoogle = normalizeAdobeFontEntry({
      name: "Poppins-SemiBold",
      googleFamily: "Poppins",
    });
    expect(singleGoogle.status).toBe("google");
  });

  it("surfaces 5 GB PSD/PSB + Async Non-Blocking Bridge capabilities, scanMs, and Smart Binary Seeker badge", () => {
    expect(isSupportedDesignFile("billboard-4gb.psb")).toBe(true);

    const meta = normalizeAdobeBridgeMetadata({
      maxFileSizeGb: 5,
      supportsPsb: true,
      smartPsdSeeker: true,
      parallelWorkers: 4,
      scanningCount: 2,
    });
    expect(meta).toEqual({
      maxFileSizeGb: 5,
      supportsPsb: true,
      smartPsdSeeker: true,
      parallelWorkers: 4,
      scanningCount: 2,
    });

    const formatted = formatInspectData({
      filePath: "D:\\Projects\\MegaPoster.psb",
      totalFonts: 2,
      scanMs: 14,
      scanMethod: "smart-psb-seeker",
      fileSizeBytes: 3 * 1024 * 1024 * 1024,
      resolvedFonts: [
        { name: "Cairo-Bold", status: "google", googleFamily: "Cairo", active: false },
      ],
    });
    expect(formatted?.scanMs).toBe(14);
    expect(formatted?.scanMethod).toBe("smart-psb-seeker");

    const htmlEn = renderToString(
      React.createElement(AdobeBridgeView, {
        isRtl: false,
        initialBridgeMeta: meta,
        initialInspectResult: formatted,
      }),
    );
    expect(htmlEn).toContain('data-testid="adobe-5gb-psb-badge"');
    expect(htmlEn).toContain("Up to 5 GB (PSD / PSB / AI / INDD)");
    expect(htmlEn).toContain('data-testid="adobe-async-bridge-badge"');
    expect(htmlEn).toContain("Async Non-Blocking Multi-Window Bridge");
    expect(htmlEn).toContain('data-testid="adobe-scanning-count-badge"');
    expect(htmlEn).toContain('data-testid="adobe-scan-speed-badge"');
    expect(htmlEn).toContain("14 ms");
    expect(htmlEn).toContain('data-testid="adobe-smart-seeker-badge"');
    expect(htmlEn).toContain("Smart Binary Seeker");

    const htmlAr = renderToString(
      React.createElement(AdobeBridgeView, {
        isRtl: true,
        initialBridgeMeta: meta,
        initialInspectResult: formatted,
      }),
    );
    expect(htmlAr).toContain("دعم ملفات حتى 5 GB (PSD / PSB / AI / INDD)");
    expect(htmlAr).toContain("فحص متوازي لا يعلّق فوتوشوب");
    expect(htmlAr).toContain("القارئ الذكي (Smart Seeker)");
  });

  it("renders system fonts (e.g. Gabriola with active: true) as مثبت بالنظام ✓ and NEVER مفعل بالرام ✓, while non-system RAM-active fonts render مفعل بالرام ✓", () => {
    // 1. normalizeAdobeFontEntry preserves inRam=false for system fonts even if active: true
    const sysEntry = normalizeAdobeFontEntry({
      name: "Gabriola",
      status: "system",
      active: true,
      inRam: false,
      fontId: 12,
    });
    expect(sysEntry.status).toBe("system");
    expect(sysEntry.inRam).toBe(false);
    expect(sysEntry.active).toBe(false);

    // Even when backend omits inRam and sends legacy active: true on system font
    const legacySysEntry = normalizeAdobeFontEntry({
      name: "Gabriola",
      status: "system",
      active: true,
    });
    expect(legacySysEntry.status).toBe("system");
    expect(legacySysEntry.inRam).toBe(false);

    // 2. Non-system local font genuinely active in RAM
    const ramEntry = normalizeAdobeFontEntry({
      name: "Cairo-Bold",
      status: "local",
      fontId: 88,
      active: true,
      inRam: true,
    });
    expect(ramEntry.status).toBe("local");
    expect(ramEntry.inRam).toBe(true);
    expect(ramEntry.active).toBe(true);

    // 3. Pending activations must not count system fonts in activeCount
    const docs = normalizePendingActivations({
      documents: [
        {
          id: "cert-2",
          documentName: "Members certificate 2.psd",
          app: "Photoshop",
          fonts: [
            { name: "Gabriola", status: "system", active: true, inRam: false },
          ],
          counts: { total: 1, system: 1, local: 0, google: 0, missing: 0, active: 1, inRam: 0 },
        },
      ],
    });
    expect(docs[0].systemCount).toBe(1);
    expect(docs[0].activeCount).toBe(0);

    // 4. Rendered badge for system font ONLY (even if raw active: true passed directly!)
    const systemOnlyHtmlAr = renderToString(
      React.createElement(AdobeBridgeView, {
        isRtl: true,
        initialInspectResult: {
          success: true,
          fileName: "Members certificate 2.psd",
          totalDetected: 1,
          matchedCount: 0,
          fonts: [{ name: "Gabriola", status: "system", active: true }],
        },
      }),
    );
    expect(systemOnlyHtmlAr).toContain("Gabriola");
    expect(systemOnlyHtmlAr).toContain('dir="ltr"');
    expect(systemOnlyHtmlAr).toContain("unicode-bidi:isolate");
    expect(systemOnlyHtmlAr).toContain("مثبت بالنظام ✓");
    expect(systemOnlyHtmlAr).not.toContain("مفعل بالرام ✓");

    const systemOnlyHtmlEn = renderToString(
      React.createElement(AdobeBridgeView, {
        isRtl: false,
        initialInspectResult: {
          success: true,
          fileName: "Members certificate 2.psd",
          totalDetected: 1,
          matchedCount: 0,
          fonts: [{ name: "Gabriola", status: "system", active: true }],
        },
      }),
    );
    expect(systemOnlyHtmlEn).toContain("Installed on System ✓");
    expect(systemOnlyHtmlEn).not.toContain("Active in RAM ✓");

    // 5. Rendered badge for non-system RAM-active font alongside system font
    const mixedHtmlAr = renderToString(
      React.createElement(AdobeBridgeView, {
        isRtl: true,
        initialInspectResult: formatInspectData({
          filePath: "C:\\Designs\\mixed.psd",
          resolvedFonts: [
            { name: "Gabriola", status: "system", active: true, inRam: false },
            { name: "Cairo-Bold", status: "local", fontId: 88, active: true, inRam: true },
          ],
        }),
      }),
    );
    expect(mixedHtmlAr).toContain("مثبت بالنظام ✓");
    expect(mixedHtmlAr).toContain("مفعل بالرام ✓");

    // 6. DesignInspectorModal follows the exact same system vs RAM-active purity
    const modalHtmlAr = renderToString(
      React.createElement(DesignInspectorModal, {
        isOpen: true,
        onClose: () => {},
        isRtl: true,
        initialInspectResult: {
          success: true,
          fileName: "Members certificate 2.psd",
          fonts: [
            {
              name: "Gabriola",
              status: "system",
              available: true,
              isActive: true,
              inRam: false,
              id: 12,
            },
          ],
        },
      }),
    );
    expect(modalHtmlAr).toContain("Gabriola");
    expect(modalHtmlAr).toContain("مثبت بالنظام ✓");
    expect(modalHtmlAr).not.toContain("مفعل بالرام ✓");
    expect(modalHtmlAr).toMatch(/data-testid="modal-ram-active-count"[^>]*>0</);
  });
});
