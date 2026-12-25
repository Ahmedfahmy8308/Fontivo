use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::io::{Cursor, Read, Seek, SeekFrom};
use std::path::Path;
use std::time::Instant;

/// Maximum design file size scanned by Fontivo (5 GB).
pub const MAX_SCAN_BYTES: u64 = 5 * 1024 * 1024 * 1024;

/// Maximum payload size read for any single PSD/PSB tagged text/metadata block (32 MB).
const MAX_PSD_BLOCK_READ_BYTES: u64 = 32 * 1024 * 1024;

/// Below this threshold (64 MB), if the smart binary PSD/PSB seeker finds 0 fonts,
/// fall back to the full scanner to handle minimal/non-standard fixtures.
/// At or above 64 MB, a structurally valid 0-font PSD/PSB returns immediately without
/// reading gigabytes of raster pixels.
const SMART_EMPTY_FALLBACK_MAX_BYTES: u64 = 64 * 1024 * 1024;

/// Fast in-memory single-pass read limit for non-PSD/PSB files (32 MB).
const IN_MEMORY_SCAN_THRESHOLD_BYTES: u64 = 32 * 1024 * 1024;

/// Maximum recursion depth for nested `Lr16` / `Lr32` / `Layr` blocks inside PSB/PSD.
const MAX_LAYER_INFO_RECURSION_DEPTH: usize = 4;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DesignFontItem {
    pub name: String,
    pub status: String, // "active", "available", "google", "missing"
    pub font_id: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub matched_id: Option<usize>,
    pub available: bool,
    pub is_matched: bool,
    pub is_active: bool,
    pub family: Option<String>,
    pub path: Option<String>,
    pub post_script_name: Option<String>,
    pub style: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DesignInspectionResult {
    pub success: bool,
    pub file_path: String,
    pub file_name: String,
    pub total_fonts: usize,
    pub total_detected: usize,
    pub matched_count: usize,
    pub already_active_count: usize,
    pub available_ids: Vec<usize>,
    pub available_fonts: Vec<DesignFontItem>,
    pub missing_fonts: Vec<DesignFontItem>,
    pub fonts: Vec<DesignFontItem>,
    #[serde(default)]
    pub scan_ms: u64,
    #[serde(default)]
    pub scan_method: String,
    #[serde(default)]
    pub file_size_bytes: u64,
}

/// Telemetry & result bundle returned by `AdobeScanner::extract_font_names_with_meta`.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ScanMetadata {
    pub fonts: Vec<String>,
    pub scan_method: &'static str,
    pub scan_ms: u64,
    pub file_size_bytes: u64,
}

impl ScanMetadata {
    /// Converts into `(fonts, scan_method, scan_ms, file_size_bytes)`.
    pub fn into_tuple(self) -> (Vec<String>, &'static str, u64, u64) {
        (
            self.fonts,
            self.scan_method,
            self.scan_ms,
            self.file_size_bytes,
        )
    }
}

pub struct AdobeScanner;

impl AdobeScanner {
    /// Extracts font names from PSD, PSB, AI, INDD, PDF, EPS, SVG files (up to 5 GB).
    ///
    /// For PSD (v1) and PSB (v2) files, uses the O(1)-pixel-skipping smart binary section
    /// seeker (`extract_psd_psb_fonts_smart`) so multi-gigabyte design files scan in
    /// milliseconds without reading raster pixel data or contending with Photoshop I/O.
    /// Falls back safely to streaming overlapping 8 MB chunks (up to 5 GB) for corrupted
    /// headers, small 0-font fixtures, or non-PSD formats (AI, INDD, PDF, EPS, SVG).
    pub fn extract_font_names(path: &Path) -> Result<Vec<String>, String> {
        Self::extract_font_names_with_meta(path).map(|meta| meta.fonts)
    }

    /// Extracts font names along with scan method, latency (ms), and file size metadata.
    pub fn extract_font_names_with_meta(path: &Path) -> Result<ScanMetadata, String> {
        let start = Instant::now();
        let mut file = fs::File::open(path).map_err(|e| format!("Failed to open file: {}", e))?;
        let file_len = file.metadata().map(|m| m.len()).unwrap_or(0);

        if file_len == 0 {
            return Ok(ScanMetadata {
                fonts: Vec::new(),
                scan_method: "empty",
                scan_ms: start.elapsed().as_millis() as u64,
                file_size_bytes: 0,
            });
        }

        // Fast-path: smart binary section seeker for PSD (version 1) and PSB (version 2)
        if file_len >= 26 {
            let mut magic = [0u8; 6];
            if file.read_exact(&mut magic).is_ok()
                && &magic[0..4] == b"8BPS"
                && matches!(u16::from_be_bytes([magic[4], magic[5]]), 1 | 2)
            {
                let _ = file.seek(SeekFrom::Start(0));
                if let Ok((fonts, is_psb)) =
                    Self::extract_psd_psb_fonts_smart_from_reader(&mut file, file_len)
                {
                    if !fonts.is_empty() || file_len >= SMART_EMPTY_FALLBACK_MAX_BYTES {
                        return Ok(ScanMetadata {
                            fonts,
                            scan_method: if is_psb {
                                "smart-psb-seeker"
                            } else {
                                "smart-psd-seeker"
                            },
                            scan_ms: start.elapsed().as_millis() as u64,
                            file_size_bytes: file_len,
                        });
                    }
                }
            }
            let _ = file.seek(SeekFrom::Start(0));
        }

        // Small files (<= 32 MB): fast single-pass in-memory scan
        if file_len <= IN_MEMORY_SCAN_THRESHOLD_BYTES {
            let mut bytes = Vec::with_capacity(file_len as usize);
            file.read_to_end(&mut bytes)
                .map_err(|e| format!("Failed to read file: {}", e))?;
            return Ok(ScanMetadata {
                fonts: Self::extract_font_names_from_bytes(&bytes),
                scan_method: "in-memory",
                scan_ms: start.elapsed().as_millis() as u64,
                file_size_bytes: file_len,
            });
        }

        // Large files (> 32 MB, up to 5 GB): stream in 8 MB chunks with 128 KB overlap
        let fonts = Self::extract_streaming_chunks(&mut file)?;
        Ok(ScanMetadata {
            fonts,
            scan_method: "streaming-chunk",
            scan_ms: start.elapsed().as_millis() as u64,
            file_size_bytes: file_len,
        })
    }

    /// Streams a file in 8 MB overlapping chunks (128 KB overlap) up to `MAX_SCAN_BYTES` (5 GB).
    fn extract_streaming_chunks<R: Read>(reader: &mut R) -> Result<Vec<String>, String> {
        const CHUNK_SIZE: usize = 8 * 1024 * 1024;
        const OVERLAP: usize = 128 * 1024;

        let mut found_names = HashSet::new();
        let mut buf = vec![0u8; CHUNK_SIZE + OVERLAP];
        let mut carry = 0usize;
        let mut total_read: u64 = 0;

        while total_read < MAX_SCAN_BYTES {
            let remaining = (MAX_SCAN_BYTES - total_read) as usize;
            let to_read = CHUNK_SIZE.min(remaining);
            if to_read == 0 {
                break;
            }
            let n = reader
                .read(&mut buf[carry..carry + to_read])
                .map_err(|e| format!("Failed to read file chunk: {}", e))?;
            if n == 0 {
                break;
            }
            total_read += n as u64;
            let valid_len = carry + n;
            let slice = &buf[..valid_len];

            Self::scan_xmp_metadata(slice, &mut found_names);
            Self::scan_font_set_bytes(slice, &mut found_names);
            Self::scan_pdf_font_dicts(slice, &mut found_names);

            if valid_len > OVERLAP {
                buf.copy_within(valid_len - OVERLAP..valid_len, 0);
                carry = OVERLAP;
            } else {
                carry = valid_len;
            }
        }

        Ok(Self::finalize_found_names(found_names))
    }

    /// Smart Binary PSD (v1) / PSB (v2) Section Seeker.
    ///
    /// Navigates the `8BPS` binary container via `Seek` so gigabytes of raster pixel data
    /// (Color Mode tables, non-XMP Image Resources, Layer Channel Image Data, and the final
    /// Composite Image Data section) are skipped in O(1) without reading them from disk.
    /// Reads ONLY:
    /// - Image Resource `1060` (`0x0424` — XMP metadata)
    /// - Per-layer & global Additional Layer Information text/type blocks
    ///   (`TySh`, `tySh`, `Txt2`, `SoLd`, `PlLd`, and nested `Lr16`/`Lr32`/`Layr`)
    pub fn extract_psd_psb_fonts_smart(path: &Path) -> Result<Vec<String>, String> {
        let mut file = fs::File::open(path).map_err(|e| format!("Failed to open file: {}", e))?;
        let file_len = file.metadata().map(|m| m.len()).unwrap_or(0);
        let (fonts, _is_psb) = Self::extract_psd_psb_fonts_smart_from_reader(&mut file, file_len)?;
        Ok(fonts)
    }

    /// Core generic `Read + Seek` PSD/PSB binary section parser.
    /// Returns `(extracted_fonts, is_psb)` on success.
    pub fn extract_psd_psb_fonts_smart_from_reader<R: Read + Seek>(
        reader: &mut R,
        file_len: u64,
    ) -> Result<(Vec<String>, bool), String> {
        if file_len < 26 {
            return Err("File is smaller than 26-byte 8BPS header".to_string());
        }

        reader
            .seek(SeekFrom::Start(0))
            .map_err(|e| format!("Seek failed: {}", e))?;

        let mut header = [0u8; 26];
        reader
            .read_exact(&mut header)
            .map_err(|e| format!("Failed to read 8BPS header: {}", e))?;

        if &header[0..4] != b"8BPS" {
            return Err("Missing 8BPS signature".to_string());
        }

        let version = u16::from_be_bytes([header[4], header[5]]);
        let is_psb = match version {
            1 => false,
            2 => true,
            other => return Err(format!("Unsupported 8BPS version: {}", other)),
        };

        let mut found = HashSet::new();
        let mut pos: u64 = 26;

        // -----------------------------------------------------------------
        // Section 2: Color Mode Data (4-byte length in both PSD & PSB) — SKIP
        // -----------------------------------------------------------------
        if pos + 4 > file_len {
            return Err("Truncated Color Mode Data length".to_string());
        }
        let color_mode_len = Self::read_u32_be(reader)? as u64;
        pos = pos
            .checked_add(4)
            .and_then(|p| p.checked_add(color_mode_len))
            .ok_or_else(|| "Color Mode Data length overflow".to_string())?;
        if pos > file_len {
            return Err("Color Mode Data section exceeds file bounds".to_string());
        }
        reader
            .seek(SeekFrom::Start(pos))
            .map_err(|e| format!("Seek past Color Mode Data failed: {}", e))?;

        // -----------------------------------------------------------------
        // Section 3: Image Resources (4-byte length in both PSD & PSB)
        // Read ONLY XMP metadata block (resource_id == 1060 / 0x0424); seek past all others.
        // -----------------------------------------------------------------
        if pos + 4 > file_len {
            return Err("Truncated Image Resources length".to_string());
        }
        let resources_len = Self::read_u32_be(reader)? as u64;
        pos += 4;
        let resources_end = pos
            .checked_add(resources_len)
            .ok_or_else(|| "Image Resources length overflow".to_string())?;
        if resources_end > file_len {
            return Err("Image Resources section exceeds file bounds".to_string());
        }

        while pos + 12 <= resources_end {
            let mut sig = [0u8; 4];
            if reader.read_exact(&mut sig).is_err() {
                break;
            }
            if &sig != b"8BIM"
                && &sig != b"MeSa"
                && &sig != b"AgHg"
                && &sig != b"DCSR"
                && &sig != b"PHUT"
            {
                break;
            }

            let resource_id = match Self::read_u16_be(reader) {
                Ok(id) => id,
                Err(_) => break,
            };
            let name_len = match Self::read_u8(reader) {
                Ok(n) => n as u64,
                Err(_) => break,
            };
            // Pascal string padded to even total length (including the 1-byte length prefix):
            // total = (1 + name_len) rounded up to even => bytes after length byte = name_len | 1
            let name_skip = name_len | 1;
            let size_pos = match pos.checked_add(7).and_then(|p| p.checked_add(name_skip)) {
                Some(p) if p + 4 <= resources_end => p,
                _ => break,
            };

            if reader.seek(SeekFrom::Start(size_pos)).is_err() {
                break;
            }
            let data_size = match Self::read_u32_be(reader) {
                Ok(sz) => sz as u64,
                Err(_) => break,
            };
            let data_start = size_pos + 4;
            if data_start
                .checked_add(data_size)
                .is_none_or(|end| end > resources_end)
            {
                break;
            }

            if resource_id == 1060 {
                // 0x0424: XMP metadata packet
                let to_read = data_size.min(MAX_PSD_BLOCK_READ_BYTES) as usize;
                let mut xmp_buf = vec![0u8; to_read];
                if reader.read_exact(&mut xmp_buf).is_ok() {
                    Self::scan_xmp_metadata(&xmp_buf, &mut found);
                }
            }

            let padded_data_size = (data_size.saturating_add(1)) & !1;
            let next_pos = data_start
                .saturating_add(padded_data_size)
                .min(resources_end);
            if next_pos <= pos {
                break;
            }
            pos = next_pos;
            if reader.seek(SeekFrom::Start(pos)).is_err() {
                break;
            }
        }

        // Guarantee exact alignment at start of Layer & Mask Information
        pos = resources_end;
        reader
            .seek(SeekFrom::Start(pos))
            .map_err(|e| format!("Seek to Layer & Mask Info failed: {}", e))?;

        // -----------------------------------------------------------------
        // Section 4: Layer & Mask Information (4-byte PSD / 8-byte PSB)
        // -----------------------------------------------------------------
        if pos >= file_len {
            return Ok((Self::finalize_found_names(found), is_psb));
        }

        let len_field_size: u64 = if is_psb { 8 } else { 4 };
        if pos + len_field_size > file_len {
            return Err("Truncated Layer & Mask Info length".to_string());
        }
        let lmi_len = Self::read_len(reader, is_psb)?;
        pos += len_field_size;

        if lmi_len == 0 {
            // Valid file with no layers; skip Section 5 (Composite Image Data) completely!
            return Ok((Self::finalize_found_names(found), is_psb));
        }

        let lmi_end = pos
            .checked_add(lmi_len)
            .ok_or_else(|| "Layer & Mask Info length overflow".to_string())?;
        if lmi_end > file_len {
            return Err("Layer & Mask Info exceeds file bounds".to_string());
        }

        // 4.1 Layer Info sub-section
        if pos + len_field_size <= lmi_end {
            let layer_info_len = Self::read_len(reader, is_psb)?;
            pos += len_field_size;
            let layer_info_end = pos
                .checked_add(layer_info_len)
                .ok_or_else(|| "Layer Info length overflow".to_string())?;
            if layer_info_end > lmi_end {
                return Err("Layer Info exceeds Layer & Mask Info bounds".to_string());
            }

            if layer_info_len > 0 {
                Self::parse_layer_info_body(reader, pos, layer_info_end, is_psb, 0, &mut found)?;
            }

            // Per spec, Layer Info is padded to an even byte boundary
            pos = layer_info_end;
            if (layer_info_len & 1) == 1 && pos < lmi_end {
                pos += 1;
            }
            reader
                .seek(SeekFrom::Start(pos))
                .map_err(|e| format!("Seek past Layer Info failed: {}", e))?;
        }

        // 4.2 Global Layer Mask Info (4-byte length in both PSD & PSB) — SKIP
        if pos + 4 <= lmi_end {
            let global_mask_len = Self::read_u32_be(reader)? as u64;
            pos += 4;
            if let Some(after_mask) = pos.checked_add(global_mask_len) {
                if after_mask <= lmi_end {
                    pos = after_mask;
                    if reader.seek(SeekFrom::Start(pos)).is_ok() && pos + 12 <= lmi_end {
                        // 4.3 Global Additional Layer Information (Txt2, Lr16, Lr32, SoLd, etc.)
                        Self::parse_additional_layer_info(
                            reader, pos, lmi_end, is_psb, false, 0, &mut found,
                        );
                    }
                }
            }
        }

        // Section 5 (Full-Composite Image Data) is intentionally NEVER read!
        Ok((Self::finalize_found_names(found), is_psb))
    }

    /// Parses a Layer Info body (`layer_count`, all Layer Records, then O(1) seek past Channel Image Data).
    fn parse_layer_info_body<R: Read + Seek>(
        reader: &mut R,
        body_start: u64,
        body_end: u64,
        is_psb: bool,
        depth: usize,
        found: &mut HashSet<String>,
    ) -> Result<(), String> {
        if depth > MAX_LAYER_INFO_RECURSION_DEPTH || body_start + 2 > body_end {
            return Ok(());
        }

        reader
            .seek(SeekFrom::Start(body_start))
            .map_err(|e| format!("Seek to Layer Info body failed: {}", e))?;

        let raw_count = Self::read_i16_be(reader)?;
        let layer_count = raw_count.unsigned_abs() as usize;
        let mut pos = body_start + 2;
        let channel_entry_size: u64 = if is_psb { 10 } else { 6 }; // 2-byte ID + 4/8-byte len
        let mut total_channel_bytes: u64 = 0;

        for _ in 0..layer_count {
            // 16 bytes bounds (top/left/bottom/right) + 2 bytes channel count
            if pos + 18 > body_end {
                return Err("Truncated layer record header".to_string());
            }
            reader
                .seek(SeekFrom::Start(pos + 16))
                .map_err(|e| format!("Seek past layer bounds failed: {}", e))?;
            let num_channels = Self::read_u16_be(reader)? as u64;
            pos += 18;

            let channels_table_bytes = num_channels
                .checked_mul(channel_entry_size)
                .ok_or_else(|| "Channel count overflow".to_string())?;
            if pos
                .checked_add(channels_table_bytes)
                .is_none_or(|end| end > body_end)
            {
                return Err("Layer channel table exceeds Layer Info bounds".to_string());
            }

            // Accumulate channel byte lengths so we can seek past all raster pixels in O(1)
            for _ in 0..num_channels {
                let _channel_id = Self::read_i16_be(reader)?;
                let ch_len = Self::read_len(reader, is_psb)?;
                total_channel_bytes = total_channel_bytes.saturating_add(ch_len);
            }
            pos += channels_table_bytes;

            // Blend mode signature (4) + key (4) + opacity/clipping/flags/filler (4) + extra_len (4) = 16 bytes
            if pos + 16 > body_end {
                return Err("Truncated layer blend/extra header".to_string());
            }
            let mut blend_header = [0u8; 16];
            reader
                .read_exact(&mut blend_header)
                .map_err(|e| format!("Failed reading layer blend header: {}", e))?;
            if &blend_header[0..4] != b"8BIM" {
                return Err("Invalid layer blend mode signature".to_string());
            }
            let extra_len = u32::from_be_bytes([
                blend_header[12],
                blend_header[13],
                blend_header[14],
                blend_header[15],
            ]) as u64;
            pos += 16;

            let extra_end = pos
                .checked_add(extra_len)
                .ok_or_else(|| "Layer extra data overflow".to_string())?;
            if extra_end > body_end {
                return Err("Layer extra data exceeds Layer Info bounds".to_string());
            }

            // Parse Layer Extra Data: mask data -> blending ranges -> layer name -> Additional Layer Info
            let mut extra_pos = pos;
            let mut extra_valid = true;

            // 1. Layer Mask / Adjustment Layer Data (4-byte len)
            if extra_pos + 4 <= extra_end {
                if let Ok(mask_len) = Self::read_u32_be(reader) {
                    if let Some(next) = extra_pos.checked_add(4 + mask_len as u64) {
                        if next <= extra_end && reader.seek(SeekFrom::Start(next)).is_ok() {
                            extra_pos = next;
                        } else {
                            extra_valid = false;
                        }
                    } else {
                        extra_valid = false;
                    }
                } else {
                    extra_valid = false;
                }
            } else {
                extra_valid = false;
            }

            // 2. Layer Blending Ranges Data (4-byte len)
            if extra_valid && extra_pos + 4 <= extra_end {
                if let Ok(ranges_len) = Self::read_u32_be(reader) {
                    if let Some(next) = extra_pos.checked_add(4 + ranges_len as u64) {
                        if next <= extra_end && reader.seek(SeekFrom::Start(next)).is_ok() {
                            extra_pos = next;
                        } else {
                            extra_valid = false;
                        }
                    } else {
                        extra_valid = false;
                    }
                } else {
                    extra_valid = false;
                }
            } else {
                extra_valid = false;
            }

            // 3. Layer Name (Pascal string padded to a multiple of 4 bytes)
            if extra_valid && extra_pos < extra_end {
                if let Ok(name_len) = Self::read_u8(reader) {
                    let padded_name_len = ((1u64 + name_len as u64) + 3) & !3;
                    if let Some(next) = extra_pos.checked_add(padded_name_len) {
                        if next <= extra_end && reader.seek(SeekFrom::Start(next)).is_ok() {
                            extra_pos = next;
                        } else {
                            extra_valid = false;
                        }
                    } else {
                        extra_valid = false;
                    }
                } else {
                    extra_valid = false;
                }
            } else {
                extra_valid = false;
            }

            // 4. Layer Additional Layer Information (TySh, tySh, Txt2, SoLd, PlLd, etc.)
            if extra_valid && extra_pos + 12 <= extra_end {
                Self::parse_additional_layer_info(
                    reader, extra_pos, extra_end, is_psb, true, depth, found,
                );
            }

            // Jump to end of this Layer Record's Extra Data
            pos = extra_end;
            reader
                .seek(SeekFrom::Start(pos))
                .map_err(|e| format!("Seek to next layer record failed: {}", e))?;
        }

        // O(1) SEEK DIRECTLY PAST ALL CHANNEL IMAGE DATA (skipping gigabytes of pixels!)
        let _expected_pixel_end = pos.saturating_add(total_channel_bytes);
        reader
            .seek(SeekFrom::Start(body_end))
            .map_err(|e| format!("Seek past Channel Image Data failed: {}", e))?;
        Ok(())
    }

    /// Returns true if a PSB tagged block key always uses an 8-byte (`u64`) length field
    /// according to the Adobe Photoshop Large Document Format specification.
    fn is_psb_strict_64bit_key(key: &[u8; 4]) -> bool {
        matches!(
            key,
            b"LMsk"
                | b"Lr16"
                | b"Lr32"
                | b"Layr"
                | b"Mt16"
                | b"Mt32"
                | b"Mtrn"
                | b"Alph"
                | b"FMsk"
                | b"lnk2"
                | b"FEid"
                | b"FXid"
                | b"PxSD"
        )
    }

    /// Returns true for PSB keys that vary between 4-byte and 8-byte lengths across
    /// Photoshop versions / writers (`Txt2`, `lnk3`, `lnkE`, `cinf`, `extn`).
    fn is_psb_ambiguous_64bit_key(key: &[u8; 4]) -> bool {
        matches!(key, b"Txt2" | b"lnk3" | b"lnkE" | b"cinf" | b"extn")
    }

    /// Parses a sequence of `8BIM` / `8B64` Additional Layer Information tagged blocks.
    fn parse_additional_layer_info<R: Read + Seek>(
        reader: &mut R,
        start_pos: u64,
        end_pos: u64,
        is_psb: bool,
        in_layer_extra: bool,
        depth: usize,
        found: &mut HashSet<String>,
    ) {
        if depth > MAX_LAYER_INFO_RECURSION_DEPTH || start_pos + 12 > end_pos {
            return;
        }

        let mut pos = start_pos;
        if reader.seek(SeekFrom::Start(pos)).is_err() {
            return;
        }

        while pos + 12 <= end_pos {
            if reader.seek(SeekFrom::Start(pos)).is_err() {
                break;
            }
            let mut tag_hdr = [0u8; 8];
            if reader.read_exact(&mut tag_hdr).is_err() {
                break;
            }

            let sig = &tag_hdr[0..4];
            if sig != b"8BIM" && sig != b"8B64" {
                // Handle occasional 2-byte zero alignment padding before a tagged block
                if tag_hdr[0] == 0 && tag_hdr[1] == 0 && pos + 14 <= end_pos {
                    let probe = pos + 2;
                    if reader.seek(SeekFrom::Start(probe)).is_ok() {
                        let mut probe_sig = [0u8; 4];
                        if reader.read_exact(&mut probe_sig).is_ok()
                            && (&probe_sig == b"8BIM" || &probe_sig == b"8B64")
                        {
                            pos = probe;
                            continue;
                        }
                    }
                }
                break;
            }

            let key: [u8; 4] = [tag_hdr[4], tag_hdr[5], tag_hdr[6], tag_hdr[7]];
            let len_pos = pos + 8;

            // Determine 4-byte vs 8-byte block length
            let (data_start, data_len) = if !is_psb {
                let Ok(len4) = Self::read_u32_be(reader) else {
                    break;
                };
                (len_pos + 4, len4 as u64)
            } else if Self::is_psb_strict_64bit_key(&key) {
                if len_pos + 8 > end_pos {
                    break;
                }
                let Ok(len8) = Self::read_u64_be(reader) else {
                    break;
                };
                (len_pos + 8, len8)
            } else if Self::is_psb_ambiguous_64bit_key(&key) {
                if len_pos + 8 <= end_pos {
                    let mut len_bytes = [0u8; 8];
                    if reader.read_exact(&mut len_bytes).is_err() {
                        break;
                    }
                    let len4 = u32::from_be_bytes([
                        len_bytes[0],
                        len_bytes[1],
                        len_bytes[2],
                        len_bytes[3],
                    ]) as u64;
                    let len8 = u64::from_be_bytes(len_bytes);
                    // In PSB, a <4GB block with an 8-byte length has upper 4 bytes == 0 (len4 == 0)
                    if len4 == 0 && len8 > 0 && len_pos + 8 + len8 <= end_pos {
                        (len_pos + 8, len8)
                    } else if len4 == 0 && len8 == 0 {
                        // Empty block: check whether next 8BIM starts at +8 or +4
                        let mut peek = [0u8; 4];
                        let has_sig_at_8 = len_pos + 12 <= end_pos
                            && reader.seek(SeekFrom::Start(len_pos + 8)).is_ok()
                            && reader.read_exact(&mut peek).is_ok()
                            && (&peek == b"8BIM" || &peek == b"8B64");
                        if has_sig_at_8 {
                            (len_pos + 8, 0)
                        } else {
                            (len_pos + 4, 0)
                        }
                    } else {
                        (len_pos + 4, len4)
                    }
                } else {
                    let Ok(len4) = Self::read_u32_be(reader) else {
                        break;
                    };
                    (len_pos + 4, len4 as u64)
                }
            } else {
                let Ok(len4) = Self::read_u32_be(reader) else {
                    break;
                };
                (len_pos + 4, len4 as u64)
            };

            let Some(raw_end) = data_start.checked_add(data_len) else {
                break;
            };
            if raw_end > end_pos {
                break;
            }

            // Read ONLY text/type metadata blocks (and recurse into 16/32-bit layer containers);
            // seek straight past all pixel/mask/effect blocks!
            match &key {
                b"TySh" | b"tySh" | b"Txt2" | b"SoLd" | b"PlLd" => {
                    let to_read = data_len.min(MAX_PSD_BLOCK_READ_BYTES) as usize;
                    if to_read > 0 && reader.seek(SeekFrom::Start(data_start)).is_ok() {
                        let mut block_buf = vec![0u8; to_read];
                        if reader.read_exact(&mut block_buf).is_ok() {
                            Self::scan_font_set_bytes(&block_buf, found);
                            Self::scan_xmp_metadata(&block_buf, found);
                            Self::scan_pdf_font_dicts(&block_buf, found);
                        }
                    }
                }
                b"Lr16" | b"Lr32" | b"Layr" => {
                    let _ = Self::parse_layer_info_body(
                        reader,
                        data_start,
                        raw_end,
                        is_psb,
                        depth + 1,
                        found,
                    );
                }
                _ => {
                    // Intentionally skip pixel/mask/filter/linked raster payloads in O(1)
                }
            }

            // Advance to next tagged block with resilient 2-byte vs 4-byte alignment handling
            let aligned_2 = data_start.saturating_add((data_len.saturating_add(1)) & !1);
            let aligned_4 = data_start.saturating_add((data_len.saturating_add(3)) & !3);
            let candidates = if in_layer_extra {
                [aligned_2, aligned_4, raw_end]
            } else {
                [aligned_4, aligned_2, raw_end]
            };

            let mut chosen_next = None;
            for cand in candidates {
                if cand > end_pos || cand <= pos {
                    continue;
                }
                if cand + 4 > end_pos {
                    chosen_next = Some(cand);
                    break;
                }
                if reader.seek(SeekFrom::Start(cand)).is_ok() {
                    let mut next_sig = [0u8; 4];
                    if reader.read_exact(&mut next_sig).is_ok()
                        && (&next_sig == b"8BIM" || &next_sig == b"8B64")
                    {
                        chosen_next = Some(cand);
                        break;
                    }
                }
            }

            let next_pos = chosen_next.unwrap_or_else(|| {
                candidates
                    .into_iter()
                    .find(|&c| c <= end_pos && c > pos)
                    .unwrap_or(end_pos)
            });

            if next_pos <= pos {
                break;
            }
            pos = next_pos;
        }
    }

    fn read_u8<R: Read>(reader: &mut R) -> Result<u8, String> {
        let mut b = [0u8; 1];
        reader
            .read_exact(&mut b)
            .map_err(|e| format!("Unexpected EOF reading u8: {}", e))?;
        Ok(b[0])
    }

    fn read_u16_be<R: Read>(reader: &mut R) -> Result<u16, String> {
        let mut b = [0u8; 2];
        reader
            .read_exact(&mut b)
            .map_err(|e| format!("Unexpected EOF reading u16: {}", e))?;
        Ok(u16::from_be_bytes(b))
    }

    fn read_i16_be<R: Read>(reader: &mut R) -> Result<i16, String> {
        let mut b = [0u8; 2];
        reader
            .read_exact(&mut b)
            .map_err(|e| format!("Unexpected EOF reading i16: {}", e))?;
        Ok(i16::from_be_bytes(b))
    }

    fn read_u32_be<R: Read>(reader: &mut R) -> Result<u32, String> {
        let mut b = [0u8; 4];
        reader
            .read_exact(&mut b)
            .map_err(|e| format!("Unexpected EOF reading u32: {}", e))?;
        Ok(u32::from_be_bytes(b))
    }

    fn read_u64_be<R: Read>(reader: &mut R) -> Result<u64, String> {
        let mut b = [0u8; 8];
        reader
            .read_exact(&mut b)
            .map_err(|e| format!("Unexpected EOF reading u64: {}", e))?;
        Ok(u64::from_be_bytes(b))
    }

    fn read_len<R: Read>(reader: &mut R, is_psb: bool) -> Result<u64, String> {
        if is_psb {
            Self::read_u64_be(reader)
        } else {
            Self::read_u32_be(reader).map(|v| v as u64)
        }
    }

    /// Extracts font names directly from an in-memory buffer of PSD, PSB, AI, INDD, PDF, EPS, SVG bytes.
    pub fn extract_font_names_from_bytes(bytes: &[u8]) -> Vec<String> {
        Self::extract_font_names_from_bytes_with_meta(bytes).fonts
    }

    /// Extracts font names from an in-memory buffer along with scan telemetry metadata.
    pub fn extract_font_names_from_bytes_with_meta(bytes: &[u8]) -> ScanMetadata {
        let start = Instant::now();
        let file_len = bytes.len() as u64;

        if bytes.len() >= 26
            && &bytes[0..4] == b"8BPS"
            && matches!(u16::from_be_bytes([bytes[4], bytes[5]]), 1 | 2)
        {
            let mut cursor = Cursor::new(bytes);
            if let Ok((fonts, is_psb)) =
                Self::extract_psd_psb_fonts_smart_from_reader(&mut cursor, file_len)
            {
                if !fonts.is_empty() || file_len >= SMART_EMPTY_FALLBACK_MAX_BYTES {
                    return ScanMetadata {
                        fonts,
                        scan_method: if is_psb {
                            "smart-psb-seeker"
                        } else {
                            "smart-psd-seeker"
                        },
                        scan_ms: start.elapsed().as_millis() as u64,
                        file_size_bytes: file_len,
                    };
                }
            }
        }

        let mut found_names = HashSet::new();

        // 1. Scan XMP Packets
        Self::scan_xmp_metadata(bytes, &mut found_names);

        // 2. Scan Binary /FontSet [ ... ]
        Self::scan_font_set_bytes(bytes, &mut found_names);

        // 3. Scan /FontName or /BaseFont /Name
        Self::scan_pdf_font_dicts(bytes, &mut found_names);

        ScanMetadata {
            fonts: Self::finalize_found_names(found_names),
            scan_method: "in-memory",
            scan_ms: start.elapsed().as_millis() as u64,
            file_size_bytes: file_len,
        }
    }

    fn finalize_found_names(found_names: HashSet<String>) -> Vec<String> {
        // Clean & Filter names
        let mut clean_list: Vec<String> = found_names
            .into_iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !Self::is_internal_adobe_non_font(s))
            .collect();

        clean_list.sort();
        clean_list.dedup();

        clean_list
    }

    /// Filters out Photoshop / Illustrator / InDesign internal engine tokens
    /// (color spaces, kinsoku/mojikumi rules, paragraph composers, default presets,
    /// XMP/UUID metadata) that appear inside `/FontSet` or XMP streams but are NOT fonts.
    pub fn is_internal_adobe_non_font(raw: &str) -> bool {
        let s = raw.trim();
        if s.is_empty() || s.len() <= 1 {
            return true;
        }
        if s.starts_with("uuid:")
            || s.starts_with("xmp.")
            || s.starts_with("http")
            || s.contains('/')
            || s.contains(':')
        {
            return true;
        }
        if s.len() == 32 && s.chars().all(|c| c.is_ascii_hexdigit()) {
            return true;
        }

        let lower = s.to_ascii_lowercase();

        // Adobe invisible / system / CJK kinsoku & mojikumi & composer internal tokens
        const SUBSTRING_DENYLIST: &[&str] = &[
            "adobeinvisfont",
            "kinsoku",
            "mojikumi",
            "burasagari",
            "singlelinecomposer",
            "everylinecomposer",
            "worldreadycomposer",
            "photoshopdefault",
            "illustratordefault",
        ];
        if SUBSTRING_DENYLIST.iter().any(|tok| lower.contains(tok)) {
            return true;
        }

        // Exact-match Photoshop/Illustrator style & color-space preset names
        const EXACT_DENYLIST: &[&str] = &[
            "normal rgb",
            "normal cmyk",
            "normal lab",
            "normal gray",
            "normal grey",
            "normal",
            "default",
            "standard",
            "nobreak",
            "rgb",
            "cmyk",
            "lab",
            "grayscale",
            "none",
            "auto",
            "all",
            "basic paragraph",
            "[basic paragraph]",
            "[no paragraph style]",
            "[none]",
        ];
        if EXACT_DENYLIST.contains(&lower.as_str()) {
            return true;
        }

        false
    }

    fn scan_xmp_metadata(bytes: &[u8], found: &mut HashSet<String>) {
        let text = String::from_utf8_lossy(bytes);
        let xmp_start_tag = "<x:xmpmeta";
        let xmp_end_tag = "</x:xmpmeta>";

        let mut start_idx = 0;
        while let Some(pos) = text[start_idx..].find(xmp_start_tag) {
            let actual_start = start_idx + pos;
            if let Some(end_pos) = text[actual_start..].find(xmp_end_tag) {
                let actual_end = actual_start + end_pos + xmp_end_tag.len();
                let xmp_chunk = &text[actual_start..actual_end];

                // Extract fonts from photoshop:Fonts block
                if let Some(f_start) = xmp_chunk.find("<photoshop:Fonts>") {
                    if let Some(f_end) = xmp_chunk[f_start..].find("</photoshop:Fonts>") {
                        let fonts_chunk = &xmp_chunk[f_start..f_start + f_end];
                        Self::extract_tag_contents(fonts_chunk, "<rdf:li>", "</rdf:li>", found);
                    }
                }

                // Extract fonts from xmpTPg:Fonts block (Illustrator / InDesign)
                if let Some(f_start) = xmp_chunk.find("<xmpTPg:Fonts>") {
                    if let Some(f_end) = xmp_chunk[f_start..].find("</xmpTPg:Fonts>") {
                        let fonts_chunk = &xmp_chunk[f_start..f_start + f_end];
                        Self::extract_tag_contents(
                            fonts_chunk,
                            "<stFnt:fontName>",
                            "</stFnt:fontName>",
                            found,
                        );
                        Self::extract_tag_contents(
                            fonts_chunk,
                            "<stFnt:fontFamily>",
                            "</stFnt:fontFamily>",
                            found,
                        );
                        Self::extract_attribute_values(
                            fonts_chunk,
                            "stFnt:fontName=\"",
                            "\"",
                            found,
                        );
                        Self::extract_attribute_values(
                            fonts_chunk,
                            "stFnt:fontFamily=\"",
                            "\"",
                            found,
                        );
                    }
                }

                start_idx = actual_end;
            } else {
                break;
            }
        }
    }

    fn extract_tag_contents(
        text: &str,
        open_tag: &str,
        close_tag: &str,
        found: &mut HashSet<String>,
    ) {
        let mut cursor = 0;
        while let Some(pos) = text[cursor..].find(open_tag) {
            let start = cursor + pos + open_tag.len();
            if let Some(end_pos) = text[start..].find(close_tag) {
                let val = &text[start..start + end_pos].trim();
                if !val.is_empty() && !val.contains('<') && !val.contains('>') {
                    found.insert(val.to_string());
                }
                cursor = start + end_pos + close_tag.len();
            } else {
                break;
            }
        }
    }

    fn extract_attribute_values(
        text: &str,
        prefix: &str,
        suffix: &str,
        found: &mut HashSet<String>,
    ) {
        let mut cursor = 0;
        while let Some(pos) = text[cursor..].find(prefix) {
            let start = cursor + pos + prefix.len();
            if let Some(end_pos) = text[start..].find(suffix) {
                let val = &text[start..start + end_pos].trim();
                if !val.is_empty() {
                    found.insert(val.to_string());
                }
                cursor = start + end_pos + suffix.len();
            } else {
                break;
            }
        }
    }

    /// Extracts `/Name (...)` font descriptors strictly inside `/FontSet [ ... ]` blocks
    /// so Illustrator/PDF OCG layer names (e.g. `/Name (Background)`, `/Name (Artwork Layers)`)
    /// are never falsely reported as missing fonts.
    fn scan_font_set_bytes(bytes: &[u8], found: &mut HashSet<String>) {
        let fontset_marker = b"/FontSet";
        let name_marker = b"/Name (";
        let mut cursor = 0usize;

        while cursor + fontset_marker.len() < bytes.len() {
            let Some(rel) = bytes[cursor..]
                .windows(fontset_marker.len())
                .position(|w| w == fontset_marker)
            else {
                break;
            };
            let mut pos = cursor + rel + fontset_marker.len();

            // Skip ASCII whitespace between `/FontSet` and `[`
            while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
                pos += 1;
            }
            if pos >= bytes.len() || bytes[pos] != b'[' {
                cursor = pos;
                continue;
            }

            // Locate matching closing `]` while ignoring brackets inside `(...)` strings
            let block_start = pos + 1;
            let mut scan = block_start;
            let mut depth = 1usize;
            let mut in_string = false;
            let mut escaped = false;
            while scan < bytes.len() && depth > 0 {
                let b = bytes[scan];
                if in_string {
                    if escaped {
                        escaped = false;
                    } else if b == b'\\' {
                        escaped = true;
                    } else if b == b')' {
                        in_string = false;
                    }
                } else {
                    match b {
                        b'(' => in_string = true,
                        b'[' => depth += 1,
                        b']' => depth -= 1,
                        _ => {}
                    }
                }
                scan += 1;
            }

            let block_end = if depth == 0 { scan - 1 } else { scan };
            let block = &bytes[block_start..block_end];

            let mut inner = 0usize;
            while inner + name_marker.len() < block.len() {
                let Some(pos_rel) = block[inner..]
                    .windows(name_marker.len())
                    .position(|w| w == name_marker)
                else {
                    break;
                };
                let start = inner + pos_rel + name_marker.len();
                if let Some(end_pos) = block[start..].iter().position(|&b| b == b')') {
                    let raw_bytes = &block[start..start + end_pos];
                    let clean = Self::decode_font_name_bytes(raw_bytes);
                    if clean.len() > 1 {
                        found.insert(clean);
                    }
                    inner = start + end_pos + 1;
                } else {
                    break;
                }
            }

            cursor = block_end.saturating_add(1);
        }
    }

    fn scan_pdf_font_dicts(bytes: &[u8], found: &mut HashSet<String>) {
        for marker in &[&b"/FontName /"[..], &b"/BaseFont /"[..]] {
            let mut cursor = 0;
            while cursor + marker.len() < bytes.len() {
                if let Some(pos) = bytes[cursor..]
                    .windows(marker.len())
                    .position(|w| w == *marker)
                {
                    let start = cursor + pos + marker.len();
                    let mut end = start;
                    while end < bytes.len()
                        && (bytes[end].is_ascii_alphanumeric()
                            || bytes[end] == b'+'
                            || bytes[end] == b'-'
                            || bytes[end] == b'_')
                    {
                        end += 1;
                    }
                    if end > start {
                        let name_bytes = &bytes[start..end];
                        let mut name = String::from_utf8_lossy(name_bytes).to_string();
                        // Strip subset prefix (e.g. ABCDEF+FontName)
                        if let Some(plus_idx) = name.find('+') {
                            if plus_idx == 6 {
                                name = name[7..].to_string();
                            }
                        }
                        if name.len() > 1 {
                            found.insert(name);
                        }
                    }
                    cursor = end;
                } else {
                    break;
                }
            }
        }
    }

    fn decode_font_name_bytes(raw: &[u8]) -> String {
        // Check if UTF-16BE (starts with FE FF or contains null bytes)
        if raw.len() >= 2 && raw.contains(&0) {
            let mut u16_chars = Vec::new();
            let mut i = 0;
            // Skip BOM if present
            if raw.len() >= 2 && raw[0] == 0xFE && raw[1] == 0xFF {
                i = 2;
            }
            while i + 1 < raw.len() {
                let code = ((raw[i] as u16) << 8) | (raw[i + 1] as u16);
                u16_chars.push(code);
                i += 2;
            }
            let s = String::from_utf16_lossy(&u16_chars);
            s.trim().to_string()
        } else {
            String::from_utf8_lossy(raw).trim().to_string()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_filters_photoshop_internal_non_font_tokens() {
        let fake_psd_stream = br#"
            /FontSet [
                << /Name (Poppins-BlackItalic) >>
                << /Name (Raleway-ExtraBold) >>
                << /Name (Normal RGB) >>
                << /Name (Normal CMYK) >>
                << /Name (PhotoshopKinsokuHard) >>
                << /Name (PhotoshopKinsokuSoft) >>
                << /Name (AdobeInvisFont) >>
                << /Name (AdobeEveryLineComposer) >>
                << /Name (MojikumiTable1) >>
                << /Name (MyriadPro-Regular) >>
            ]
        "#;

        let extracted = AdobeScanner::extract_font_names_from_bytes(fake_psd_stream);
        assert!(extracted.contains(&"Poppins-BlackItalic".to_string()));
        assert!(extracted.contains(&"Raleway-ExtraBold".to_string()));
        assert!(extracted.contains(&"MyriadPro-Regular".to_string()));

        assert!(!extracted.contains(&"Normal RGB".to_string()));
        assert!(!extracted.contains(&"Normal CMYK".to_string()));
        assert!(!extracted.contains(&"PhotoshopKinsokuHard".to_string()));
        assert!(!extracted.contains(&"PhotoshopKinsokuSoft".to_string()));
        assert!(!extracted.contains(&"AdobeInvisFont".to_string()));
        assert!(!extracted.contains(&"AdobeEveryLineComposer".to_string()));
        assert!(!extracted.contains(&"MojikumiTable1".to_string()));
    }

    #[test]
    fn test_ignores_illustrator_layer_names_outside_fontset() {
        let fake_ai_stream = br#"
            << /Type /OCG /Name (Background) >>
            << /Type /OCG /Name (Artwork Layers) >>
            << /Type /OCG /Name (QR Frame) >>
            /FontSet [
                << /Name (Cairo-Bold) >>
                << /Name (Poppins-SemiBold) >>
            ]
            << /Type /OCG /Name (TAKSIM Logo \055 Original Vector) >>
        "#;

        let extracted = AdobeScanner::extract_font_names_from_bytes(fake_ai_stream);
        assert_eq!(
            extracted,
            vec!["Cairo-Bold".to_string(), "Poppins-SemiBold".to_string()]
        );
    }

    #[test]
    fn test_extract_board_psd_real_file_if_present() {
        let board_path = std::path::Path::new(r"C:\Users\ahmed\Downloads\BOARD.psd");
        if board_path.exists() {
            let res = AdobeScanner::extract_font_names(board_path);
            assert!(res.is_ok(), "Failed to scan BOARD.psd: {:?}", res.err());
            let fonts = res.unwrap();
            println!(
                "Extracted fonts from real BOARD.psd ({} fonts): {:?}",
                fonts.len(),
                fonts
            );
            assert!(
                fonts.len() >= 5,
                "Expected at least 5 fonts from BOARD.psd, got: {:?}",
                fonts
            );
            assert!(fonts.contains(&"BebasNeue-Regular".to_string()));
            assert!(fonts.contains(&"Poppins-BlackItalic".to_string()));
            assert!(fonts.contains(&"Raleway-ExtraBold".to_string()));
            // Ensure no internal non-font tokens leak through
            assert!(!fonts.contains(&"Normal RGB".to_string()));
            assert!(!fonts.contains(&"PhotoshopKinsokuHard".to_string()));
        }
    }
}
