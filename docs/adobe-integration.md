# Fontivo Adobe Creative Cloud Integration Guide

> **Real-Time Typographic Synchronization for Adobe Photoshop, Illustrator, and InDesign** 
> **Listening Port**: `127.0.0.1:27715` (HTTP & JSON-RPC 2.0 over loopback)
> **Activation Latency**: < 10 milliseconds
> **Supported Applications**: Photoshop CC, Illustrator CC, InDesign CC (window title monitor + manual inspector)

---

## 1. Introduction

Graphic designers frequently waste hours manually locating, downloading, and installing missing fonts whenever opening client PSD, AI, or InDesign files. Commercial tools like FontBase lock automatic Adobe CC font activation behind a **$3/month paid subscription**.

**Fontivo** provides **built-in, 100% free, permanent Adobe Creative Cloud synchronization** through a native, zero-latency background socket bridge and standalone design file inspector.

---

## 2. How the Real-Time Bridge Works

Fontivo runs an embedded HTTP / JSON-RPC 2.0 listener (`tiny_http`) on `127.0.0.1:27715` alongside a background Windows active-document monitor:

- **No CEP/UXP plugin is currently bundled** with the installer; instead, Fontivo polls open Photoshop, Illustrator, and InDesign window titles every 4 seconds (`EnumWindows` / `EnumChildWindows`).
- When a document filename is detected, Fontivo resolves its full path from standard user directories (`Fontivo\Downloads`, `Downloads`, `Desktop`, `Documents`, `Pictures`, `OneDrive`), Windows Recent shortcuts (`%APPDATA%\Microsoft\Windows\Recent\<doc>.lnk` — catching files on secondary drives and custom work folders), and a bounded subdirectory walk.
- Unresolved misses are cooled down for 15 seconds to avoid continuously re-scanning directories.
- Custom scripts or CEP panels can also query `http://127.0.0.1:27715` directly using HTTP REST or JSON-RPC 2.0.

---

## 3. Supported File Types & Design File Inspector

Fontivo includes a native **Design File Inspector** that parses project files directly—even if Adobe Creative Cloud is not installed on the machine!

### Supported Formats
- **`.psd` / `.psb`**: Adobe Photoshop Document & Large Document Format (extracts `FontSet` and Text Engine records).
- **`.ai`**: Adobe Illustrator Artwork (extracts PDF/XMP stream font dicts).
- **`.indd`**: Adobe InDesign Document (extracts InDesign XML Story typographic references).
- **`.pdf`**: Portable Document Format (extracts Embedded Font Objects and TrueType/Type1 references).

### 4-Tier Visual Status Badges

When inspecting any design file in Fontivo's **Adobe CC Bridge** tab, each detected font is classified into one of four real-time tiers:

| Tier Badge | Color | Status | 1-Click Action |
| :--- | :--- | :--- | :--- |
| **مثبت بالنظام (System Installed)** | Emerald Green | The font is already permanently installed in `C:\Windows\Fonts`. | Ready to use. |
| **متاح محلياً (Local Available)** | Cyan Blue | Found in Fontivo's 11,207 library or custom folders. | **1-Click Activate to RAM** |
| **متاح في Google Fonts (Cloud)** | Amber Orange | Available in Google Fonts cloud catalog (1,961+ families). | **1-Click Download & Activate** |
| **غير موجود (Missing)** | Muted Gray | Proprietary custom foundry typeface not in catalog. | Manual import option. |

---

## 4. Multi-Document Inspector in Action

In professional studio environments, designers often work with multiple files simultaneously (e.g. social media banners in Photoshop alongside vector logo files in Illustrator).

Fontivo automatically tracks all open design documents:

1. **Document Tabs**: Each active `.psd` or `.ai` file renders as a separate collapsible card with document name and total detected font count.
2. **In-Document Search**: Filter fonts inside a specific design file by family, weight, or script.
3. **Bulk Action ("تفعيل وتحميل كل خطوط التصميم في الرام")**: One click activates all matched fonts for the entire document into RAM in under 10ms.

---

## 5. Automation Protocol Specification (Port 27715)

External scripts or custom Adobe CEP panels communicate with Fontivo over **HTTP/1.1** (not raw newline-delimited TCP JSON — raw non-HTTP payloads return `HTTP/1.1 400 Bad Request`).

### HTTP Endpoints

- `GET /` — Health & FontBase-compatibility handshake (`{"status":"ok","app":"Fontivo",...,"fontBaseCompatible":true}`)
- `GET /status` — Returns `{"running":true,"activeFonts":N}`
- `POST /activate` — Activates a single font by `{"postscriptName":"...","family":"..."}`
- `POST /deactivate` — Deactivates a single font by `{"postscriptName":"...","family":"..."}`

### JSON-RPC 2.0 Batch Request (`POST /rpc` or `POST /jsonrpc`)

```json
{
  "jsonrpc": "2.0",
  "id": 1,
  "method": "queryMissingFonts",
  "params": {
    "fonts": [
      "DINNextLTArabic-Bold",
      "Tajawal-Black",
      "HelveticaNeue-CondensedBold"
    ]
  }
}
```

Supported JSON-RPC methods: `queryMissingFonts`, `activate` / `activateFont`, `deactivate` / `deactivateFont`, `status` / `ping`.

---

## 6. Adobe CEP Integration Script Example

To query Fontivo over HTTP/1.1 from an Adobe Photoshop or Illustrator ExtendScript / CEP panel:

```javascript
// ExtendScript snippet for querying Fontivo HTTP/JSON-RPC bridge
function requestFontivoActivation(fontPostScriptNames) {
  var payload = JSON.stringify({
    jsonrpc: "2.0",
    id: 1,
    method: "queryMissingFonts",
    params: { fonts: fontPostScriptNames }
  });

  var socket = new Socket();
  if (socket.open("127.0.0.1:27715")) {
    var req =
      "POST /rpc HTTP/1.1\r\n" +
      "Host: 127.0.0.1:27715\r\n" +
      "Content-Type: application/json\r\n" +
      "Content-Length: " + payload.length + "\r\n" +
      "Connection: close\r\n\r\n" +
      payload;
    socket.write(req);
    var response = socket.read(65536);
    socket.close();
    var parts = response.split("\r\n\r\n");
    return parts.length > 1 ? JSON.parse(parts[1]) : null;
  }
  return null;
}
```
