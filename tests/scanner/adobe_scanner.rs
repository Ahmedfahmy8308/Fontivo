use std::fs::File;
use std::io::{Cursor, Read, Seek, SeekFrom, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};
use Fontivo::scanner::adobe_scanner::{AdobeScanner, MAX_SCAN_BYTES};
use Fontivo::server::adobe_listener::{
    AdobeListener, DebounceDecision, SaveDebounceTracker, SAVE_DEBOUNCE_DURATION,
};
use Fontivo::server::state::AppState;
use Fontivo::server::ApiServer;

/// Wrapper around any `Read + Seek` that counts exact bytes read vs seek operations,
/// proving that gigabytes of PSD/PSB raster pixel data are skipped without reading.
struct CountingReadSeeker<R> {
    inner: R,
    bytes_read: u64,
    seek_count: u64,
}

impl<R> CountingReadSeeker<R> {
    fn new(inner: R) -> Self {
        Self {
            inner,
            bytes_read: 0,
            seek_count: 0,
        }
    }
}

impl<R: Read> Read for CountingReadSeeker<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.bytes_read += n as u64;
        Ok(n)
    }
}

impl<R: Seek> Seek for CountingReadSeeker<R> {
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        self.seek_count += 1;
        self.inner.seek(pos)
    }
}

fn push_len(buf: &mut Vec<u8>, len: u64, is_psb: bool) {
    if is_psb {
        buf.extend_from_slice(&len.to_be_bytes());
    } else {
        buf.extend_from_slice(&(len as u32).to_be_bytes());
    }
}

fn build_tagged_block(
    key: &[u8; 4],
    payload: &[u8],
    use_64bit_len: bool,
    pad_align: usize,
) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"8BIM");
    out.extend_from_slice(key);
    push_len(&mut out, payload.len() as u64, use_64bit_len);
    out.extend_from_slice(payload);
    while !out.len().is_multiple_of(pad_align) {
        out.push(0);
    }
    out
}

fn build_fontset_payload(fonts: &[&str], utf16_first: bool) -> Vec<u8> {
    let mut out = b"\n\n<< /ResourceDict << /FontSet [ ".to_vec();
    for (idx, font) in fonts.iter().enumerate() {
        out.extend_from_slice(b"<< /Name (");
        if utf16_first && idx == 0 {
            out.extend_from_slice(&[0xFE, 0xFF]);
            for u in font.encode_utf16() {
                out.extend_from_slice(&u.to_be_bytes());
            }
        } else {
            out.extend_from_slice(font.as_bytes());
        }
        out.extend_from_slice(b") >> ");
    }
    out.extend_from_slice(b"] >> >>");
    out
}

#[allow(clippy::too_many_arguments)]
fn build_synthetic_psd_or_psb(
    is_psb: bool,
    xmp_fonts: &[&str],
    tysh_fonts: &[&str],
    txt2_fonts: &[&str],
    sold_fonts: &[&str],
    txt2_use_64bit_in_psb: bool,
    use_nested_lr16: bool,
    channel_pixel_bytes: usize,
    composite_pixel_bytes: usize,
) -> Vec<u8> {
    let mut file = Vec::new();

    // 1. File Header (26 bytes)
    file.extend_from_slice(b"8BPS");
    file.extend_from_slice(&(if is_psb { 2u16 } else { 1u16 }).to_be_bytes());
    file.extend_from_slice(&[0u8; 6]); // reserved
    file.extend_from_slice(&4u16.to_be_bytes()); // channels
    file.extend_from_slice(&4096u32.to_be_bytes()); // height
    file.extend_from_slice(&4096u32.to_be_bytes()); // width
    file.extend_from_slice(&(if use_nested_lr16 { 16u16 } else { 8u16 }).to_be_bytes()); // depth
    file.extend_from_slice(&3u16.to_be_bytes()); // RGB color mode

    // 2. Color Mode Data (256 dummy bytes with decoy font to prove section is skipped)
    let mut color_mode = vec![0u8; 256];
    let decoy_cm = b"/Name (DecoyColorModeFont)";
    color_mode[..decoy_cm.len()].copy_from_slice(decoy_cm);
    file.extend_from_slice(&(color_mode.len() as u32).to_be_bytes());
    file.extend_from_slice(&color_mode);

    // 3. Image Resources Section
    let mut resources = Vec::new();

    // 3a. Dummy non-XMP thumbnail resource (ID 1036) with decoy font (MUST BE SKIPPED)
    let mut thumb = vec![0xAAu8; 64 * 1024];
    let decoy_thumb = b"/Name (DecoyThumbnailFont)";
    thumb[16..16 + decoy_thumb.len()].copy_from_slice(decoy_thumb);
    resources.extend_from_slice(b"8BIM");
    resources.extend_from_slice(&1036u16.to_be_bytes());
    resources.extend_from_slice(&[0u8, 0u8]); // empty Pascal name (padded to 2 bytes)
    resources.extend_from_slice(&(thumb.len() as u32).to_be_bytes());
    resources.extend_from_slice(&thumb);

    // 3b. XMP Metadata Resource (ID 1060 / 0x0424) (MUST BE READ)
    if !xmp_fonts.is_empty() {
        let mut xmp = String::from("<x:xmpmeta><rdf:RDF><photoshop:Fonts><rdf:Bag>");
        for f in xmp_fonts {
            xmp.push_str(&format!("<rdf:li>{}</rdf:li>", f));
        }
        xmp.push_str("</rdf:Bag></photoshop:Fonts></rdf:RDF></x:xmpmeta>");
        let xmp_bytes = xmp.into_bytes();
        resources.extend_from_slice(b"8BIM");
        resources.extend_from_slice(&1060u16.to_be_bytes());
        // Non-empty odd Pascal name ("XMP" = len 3 -> 1 + 3 = 4 bytes, no pad)
        resources.push(3u8);
        resources.extend_from_slice(b"XMP");
        resources.extend_from_slice(&(xmp_bytes.len() as u32).to_be_bytes());
        resources.extend_from_slice(&xmp_bytes);
        if !xmp_bytes.len().is_multiple_of(2) {
            resources.push(0);
        }
    }

    file.extend_from_slice(&(resources.len() as u32).to_be_bytes());
    file.extend_from_slice(&resources);

    // 4. Layer & Mask Information Section
    // Build Layer Info body: layer_count (-1 negative alpha convention) + 1 text layer + huge Channel Image Data
    let mut layer_info_body = Vec::new();
    layer_info_body.extend_from_slice(&(-1i16).to_be_bytes()); // |count| = 1

    // Layer Record #1
    layer_info_body.extend_from_slice(&[0u8; 16]); // bounds
    let num_channels: u16 = 4;
    let per_ch_bytes = (channel_pixel_bytes / 4).max(64) as u64;
    layer_info_body.extend_from_slice(&num_channels.to_be_bytes());
    for ch_id in [-1i16, 0, 1, 2] {
        layer_info_body.extend_from_slice(&ch_id.to_be_bytes());
        push_len(&mut layer_info_body, per_ch_bytes, is_psb);
    }
    layer_info_body.extend_from_slice(b"8BIM"); // blend mode sig
    layer_info_body.extend_from_slice(b"norm"); // blend key
    layer_info_body.extend_from_slice(&[255, 0, 0, 0]); // opacity, clipping, flags, filler

    // Layer Extra Data
    let mut extra = Vec::new();
    extra.extend_from_slice(&0u32.to_be_bytes()); // layer mask len = 0
    extra.extend_from_slice(&0u32.to_be_bytes()); // blending ranges len = 0
                                                  // Layer name "Headline" (len 8 -> 1 + 8 = 9 -> padded to 12 bytes with 3 zeros)
    extra.push(8u8);
    extra.extend_from_slice(b"Headline");
    extra.extend_from_slice(&[0u8; 3]);

    // Skipped layer tagged block `lfx2` containing a decoy font
    let decoy_lfx = b"/Name (DecoyEffectsBlockFont)";
    extra.extend_from_slice(&build_tagged_block(b"lfx2", decoy_lfx, false, 2));

    // Real Type Tool block `TySh` (with UTF-16BE first font + ASCII rest)
    if !tysh_fonts.is_empty() {
        let tysh_payload = build_fontset_payload(tysh_fonts, true);
        extra.extend_from_slice(&build_tagged_block(b"TySh", &tysh_payload, false, 2));
    }

    // Real Smart Object block `SoLd`
    if !sold_fonts.is_empty() {
        let mut sold_xmp = String::from("<x:xmpmeta><xmpTPg:Fonts>");
        for f in sold_fonts {
            sold_xmp.push_str(&format!("<stFnt:fontName>{}</stFnt:fontName>", f));
        }
        sold_xmp.push_str("</xmpTPg:Fonts></x:xmpmeta>");
        extra.extend_from_slice(&build_tagged_block(b"SoLd", sold_xmp.as_bytes(), false, 2));
    }

    layer_info_body.extend_from_slice(&(extra.len() as u32).to_be_bytes());
    layer_info_body.extend_from_slice(&extra);

    // Channel Image Data (huge pixel payload with decoy font — MUST BE SKIPPED IN O(1))
    let total_ch_pixels = (per_ch_bytes as usize) * 4;
    let mut pixel_block = vec![0x55u8; total_ch_pixels];
    let decoy_pixel = b"/Name (DecoyChannelPixelFont-NeverRead)";
    let mid = total_ch_pixels / 2;
    pixel_block[mid..mid + decoy_pixel.len()].copy_from_slice(decoy_pixel);
    layer_info_body.extend_from_slice(&pixel_block);
    if !layer_info_body.len().is_multiple_of(2) {
        layer_info_body.push(0);
    }

    // Assemble LMI section
    let mut lmi = Vec::new();
    if use_nested_lr16 {
        // 16-bit PSD/PSB pattern: primary Layer Info length == 0, layers live inside global `Lr16`!
        push_len(&mut lmi, 0, is_psb);
    } else {
        push_len(&mut lmi, layer_info_body.len() as u64, is_psb);
        lmi.extend_from_slice(&layer_info_body);
    }

    // Global Layer Mask Info (16 dummy bytes)
    lmi.extend_from_slice(&16u32.to_be_bytes());
    lmi.extend_from_slice(&[0u8; 16]);

    // Global Additional Layer Information
    // 1. Skipped 64-bit PSB key `LMsk` with decoy font
    let decoy_lmsk = b"/Name (DecoyGlobalLMskFont)";
    lmi.extend_from_slice(&build_tagged_block(b"LMsk", decoy_lmsk, is_psb, 4));

    // 2. Optional nested `Lr16` block (8-byte length in PSB, 4-byte in PSD)
    if use_nested_lr16 {
        lmi.extend_from_slice(&build_tagged_block(b"Lr16", &layer_info_body, is_psb, 4));
    }

    // 3. Global `Txt2` block (tests both 8-byte and 4-byte length encoding in PSB!)
    if !txt2_fonts.is_empty() {
        let txt2_payload = build_fontset_payload(txt2_fonts, false);
        let use_64 = is_psb && txt2_use_64bit_in_psb;
        lmi.extend_from_slice(&build_tagged_block(b"Txt2", &txt2_payload, use_64, 4));
    }

    push_len(&mut file, lmi.len() as u64, is_psb);
    file.extend_from_slice(&lmi);

    // 5. Final Composite Image Data (huge pixel section — MUST NEVER BE READ)
    let mut composite = vec![0x77u8; composite_pixel_bytes];
    let decoy_comp = b"/Name (DecoyCompositeImageFont-NeverRead)";
    if composite.len() > decoy_comp.len() + 64 {
        composite[64..64 + decoy_comp.len()].copy_from_slice(decoy_comp);
    }
    file.extend_from_slice(&composite);

    file
}

fn build_synthetic_lnk(
    include_id_list: bool,
    ansi_base: &str,
    ansi_suffix: &str,
    unicode_base: Option<&str>,
    unicode_suffix: Option<&str>,
) -> Vec<u8> {
    const LINK_CLSID: [u8; 16] = [
        0x01, 0x14, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x46,
    ];
    let mut out = Vec::new();
    let flags: u32 = (if include_id_list { 0x01 } else { 0 }) | 0x02; // HasLinkInfo

    // ShellLinkHeader (76 bytes)
    out.extend_from_slice(&0x4Cu32.to_le_bytes());
    out.extend_from_slice(&LINK_CLSID);
    out.extend_from_slice(&flags.to_le_bytes());
    out.extend_from_slice(&[0u8; 52]); // remaining header fields up to 76 bytes
    assert_eq!(out.len(), 76);

    // Optional LinkTargetIDList
    if include_id_list {
        let dummy_id_list = [0x0A, 0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x00, 0x00];
        out.extend_from_slice(&(dummy_id_list.len() as u16).to_le_bytes());
        out.extend_from_slice(&dummy_id_list);
    }

    // Build LinkInfo
    let has_unicode = unicode_base.is_some();
    let header_size: u32 = if has_unicode { 0x24 } else { 0x1C };
    let mut li_body = Vec::new();
    let vol_id_off = header_size;
    // Minimal 16-byte VolumeID
    li_body.extend_from_slice(&16u32.to_le_bytes());
    li_body.extend_from_slice(&[0u8; 12]);

    let local_base_off = header_size + li_body.len() as u32;
    li_body.extend_from_slice(ansi_base.as_bytes());
    li_body.push(0);

    let common_suffix_off = header_size + li_body.len() as u32;
    li_body.extend_from_slice(ansi_suffix.as_bytes());
    li_body.push(0);

    let mut local_base_uni_off = 0u32;
    let mut common_suffix_uni_off = 0u32;
    if let Some(ubase) = unicode_base {
        if !li_body.len().is_multiple_of(2) {
            li_body.push(0);
        }
        local_base_uni_off = header_size + li_body.len() as u32;
        for u in ubase.encode_utf16() {
            li_body.extend_from_slice(&u.to_le_bytes());
        }
        li_body.extend_from_slice(&0u16.to_le_bytes());

        common_suffix_uni_off = header_size + li_body.len() as u32;
        for u in unicode_suffix.unwrap_or("").encode_utf16() {
            li_body.extend_from_slice(&u.to_le_bytes());
        }
        li_body.extend_from_slice(&0u16.to_le_bytes());
    }

    let total_li_size = header_size + li_body.len() as u32;
    out.extend_from_slice(&total_li_size.to_le_bytes());
    out.extend_from_slice(&header_size.to_le_bytes());
    out.extend_from_slice(&1u32.to_le_bytes()); // VolumeIDAndLocalBasePath
    out.extend_from_slice(&vol_id_off.to_le_bytes());
    out.extend_from_slice(&local_base_off.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // CommonNetworkRelativeLinkOffset
    out.extend_from_slice(&common_suffix_off.to_le_bytes());
    if has_unicode {
        out.extend_from_slice(&local_base_uni_off.to_le_bytes());
        out.extend_from_slice(&common_suffix_uni_off.to_le_bytes());
    }
    out.extend_from_slice(&li_body);

    out
}

#[test]
fn test_adobe_scanner_signature_matching() {
    let temp_dir = std::env::temp_dir();
    let mock_psd_path = temp_dir.join("test_mock_design.psd");

    let mut file = File::create(&mock_psd_path).unwrap();
    file.write_all(b"8BPS\x00\x01\x00\x00\x00\x00\x00\x00\x00\x03")
        .unwrap();
    file.write_all(&[0u8; 100]).unwrap();
    file.write_all(b"/FontSet [ << /Name (Cairo-Bold) >> << /Name (GE SS Two Light) >> ]")
        .unwrap();
    file.flush().unwrap();

    let extracted = AdobeScanner::extract_font_names(&mock_psd_path);
    assert!(
        extracted.is_ok(),
        "Extraction should succeed: {:?}",
        extracted.err()
    );

    let fonts = extracted.unwrap();
    assert!(fonts.contains(&"Cairo-Bold".to_string()));
    assert!(fonts.contains(&"GE SS Two Light".to_string()));

    let _ = std::fs::remove_file(mock_psd_path);
}

#[test]
fn test_adobe_scanner_missing_file() {
    let fake_path = PathBuf::from("non_existent_design_file_xyz.psd");
    let res = AdobeScanner::extract_font_names(&fake_path);
    assert!(res.is_err(), "Non-existent PSD should return error");
}

#[test]
fn test_adobe_scanner_empty_file() {
    let temp_dir = std::env::temp_dir();
    let empty_file = temp_dir.join("empty_test.psd");
    let _ = File::create(&empty_file).unwrap();

    let res = AdobeScanner::extract_font_names(&empty_file);
    assert!(res.is_ok());
    assert_eq!(res.unwrap().len(), 0);

    let _ = std::fs::remove_file(empty_file);
}

#[test]
fn test_real_psd_scan_if_exists() {
    let home = std::env::var("USERPROFILE").unwrap_or_default();
    let candidates = [
        PathBuf::from(&home).join("Downloads").join("BOARD.psd"),
        PathBuf::from(&home)
            .join("Downloads")
            .join("FRAME INTERVIEWS.psd"),
        PathBuf::from(&home)
            .join("Downloads")
            .join("BEST Member 2026.psd"),
        PathBuf::from(&home).join("Downloads").join("design 3.psd"),
        PathBuf::from(&home).join("Downloads").join("الحضور.psd"),
    ];

    for path in &candidates {
        if path.exists() {
            let meta = AdobeScanner::extract_font_names_with_meta(path)
                .unwrap_or_else(|e| panic!("Scanning real PSD {:?} failed: {}", path, e));
            let file_len = std::fs::metadata(path).unwrap().len();
            let mut file = File::open(path).unwrap();
            let mut counter = CountingReadSeeker::new(&mut file);
            let smart_res =
                AdobeScanner::extract_psd_psb_fonts_smart_from_reader(&mut counter, file_len);
            println!(
                "Real PSD {:?}: size={:.1} MB, method={}, scan_ms={} ms, bytes_read={} KB ({:.3}% of file), fonts={} -> {:?}",
                path.file_name().unwrap(),
                file_len as f64 / (1024.0 * 1024.0),
                meta.scan_method,
                meta.scan_ms,
                counter.bytes_read / 1024,
                (counter.bytes_read as f64 / file_len.max(1) as f64) * 100.0,
                meta.fonts.len(),
                meta.fonts
            );
            assert!(
                smart_res.is_ok(),
                "Smart binary seeker failed on real PSD {:?}: {:?}",
                path,
                smart_res.err()
            );
            assert!(
                !meta.fonts.is_empty(),
                "Should extract text layer fonts from valid PSD {:?}",
                path
            );
        }
    }
}

#[test]
fn test_real_windows_recent_lnk_files_if_present() {
    #[cfg(windows)]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            let recent_dir = PathBuf::from(appdata)
                .join("Microsoft")
                .join("Windows")
                .join("Recent");
            if let Ok(entries) = std::fs::read_dir(&recent_dir) {
                let mut parsed_count = 0usize;
                for entry in entries.flatten().take(30) {
                    let p = entry.path();
                    if p.extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
                    {
                        if let Ok(bytes) = std::fs::read(&p) {
                            if let Some(target) = AdobeListener::parse_windows_lnk_bytes(&bytes) {
                                parsed_count += 1;
                                assert!(!target.is_empty());
                            }
                        }
                    }
                }
                println!(
                    "Parsed {} real Windows Recent .lnk shortcuts in pure Rust",
                    parsed_count
                );
            }
        }
    }
}

#[test]
fn test_smart_psd_v1_binary_seeker_skips_pixel_data() {
    // Build a 16 MB PSD (v1): 12 MB channel raster pixels + 4 MB composite pixels
    let psd_bytes = build_synthetic_psd_or_psb(
        false,
        &["Inter-SemiBold"],
        &["Cairo-Black", "Poppins-BoldItalic"],
        &["IBMPlexSansArabic-Bold"],
        &["Montserrat-ExtraBold"],
        false,
        false,
        12 * 1024 * 1024,
        4 * 1024 * 1024,
    );
    let total_len = psd_bytes.len() as u64;
    assert!(total_len > 16 * 1024 * 1024);

    // 1. Verify via CountingReadSeeker that < 32 KB is read out of 16+ MB (>99.8% skipped!)
    let mut reader = CountingReadSeeker::new(Cursor::new(&psd_bytes));
    let (fonts, is_psb) =
        AdobeScanner::extract_psd_psb_fonts_smart_from_reader(&mut reader, total_len)
            .expect("Smart PSD v1 seeker must succeed");

    assert!(!is_psb, "Header version 1 must be detected as PSD");
    assert!(
        reader.bytes_read < 32 * 1024,
        "Smart seeker read {} bytes out of {} — pixel data was not skipped!",
        reader.bytes_read,
        total_len
    );
    assert!(reader.seek_count >= 5, "Expected multiple O(1) seek skips");

    for expected in [
        "Inter-SemiBold",
        "Cairo-Black",
        "Poppins-BoldItalic",
        "IBMPlexSansArabic-Bold",
        "Montserrat-ExtraBold",
    ] {
        assert!(
            fonts.contains(&expected.to_string()),
            "Missing expected PSD font '{}' in {:?}",
            expected,
            fonts
        );
    }

    // Decoy fonts planted inside Color Mode, Thumbnail, Effects, Channel Pixels, LMsk & Composite MUST NEVER be read!
    for decoy in [
        "DecoyColorModeFont",
        "DecoyThumbnailFont",
        "DecoyEffectsBlockFont",
        "DecoyChannelPixelFont-NeverRead",
        "DecoyGlobalLMskFont",
        "DecoyCompositeImageFont-NeverRead",
    ] {
        assert!(
            !fonts.contains(&decoy.to_string()),
            "Decoy font '{}' was read from skipped binary section!",
            decoy
        );
    }

    // 2. Verify on-disk `extract_font_names_with_meta` reports `"smart-psd-seeker"` + size + timing
    let psd_path =
        std::env::temp_dir().join(format!("fontivo_smart_v1_{}.psd", std::process::id()));
    std::fs::write(&psd_path, &psd_bytes).unwrap();
    let meta = AdobeScanner::extract_font_names_with_meta(&psd_path)
        .expect("extract_font_names_with_meta must succeed on PSD");
    assert_eq!(meta.scan_method, "smart-psd-seeker");
    assert_eq!(meta.file_size_bytes, total_len);
    assert_eq!(meta.fonts, fonts);
    let _ = std::fs::remove_file(&psd_path);
}

#[test]
fn test_smart_psb_v2_binary_seeker_64bit_lengths_and_lr16() {
    // 1. Standard PSB (v2) with 64-bit LMI, Layer Info, Channel lengths, LMsk, and 64-bit Txt2
    let psb_bytes_64 = build_synthetic_psd_or_psb(
        true,
        &["Tajawal-Bold"],
        &["ReadexPro-SemiBold", "SpaceGrotesk-Bold"],
        &["NotoKufiArabic-ExtraBold"],
        &["JetBrainsMono-Medium"],
        true, // 8-byte Txt2 in PSB
        false,
        12 * 1024 * 1024,
        4 * 1024 * 1024,
    );
    let total_len = psb_bytes_64.len() as u64;
    let mut reader = CountingReadSeeker::new(Cursor::new(&psb_bytes_64));
    let (fonts, is_psb) =
        AdobeScanner::extract_psd_psb_fonts_smart_from_reader(&mut reader, total_len)
            .expect("Smart PSB v2 seeker must succeed");

    assert!(is_psb, "Header version 2 must be detected as PSB");
    assert!(
        reader.bytes_read < 32 * 1024,
        "Smart PSB seeker read {} bytes out of {} — pixel data was not skipped!",
        reader.bytes_read,
        total_len
    );
    for expected in [
        "Tajawal-Bold",
        "ReadexPro-SemiBold",
        "SpaceGrotesk-Bold",
        "NotoKufiArabic-ExtraBold",
        "JetBrainsMono-Medium",
    ] {
        assert!(
            fonts.contains(&expected.to_string()),
            "Missing expected PSB font '{}' in {:?}",
            expected,
            fonts
        );
    }
    assert!(!fonts.contains(&"DecoyChannelPixelFont-NeverRead".to_string()));
    assert!(!fonts.contains(&"DecoyCompositeImageFont-NeverRead".to_string()));

    // Verify on-disk `extract_font_names_with_meta` reports `"smart-psb-seeker"`
    let psb_path =
        std::env::temp_dir().join(format!("fontivo_smart_v2_{}.psb", std::process::id()));
    std::fs::write(&psb_path, &psb_bytes_64).unwrap();
    let meta = AdobeScanner::extract_font_names_with_meta(&psb_path)
        .expect("extract_font_names_with_meta must succeed on PSB");
    assert_eq!(meta.scan_method, "smart-psb-seeker");
    assert_eq!(meta.file_size_bytes, total_len);
    assert_eq!(meta.fonts, fonts);
    let _ = std::fs::remove_file(&psb_path);

    // 2. 16-bit PSB with nested `Lr16` layer block + 4-byte `Txt2` length variant
    let psb_lr16 = build_synthetic_psd_or_psb(
        true,
        &["Almarai-Bold"],
        &["Changa-ExtraBold"],
        &["Amiri-Bold"],
        &[],
        false, // 4-byte Txt2 variant
        true,  // nested Lr16 container
        8 * 1024 * 1024,
        4 * 1024 * 1024,
    );
    let mut lr16_reader = CountingReadSeeker::new(Cursor::new(&psb_lr16));
    let (lr16_fonts, lr16_is_psb) = AdobeScanner::extract_psd_psb_fonts_smart_from_reader(
        &mut lr16_reader,
        psb_lr16.len() as u64,
    )
    .expect("16-bit Lr16 PSB smart seeker must succeed");

    assert!(lr16_is_psb);
    assert!(lr16_reader.bytes_read < 32 * 1024);
    assert!(lr16_fonts.contains(&"Almarai-Bold".to_string()));
    assert!(lr16_fonts.contains(&"Changa-ExtraBold".to_string()));
    assert!(lr16_fonts.contains(&"Amiri-Bold".to_string()));
    assert!(!lr16_fonts.contains(&"DecoyChannelPixelFont-NeverRead".to_string()));
}

#[test]
fn test_smart_seeker_fallback_on_corrupted_psd_and_5gb_limit() {
    assert_eq!(
        MAX_SCAN_BYTES,
        5 * 1024 * 1024 * 1024,
        "MAX_SCAN_BYTES must be 5 GB"
    );

    // Corrupted PSD whose Color Mode Data claims 999 MB inside a tiny file
    let mut corrupt = Vec::new();
    corrupt.extend_from_slice(b"8BPS\x00\x01");
    corrupt.extend_from_slice(&[0u8; 20]);
    corrupt.extend_from_slice(&999_999_999u32.to_be_bytes()); // bogus section length
    corrupt.extend_from_slice(b"/FontSet [ << /Name (RecoveredFallback-Bold) >> ]");

    let path = std::env::temp_dir().join(format!(
        "fontivo_corrupt_fallback_{}.psd",
        std::process::id()
    ));
    std::fs::write(&path, &corrupt).unwrap();

    // Direct smart seeker rejects corrupt header cleanly
    assert!(AdobeScanner::extract_psd_psb_fonts_smart(&path).is_err());

    // High-level scanner falls back cleanly and recovers embedded font
    let meta = AdobeScanner::extract_font_names_with_meta(&path)
        .expect("Corrupt PSD must fall back cleanly instead of failing");
    assert_eq!(meta.scan_method, "in-memory");
    assert!(meta.fonts.contains(&"RecoveredFallback-Bold".to_string()));

    let _ = std::fs::remove_file(&path);
}

#[test]
fn test_native_windows_lnk_binary_parser_zero_powershell() {
    // 1. ANSI LocalBasePath + CommonPathSuffix with LinkTargetIDList skipped
    let lnk_ansi = build_synthetic_lnk(
        true,
        r"D:\Studio Projects\Ramadan",
        "Hero_Banner.psd",
        None,
        None,
    );
    assert_eq!(
        AdobeListener::parse_windows_lnk_bytes(&lnk_ansi).as_deref(),
        Some(r"D:\Studio Projects\Ramadan\Hero_Banner.psd")
    );

    // 2. Unicode UTF-16LE LocalBasePathUnicode + CommonPathSuffixUnicode (Arabic + PSB)
    let lnk_unicode = build_synthetic_lnk(
        true,
        r"E:\????\fallback.psb",
        "",
        Some(r"E:\تصميمات 2026\حملة رمضان"),
        Some("لوحة_إعلانية_5GB.psb"),
    );
    assert_eq!(
        AdobeListener::parse_windows_lnk_bytes(&lnk_unicode).as_deref(),
        Some(r"E:\تصميمات 2026\حملة رمضان\لوحة_إعلانية_5GB.psb")
    );

    // 3. Without LinkTargetIDList, base path already includes full filename
    let lnk_no_idlist = build_synthetic_lnk(false, r"C:\Work\Billboard.psb", "", None, None);
    assert_eq!(
        AdobeListener::parse_windows_lnk_bytes(&lnk_no_idlist).as_deref(),
        Some(r"C:\Work\Billboard.psb")
    );

    // 4. Windows 11 Arabic 0x1C .lnk: LinkInfo ANSI holds lossy CP1256 bytes, while
    // LinkTargetIDList carries exact UTF-16LE BEEF0004 v9 long names.
    let mut lnk_win11_arabic = Vec::new();
    const LINK_CLSID: [u8; 16] = [
        0x01, 0x14, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x46,
    ];
    lnk_win11_arabic.extend_from_slice(&0x4Cu32.to_le_bytes());
    lnk_win11_arabic.extend_from_slice(&LINK_CLSID);
    lnk_win11_arabic.extend_from_slice(&0x03u32.to_le_bytes()); // HasIDList | HasLinkInfo
    lnk_win11_arabic.extend_from_slice(&[0u8; 52]);

    let make_beef0004_v9_item = |item_type: u8, name: &str| -> Vec<u8> {
        let mut item = vec![0u8, 0u8, item_type, 0x00, 0x00, 0x00, 0x00, 0x00];
        let ext_start = item.len() as u16;
        let mut ext = vec![0u8; 46];
        ext[2..4].copy_from_slice(&9u16.to_le_bytes()); // extVer = 9
        ext[4..8].copy_from_slice(&[0x04, 0x00, 0xEF, 0xBE]); // BEEF0004
        for u in name.encode_utf16() {
            ext.extend_from_slice(&u.to_le_bytes());
        }
        ext.extend_from_slice(&0u16.to_le_bytes()); // NUL
        ext.extend_from_slice(&ext_start.to_le_bytes()); // FirstOffset trailer
        let ext_sz = ext.len() as u16;
        ext[0..2].copy_from_slice(&ext_sz.to_le_bytes());
        item.extend_from_slice(&ext);
        let total = item.len() as u16;
        item[0..2].copy_from_slice(&total.to_le_bytes());
        item
    };

    let mut id_list = Vec::new();
    let drive_item: [u8; 8] = [8, 0, 0x2F, b'C', b':', b'\\', 0, 0];
    id_list.extend_from_slice(&drive_item);
    id_list.extend_from_slice(&make_beef0004_v9_item(0x31, "work 27"));
    id_list.extend_from_slice(&make_beef0004_v9_item(0x31, "رضا عبد الفتاح"));
    id_list.extend_from_slice(&make_beef0004_v9_item(0x32, "بنر رضا 4-3.psd 22.psd"));
    id_list.extend_from_slice(&0u16.to_le_bytes()); // IDList terminator
    lnk_win11_arabic.extend_from_slice(&(id_list.len() as u16).to_le_bytes());
    lnk_win11_arabic.extend_from_slice(&id_list);

    // Append 0x1C LinkInfo with raw CP1256 bytes (non-UTF-8!)
    let mut li_body = Vec::new();
    li_body.extend_from_slice(&16u32.to_le_bytes());
    li_body.extend_from_slice(&[0u8; 12]);
    let base_off = 0x1Cu32 + li_body.len() as u32;
    li_body.extend_from_slice(&[
        b'C', b':', b'\\', b'w', b'o', b'r', b'k', b' ', b'2', b'7', b'\\', 0xD1, 0xD6, 0xC7, 0x00,
    ]);
    let suf_off = 0x1Cu32 + li_body.len() as u32;
    li_body.push(0);
    let li_size = 0x1Cu32 + li_body.len() as u32;
    lnk_win11_arabic.extend_from_slice(&li_size.to_le_bytes());
    lnk_win11_arabic.extend_from_slice(&0x1Cu32.to_le_bytes());
    lnk_win11_arabic.extend_from_slice(&1u32.to_le_bytes());
    lnk_win11_arabic.extend_from_slice(&0x1Cu32.to_le_bytes());
    lnk_win11_arabic.extend_from_slice(&base_off.to_le_bytes());
    lnk_win11_arabic.extend_from_slice(&0u32.to_le_bytes());
    lnk_win11_arabic.extend_from_slice(&suf_off.to_le_bytes());
    lnk_win11_arabic.extend_from_slice(&li_body);

    let parsed_arabic = AdobeListener::parse_windows_lnk_bytes(&lnk_win11_arabic);
    assert_eq!(
        parsed_arabic.as_deref(),
        Some(r"C:\work 27\رضا عبد الفتاح\بنر رضا 4-3.psd 22.psd")
    );
    assert!(!parsed_arabic.unwrap().contains('\u{FFFD}'));

    // 5. Malformed / truncated / bad CLSID inputs safely return None without panicking
    assert_eq!(AdobeListener::parse_windows_lnk_bytes(&[]), None);
    assert_eq!(AdobeListener::parse_windows_lnk_bytes(&[0u8; 76]), None);
    let mut bad_clsid = lnk_ansi.clone();
    bad_clsid[10] ^= 0xFF;
    assert_eq!(AdobeListener::parse_windows_lnk_bytes(&bad_clsid), None);
    assert_eq!(
        AdobeListener::parse_windows_lnk_bytes(&lnk_ansi[..80]),
        None
    );
}

#[test]
fn test_save_debounce_tracker_waits_for_2500ms_stability() {
    assert_eq!(SAVE_DEBOUNCE_DURATION, Duration::from_millis(2500));

    let mut tracker = SaveDebounceTracker::new();
    let t0 = Instant::now();
    let doc = "photoshop::billboard_5gb.psb";

    // 1. Opening an untouched file (modified 60s ago) scans immediately
    assert_eq!(
        tracker.observe_at(doc, 1000, 500_000_000, Some(Duration::from_secs(60)), t0),
        DebounceDecision::ReadyToScan
    );
    tracker.mark_dispatched(doc, 1000, 500_000_000);

    // 2. Identical (mtime, len) is deduplicated
    assert_eq!(
        tracker.observe_at(
            doc,
            1000,
            500_000_000,
            Some(Duration::from_secs(61)),
            t0 + Duration::from_secs(1)
        ),
        DebounceDecision::Unchanged
    );

    // 3. User presses Ctrl+S: Photoshop mutates file size & mtime across 2 seconds
    assert_eq!(
        tracker.observe_at(
            doc,
            2000,
            520_000_000,
            Some(Duration::from_millis(100)),
            t0 + Duration::from_secs(10)
        ),
        DebounceDecision::Debouncing
    );
    assert_eq!(
        tracker.observe_at(
            doc,
            3000,
            580_000_000,
            Some(Duration::from_millis(50)),
            t0 + Duration::from_secs(11)
        ),
        DebounceDecision::Debouncing
    );

    // 4. Write finishes at t+11s: still debouncing at 2.4s elapsed
    assert_eq!(
        tracker.observe_at(
            doc,
            3000,
            580_000_000,
            Some(Duration::from_millis(2400)),
            t0 + Duration::from_millis(13_400)
        ),
        DebounceDecision::Debouncing
    );

    // 5. At exactly 2.5s stable -> ReadyToScan!
    assert_eq!(
        tracker.observe_at(
            doc,
            3000,
            580_000_000,
            Some(Duration::from_millis(2500)),
            t0 + Duration::from_millis(13_500)
        ),
        DebounceDecision::ReadyToScan
    );
    tracker.mark_dispatched(doc, 3000, 580_000_000);

    // 6. Subsequent ticks stay Unchanged
    assert_eq!(
        tracker.observe_at(
            doc,
            3000,
            580_000_000,
            Some(Duration::from_secs(5)),
            t0 + Duration::from_secs(16)
        ),
        DebounceDecision::Unchanged
    );
}

#[test]
fn test_adobe_window_title_parsing_psb_variants() {
    assert_eq!(
        AdobeListener::parse_adobe_window_title(
            "Photoshop.exe",
            "Mega_Billboard_5GB.psb @ 16.7% (CMYK/16) * - Adobe Photoshop 2025"
        ),
        Some((
            "Photoshop".to_string(),
            "Mega_Billboard_5GB.psb".to_string()
        ))
    );
    assert_eq!(
        AdobeListener::parse_adobe_window_title("Photoshop.exe", "KEY_VISUAL.PSB @ 100% (RGB/8)"),
        Some(("Photoshop".to_string(), "KEY_VISUAL.PSB".to_string()))
    );
}

#[test]
fn test_adobe_bridge_parallel_worker_pool_and_enriched_status() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);

    let state = Arc::new(RwLock::new(AppState::new()));
    AdobeListener::start_http_bridge(Arc::clone(&state), port);
    std::thread::sleep(Duration::from_millis(120));

    let base = format!("http://127.0.0.1:{}", port);

    // Fire 8 concurrent requests to verify multi-threaded worker pool handles parallel clients cleanly
    let mut handles = Vec::new();
    for i in 0..8 {
        let url = if i % 2 == 0 {
            format!("{}/status", base)
        } else {
            format!("{}/", base)
        };
        handles.push(std::thread::spawn(move || {
            let resp = ureq::get(&url).call().expect("Bridge request must succeed");
            assert_eq!(resp.status(), 200);
            let body = resp.into_string().unwrap();
            let json: serde_json::Value = serde_json::from_str(&body).unwrap();
            assert_eq!(json["maxFileSizeGb"], 5);
            assert_eq!(json["supportsPsb"], true);
            assert_eq!(json["smartPsdSeeker"], true);
            assert_eq!(json["parallelWorkers"], 4);
            assert!(json["scanningCount"].is_u64());
        }));
    }

    for h in handles {
        h.join().expect("Worker request thread panicked");
    }
}

#[test]
fn test_adobe_rest_api_enriched_status_pending_and_psb_inspect() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);

    let mut state = AppState::new();
    let temp_dir = std::env::temp_dir().join(format!(
        "fontivo_adobe_api_test_{}_{}",
        std::process::id(),
        port
    ));
    let _ = std::fs::remove_dir_all(&temp_dir);
    std::fs::create_dir_all(&temp_dir).unwrap();
    state.data_dir = temp_dir.clone();

    let state_arc = Arc::new(RwLock::new(state));
    ApiServer::start(
        Arc::clone(&state_arc),
        port,
        PathBuf::from("nonexistent_dist"),
        None,
    );
    std::thread::sleep(Duration::from_millis(120));

    let base = format!("http://127.0.0.1:{}", port);

    // 1. Check GET /api/adobe/pending-activations, /api/adobe/pending, and /api/adobe/status
    for endpoint in [
        "/api/adobe/pending-activations",
        "/api/adobe/pending",
        "/api/adobe/status",
    ] {
        let resp = ureq::get(&format!("{}{}", base, endpoint))
            .call()
            .unwrap_or_else(|e| panic!("GET {} failed: {}", endpoint, e));
        assert_eq!(resp.status(), 200);
        let json: serde_json::Value = serde_json::from_str(&resp.into_string().unwrap()).unwrap();
        assert_eq!(json["success"], true);
        assert_eq!(
            json["maxFileSizeGb"], 5,
            "{} missing maxFileSizeGb=5",
            endpoint
        );
        assert_eq!(
            json["supportsPsb"], true,
            "{} missing supportsPsb=true",
            endpoint
        );
        assert_eq!(
            json["smartPsdSeeker"], true,
            "{} missing smartPsdSeeker=true",
            endpoint
        );
        assert_eq!(
            json["parallelWorkers"], 4,
            "{} missing parallelWorkers=4",
            endpoint
        );
        assert!(
            json["scanningCount"].is_u64(),
            "{} missing scanningCount",
            endpoint
        );
    }

    // 2. Write a synthetic multi-MB .psb file to disk and inspect via /api/inspect-design-file & /api/adobe/inspect-path
    let psb_bytes = build_synthetic_psd_or_psb(
        true,
        &["Cairo-Bold"],
        &["Poppins-BlackItalic"],
        &["IBMPlexSansArabic-SemiBold"],
        &[],
        true,
        false,
        4 * 1024 * 1024,
        2 * 1024 * 1024,
    );
    let psb_path = temp_dir.join("campaign_master_5gb_ready.psb");
    std::fs::write(&psb_path, &psb_bytes).unwrap();

    for endpoint in ["/api/inspect-design-file", "/api/adobe/inspect-path"] {
        let resp = ureq::post(&format!("{}{}", base, endpoint))
            .set("Content-Type", "application/json")
            .send_string(&serde_json::json!({ "filePath": psb_path.to_string_lossy() }).to_string())
            .unwrap_or_else(|e| panic!("POST {} failed: {}", endpoint, e));
        assert_eq!(resp.status(), 200);
        let json: serde_json::Value = serde_json::from_str(&resp.into_string().unwrap()).unwrap();
        assert_eq!(json["success"], true);
        assert_eq!(json["scanMethod"], "smart-psb-seeker");
        assert!(json["scanMs"].is_u64());
        assert_eq!(json["fileSizeBytes"], psb_bytes.len() as u64);
        assert_eq!(json["maxFileSizeGb"], 5);
        assert_eq!(json["supportsPsb"], true);
        assert_eq!(json["smartPsdSeeker"], true);
        assert_eq!(json["parallelWorkers"], 4);
        assert!(json["totalFonts"].as_u64().unwrap_or(0) >= 3);
    }

    // 2b. Verify manual design file inspection NEVER pollutes live open Adobe documents
    let pending_after_manual = ureq::get(&format!("{}/api/adobe/pending-activations", base))
        .call()
        .expect("GET /api/adobe/pending-activations failed");
    assert_eq!(pending_after_manual.status(), 200);
    let pending_json: serde_json::Value =
        serde_json::from_str(&pending_after_manual.into_string().unwrap()).unwrap();
    assert_eq!(
        pending_json["documents"]
            .as_array()
            .map(|a| a.len())
            .unwrap_or(99),
        0,
        "Manual design file scans must NOT appear under Live Open Adobe Documents"
    );

    // 3. Upload raw .psb bytes via POST /api/inspect-design-upload & /api/adobe/inspect
    for endpoint in ["/api/inspect-design-upload", "/api/adobe/inspect"] {
        let resp = ureq::post(&format!(
            "{}{}?fileName=uploaded_poster.psb&autoActivate=false",
            base, endpoint
        ))
        .set("Content-Type", "application/octet-stream")
        .send_bytes(&psb_bytes)
        .unwrap_or_else(|e| panic!("POST {} failed: {}", endpoint, e));
        assert_eq!(resp.status(), 200);
        let json: serde_json::Value = serde_json::from_str(&resp.into_string().unwrap()).unwrap();
        assert_eq!(json["success"], true);
        assert_eq!(json["fileName"], "uploaded_poster.psb");
        assert_eq!(json["scanMethod"], "smart-psb-seeker");
        assert!(json["scanMs"].is_u64());
        assert_eq!(json["fileSizeBytes"], psb_bytes.len() as u64);
        assert!(json["totalFonts"].as_u64().unwrap_or(0) >= 3);
    }

    let _ = std::fs::remove_dir_all(&temp_dir);
}
