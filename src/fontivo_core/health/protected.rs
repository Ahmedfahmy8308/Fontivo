use serde::{Deserialize, Serialize};

/// Ideal workstation target: ~200 Windows Core OS fonts + ~800 Essential Designer fonts = ~1,000.
pub const TARGET_TOTAL_WORKSTATION_FONTS: usize = 1000;
pub const ESSENTIAL_DESIGNER_TARGET_FONTS: usize = 800;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EssentialDesignerCategory {
    UiUx,
    GraphicBranding,
    MotionVideo,
    ArabicEssential,
    MonospaceDev,
}

impl EssentialDesignerCategory {
    pub const fn id(self) -> &'static str {
        match self {
            Self::UiUx => "ui_ux",
            Self::GraphicBranding => "graphic_branding",
            Self::MotionVideo => "motion_video",
            Self::ArabicEssential => "arabic_essential",
            Self::MonospaceDev => "monospace_dev",
        }
    }

    pub fn from_id(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().replace('-', "_").as_str() {
            "ui_ux" | "uiux" => Some(Self::UiUx),
            "graphic_branding" | "graphic" | "branding" => Some(Self::GraphicBranding),
            "motion_video" | "motion" | "video" => Some(Self::MotionVideo),
            "arabic_essential" | "arabic" => Some(Self::ArabicEssential),
            "monospace_dev" | "monospace" | "dev" => Some(Self::MonospaceDev),
            _ => None,
        }
    }

    pub const fn all() -> &'static [Self] {
        &[
            Self::UiUx,
            Self::GraphicBranding,
            Self::MotionVideo,
            Self::ArabicEssential,
            Self::MonospaceDev,
        ]
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EssentialDesignerCategoryInfo {
    pub id: String,
    pub name_en: String,
    pub name_ar: String,
    pub description_en: String,
    pub description_ar: String,
    pub estimated_fonts: usize,
    pub families: Vec<String>,
}

struct EssentialCategoryDef {
    category: EssentialDesignerCategory,
    name_en: &'static str,
    name_ar: &'static str,
    description_en: &'static str,
    description_ar: &'static str,
    estimated_fonts: usize,
    families: &'static [&'static str],
}

const ESSENTIAL_DESIGNER_DEFS: &[EssentialCategoryDef] = &[
    EssentialCategoryDef {
        category: EssentialDesignerCategory::UiUx,
        name_en: "UI/UX & Frontend",
        name_ar: "واجهات المستخدم وتطوير الويب",
        description_en: "High-legibility sans-serifs engineered for web apps, dashboards, Figma design systems, and crisp UI typography.",
        description_ar: "خطوط عصرية فائقة الوضوح لتصميم واجهات المستخدم، التطبيقات، لوحات التحكم، ومشاريع Figma والويب.",
        estimated_fonts: 180,
        families: &[
            "Inter",
            "Plus Jakarta Sans",
            "DM Sans",
            "Geist",
            "Roboto",
            "Open Sans",
            "Lato",
            "Work Sans",
            "Manrope",
            "Public Sans",
            "Instrument Sans",
            "Figtree",
            "Onest",
            "Urbanist",
            "Outfit",
            "Rubik",
            "Nunito Sans",
            "Mulish",
            "Albert Sans",
            "Be Vietnam Pro",
            "IBM Plex Sans",
            "Source Sans 3",
            "Noto Sans",
            "Atkinson Hyperlegible",
            "Lexend",
            "Cabin",
            "Karla",
            "Barlow",
            "Hind",
            "Heebo",
        ],
    },
    EssentialCategoryDef {
        category: EssentialDesignerCategory::GraphicBranding,
        name_en: "Graphic Design & Branding",
        name_ar: "الجرافيك والهويات البصرية",
        description_en: "Expressive geometric display sans and editorial serifs for visual identities, logos, posters, social media, and print.",
        description_ar: "خطوط احترافية للهويات البصرية، الشعارات، البوسترات، السوشيال ميديا، والمطبوعات الإعلانية والتحريرية.",
        estimated_fonts: 240,
        families: &[
            "Montserrat",
            "Poppins",
            "Raleway",
            "Space Grotesk",
            "Syne",
            "Sora",
            "Epilogue",
            "Red Hat Display",
            "Bricolage Grotesque",
            "Archivo",
            "Jost",
            "Quicksand",
            "Exo 2",
            "Titillium Web",
            "Prompt",
            "Kanit",
            "Chivo",
            "Commissioner",
            "Josefin Sans",
            "League Spartan",
            "Tenor Sans",
            "Marcellus",
            "Playfair Display",
            "Cormorant Garamond",
            "Fraunces",
            "Bodoni Moda",
            "Cinzel",
            "Libre Baskerville",
            "Merriweather",
            "Lora",
            "EB Garamond",
            "DM Serif Display",
            "Crimson Pro",
            "Source Serif 4",
            "Spectral",
            "Bitter",
            "Newsreader",
            "Prata",
            "Instrument Serif",
            "Abril Fatface",
        ],
    },
    EssentialCategoryDef {
        category: EssentialDesignerCategory::MotionVideo,
        name_en: "Motion Graphics & Video",
        name_ar: "المونتاج والموشن جرافيكس",
        description_en: "Bold condensed headlines, kinetic display faces, and kinetic scripts built for Premiere Pro, After Effects, and thumbnails.",
        description_ar: "خطوط عناوين قوية وواضحة ومميزة للمونتاج، الموشن جرافيكس، After Effects، وPremiere وصور المصغّرات.",
        estimated_fonts: 100,
        families: &[
            "Bebas Neue",
            "Oswald",
            "Anton",
            "Antonio",
            "Barlow Condensed",
            "Big Shoulders",
            "League Gothic",
            "Teko",
            "Staatliches",
            "Fjalla One",
            "Bungee",
            "Black Ops One",
            "Righteous",
            "Russo One",
            "Chakra Petch",
            "Montserrat Alternates",
            "Archivo Black",
            "Unbounded",
            "Dela Gothic One",
            "Secular One",
            "Alfa Slab One",
            "Paytone One",
            "Permanent Marker",
            "Pacifico",
            "Caveat",
        ],
    },
    EssentialCategoryDef {
        category: EssentialDesignerCategory::ArabicEssential,
        name_en: "Arabic Design & Typography",
        name_ar: "الخطوط العربية الأساسية للتصميم",
        description_en: "Curated modern Arabic Kufi, Naskh, Ruqaa, and editorial families for bilingual branding, social posts, and UI.",
        description_ar: "أهم الخطوط العربية الحديثة والكوفية والنسخية والرقعة للهويات البصرية، السوشيال ميديا، وتصميم الواجهات العربية.",
        estimated_fonts: 204,
        families: &[
            "IBM Plex Sans Arabic",
            "Cairo",
            "Tajawal",
            "Alexandria",
            "Readex Pro",
            "Noto Sans Arabic",
            "Noto Kufi Arabic",
            "Almarai",
            "Vazirmatn",
            "Changa",
            "El Messiri",
            "Mada",
            "Baloo Bhaijaan 2",
            "Zain",
            "Marhey",
            "Lalezar",
            "Rakkas",
            "Lemonada",
            "Kufam",
            "Aref Ruqaa",
            "Reem Kufi",
            "Reem Kufi Fun",
            "Gulzar",
            "Handjet",
            "Amiri",
            "Amiri Quran",
            "Scheherazade New",
            "Lateef",
            "Noto Naskh Arabic",
            "Harmattan",
            "Markazi Text",
            "Mirza",
            "Qahiri",
            "Katibeh",
        ],
    },
    EssentialCategoryDef {
        category: EssentialDesignerCategory::MonospaceDev,
        name_en: "Monospace & Tech HUD",
        name_ar: "خطوط البرمجة والبيانات التقنية",
        description_en: "Precision monospaced families with crisp ligatures for code editors, technical dashboards, sci-fi HUDs, and tabular data.",
        description_ar: "خطوط أحادية العرض عالية الدقة للبرمجة، المحررات، الواجهات التقنية، الجداول الرقمية، وموشن البيانات.",
        estimated_fonts: 76,
        families: &[
            "JetBrains Mono",
            "Fira Code",
            "IBM Plex Mono",
            "Geist Mono",
            "Roboto Mono",
            "Source Code Pro",
            "Space Mono",
            "Cascadia Code",
            "Inconsolata",
            "Share Tech Mono",
        ],
    },
];

/// Returns the 5 structured Essential Designer 800 categories with bilingual metadata and curated families.
pub fn get_essential_designer_categories() -> Vec<EssentialDesignerCategoryInfo> {
    ESSENTIAL_DESIGNER_DEFS
        .iter()
        .map(|def| EssentialDesignerCategoryInfo {
            id: def.category.id().to_string(),
            name_en: def.name_en.to_string(),
            name_ar: def.name_ar.to_string(),
            description_en: def.description_en.to_string(),
            description_ar: def.description_ar.to_string(),
            estimated_fonts: def.estimated_fonts,
            families: def.families.iter().map(|f| (*f).to_string()).collect(),
        })
        .collect()
}

/// Returns a flat list of all curated Essential Designer family names across the 5 categories.
pub fn essential_designer_family_names() -> Vec<&'static str> {
    let mut out = Vec::with_capacity(140);
    for def in ESSENTIAL_DESIGNER_DEFS {
        out.extend_from_slice(def.families);
    }
    out
}

fn has_duplicate_or_junk_marker(low_name: &str, low_fam: &str) -> bool {
    low_name.ends_with("_2")
        || low_name.ends_with("_3")
        || low_name.ends_with("_4")
        || low_name.ends_with(" (2)")
        || low_name.ends_with("__0")
        || low_name.contains("   ")
        || low_fam.contains("   ")
}

fn strip_bracketed_axes(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut depth = 0usize;
    for ch in raw.chars() {
        match ch {
            '[' => depth += 1,
            ']' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(ch),
            _ => {}
        }
    }
    out
}

fn normalize_family_words(raw: &str) -> String {
    let stripped = strip_bracketed_axes(&strip_registry_font_suffix(raw));
    let mut out = String::with_capacity(stripped.len());
    let mut prev_space = true;
    for ch in stripped.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_space = false;
        } else if !prev_space {
            out.push(' ');
            prev_space = true;
        }
    }
    out.trim().to_string()
}

fn compact_alnum(raw: &str) -> String {
    raw.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// Splits non-alphanumeric separators AND CamelCase boundaries into lowercase words
/// (e.g., `"QuicksandBookOblique-Regular"` -> `"quicksand book oblique regular"`,
/// `"BebasNeueBold"` -> `"bebas neue bold"`).
fn normalize_camel_case_words(raw: &str) -> String {
    let chars: Vec<char> = raw.chars().collect();
    let mut out = String::with_capacity(raw.len() + 8);
    let mut prev_space = true;

    for i in 0..chars.len() {
        let ch = chars[i];
        if !ch.is_ascii_alphanumeric() {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
            continue;
        }
        if !prev_space && ch.is_ascii_uppercase() && i > 0 {
            let prev = chars[i - 1];
            let next_is_lower = chars
                .get(i + 1)
                .map(|c| c.is_ascii_lowercase())
                .unwrap_or(false);
            if prev.is_ascii_lowercase() || (prev.is_ascii_uppercase() && next_is_lower) {
                out.push(' ');
            }
        }
        out.push(ch.to_ascii_lowercase());
        prev_space = false;
    }

    out.trim().to_string()
}

fn is_pure_style_suffix(remainder: &str) -> bool {
    let trimmed = remainder.trim();
    if trimmed.is_empty() {
        return true;
    }

    const STYLE_TOKENS: &[&str] = &[
        "thin",
        "hairline",
        "extralight",
        "ultralight",
        "xlight",
        "light",
        "semilight",
        "regular",
        "normal",
        "book",
        "roman",
        "medium",
        "med",
        "semibold",
        "demibold",
        "demi",
        "bold",
        "extrabold",
        "ultrabold",
        "xbold",
        "heavy",
        "black",
        "extra",
        "semi",
        "ultra",
        "italic",
        "ital",
        "oblique",
        "slanted",
        "upright",
        "variable",
        "variablefont",
        "var",
        "vf",
        "static",
        "opsz",
        "wght",
        "wdth",
        "slnt",
        "soft",
        "wonk",
        "hexp",
        "ytlc",
        "elgr",
        "elsh",
        "thinitalic",
        "extralightitalic",
        "ultralightitalic",
        "lightitalic",
        "semilightitalic",
        "regularitalic",
        "mediumitalic",
        "semibolditalic",
        "demibolditalic",
        "bolditalic",
        "extrabolditalic",
        "ultrabolditalic",
        "blackitalic",
        "heavyitalic",
        "100",
        "200",
        "300",
        "400",
        "500",
        "600",
        "700",
        "800",
        "900",
        "8pt",
        "9pt",
        "10pt",
        "11pt",
        "12pt",
        "14pt",
        "16pt",
        "18pt",
        "20pt",
        "24pt",
        "28pt",
        "32pt",
        "36pt",
        "48pt",
        "60pt",
        "72pt",
        "pt",
        "pl",
        "nf",
        "ttf",
        "otf",
        "ttc",
        "v1",
        "v2",
        "v3",
    ];

    trimmed
        .split_whitespace()
        .all(|tok| STYLE_TOKENS.contains(&tok))
}

fn candidate_matches_catalog_entry(
    candidate_raw: &str,
    alias_words: &str,
    alias_compact: &str,
) -> bool {
    let cleaned = strip_bracketed_axes(&strip_registry_font_suffix(candidate_raw));
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return false;
    }

    // 1. Word-normalized exact or style-suffixed prefix match
    let norm = normalize_family_words(trimmed);
    if norm == alias_words {
        return true;
    }
    if let Some(rest) = norm.strip_prefix(alias_words) {
        if rest.starts_with(' ') && is_pure_style_suffix(rest) {
            return true;
        }
    }

    // 2. Compact CamelCase filename stem match (e.g., "IBMPlexSansArabic-SemiBold", "DMSans-Bold")
    let stem_only = trimmed.rsplit(['\\', '/']).next().unwrap_or(trimmed);
    let stem_no_ext = if let Some((s, ext)) = stem_only.rsplit_once('.') {
        if matches!(
            ext.to_ascii_lowercase().as_str(),
            "ttf" | "otf" | "ttc" | "otc" | "woff" | "woff2"
        ) {
            s
        } else {
            stem_only
        }
    } else {
        stem_only
    };

    if compact_alnum(stem_no_ext) == alias_compact {
        return true;
    }

    if let Some((head, tail)) = stem_no_ext.split_once(['-', '_']) {
        if compact_alnum(head) == alias_compact {
            let tail_words = normalize_family_words(tail);
            if is_pure_style_suffix(&tail_words) {
                return true;
            }
        }
    }

    // 3. CamelCase glued OpenType/PostScript style names (e.g., "QuicksandBookOblique-Regular", "BebasNeueBold")
    let camel_words = normalize_camel_case_words(stem_no_ext);
    if camel_words == alias_words {
        return true;
    }
    if let Some(rest) = camel_words.strip_prefix(alias_words) {
        if rest.starts_with(' ') && is_pure_style_suffix(rest) {
            return true;
        }
    }

    false
}

/// Matches a font name / family against the curated Essential Designer 800 catalog,
/// using longest-match-first disambiguation so overlapping families (e.g. `Barlow` vs `Barlow Condensed`,
/// `Roboto` vs `Roboto Mono`, `IBM Plex Sans` vs `IBM Plex Sans Arabic`, `Archivo` vs `Archivo Black`)
/// always resolve to their exact canonical category and family.
pub fn match_essential_designer_family(
    name: &str,
    family: &str,
) -> Option<(&'static str, EssentialDesignerCategory)> {
    let low_name = name.trim().to_lowercase();
    let low_fam = family.trim().to_lowercase();
    if has_duplicate_or_junk_marker(&low_name, &low_fam) {
        return None;
    }

    // Build sorted candidate list once per static init: (match_alias, canonical_family, category)
    static MATCH_TABLE: std::sync::OnceLock<
        Vec<(String, String, &'static str, EssentialDesignerCategory)>,
    > = std::sync::OnceLock::new();
    let table = MATCH_TABLE.get_or_init(|| {
        let mut entries: Vec<(String, String, &'static str, EssentialDesignerCategory)> =
            Vec::with_capacity(144);
        for def in ESSENTIAL_DESIGNER_DEFS {
            for &fam in def.families {
                entries.push((
                    normalize_family_words(fam),
                    compact_alnum(fam),
                    fam,
                    def.category,
                ));
            }
        }
        // Safe spelling & historical Google Fonts rename aliases
        entries.push((
            normalize_family_words("Bricolage Grotesk"),
            compact_alnum("Bricolage Grotesk"),
            "Bricolage Grotesque",
            EssentialDesignerCategory::GraphicBranding,
        ));
        entries.push((
            normalize_family_words("Big Shoulders Display"),
            compact_alnum("Big Shoulders Display"),
            "Big Shoulders",
            EssentialDesignerCategory::MotionVideo,
        ));
        // Longest alias first prevents shorter prefixes from stealing longer subfamilies
        entries.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then_with(|| a.0.cmp(&b.0)));
        entries
    });

    // Longest catalog alias across BOTH family and name wins (prevents e.g. truncated
    // family="Archivo" from stealing name="Archivo Black Regular" away from "Archivo Black").
    for (alias_words, alias_compact, canonical, cat) in table {
        for candidate in [family, name] {
            if candidate.trim().is_empty() {
                continue;
            }
            if candidate_matches_catalog_entry(candidate, alias_words, alias_compact) {
                return Some((*canonical, *cat));
            }
        }
    }

    None
}

pub fn is_essential_creative_font(name: &str, family: &str) -> bool {
    let low_name = name.trim().to_lowercase();
    let low_fam = family.trim().to_lowercase();
    // Never preserve duplicate-numbered (_2, _3, (2)) or ALLTYPE/Corel numeric-pack fonts
    if has_duplicate_or_junk_marker(&low_name, &low_fam) {
        return false;
    }
    if match_essential_designer_family(name, family).is_some() {
        return true;
    }
    let tokens: Vec<String> = format!("{} {}", low_name, low_fam)
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != ' ')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let joined = format!(" {} ", tokens.join(" "));
    const CREATIVE_NAMES: &[&str] = &[
        // Global & Latin Essentials (Canva, Adobe PSD/AI, PDF, Social Media, Modern Web)
        "roboto",
        "open sans",
        "montserrat",
        "lato",
        "poppins",
        "inter",
        "oswald",
        "raleway",
        "playfair",
        "bebas",
        "nunito",
        "ubuntu",
        "merriweather",
        "pt sans",
        "pt serif",
        "lora",
        "rubik",
        "work sans",
        "fira sans",
        "fira code",
        "barlow",
        "quicksand",
        "source sans",
        "source serif",
        "source code",
        "mulish",
        "inconsolata",
        "cinzel",
        "anton",
        "comfortaa",
        "lobster",
        "pacifico",
        "dancing script",
        "caveat",
        "abril fatface",
        "zilla slab",
        "helvetica",
        "futura",
        "din",
        "proxima nova",
        "gotham",
        "bodoni",
        "didot",
        "baskerville",
        "avenir",
        "univers",
        "optima",
        "gill sans",
        "clarendon",
        "rockwell",
        "frutiger",
        "akzidenz",
        "eurostile",
        "trajan",
        "copperplate",
        "caslon",
        "avant garde",
        "myriad",
        "minion",
        "aller",
        "exo",
        "titillium",
        "cabin",
        "karla",
        "dm sans",
        "dm serif",
        "space grotesk",
        "syne",
        "clash display",
        "general sans",
        "satoshi",
        "cabinet grotesk",
        "zodiak",
        "plus jakarta sans",
        "manrope",
        "outfit",
        "lexend",
        "red hat",
        "urbanist",
        "alegreya",
        "spectral",
        "cormorant",
        "bitter",
        "eb garamond",
        "libre baskerville",
        "cinzel decorative",
        "shadows into light",
        "amatic",
        "satisfy",
        "great vibes",
        "alex brush",
        "sacramento",
        "yellowtail",
        "courgette",
        "kaushan",
        "cookie",
        "parisienne",
        "allura",
        "marck script",
        "tangerine",
        "league spartan",
        "league gothic",
        "biko",
        "arimo",
        "cousine",
        "tinos",
        "noto sans",
        "noto serif",
        "vollkorn",
        "josefin sans",
        "staatliches",
        "teko",
        "righteous",
        "fredoka",
        "questrial",
        "bungee",
        "monoton",
        "russo one",
        "audiowide",
        "orbitron",
        // Commercial Apple / Adobe / Studio Essentials
        "sf pro",
        "sf compact",
        "sf mono",
        "new york",
        "adobe arabic",
        "adobe naskh",
        "bricolage grotesk",
        "bricolage grotesque",
        // Arabic Essentials (Social Media, Canva, Branding, Print, PSD/AI, PDF)
        "cairo",
        "tajawal",
        "almarai",
        "el messiri",
        "amiri",
        "changa",
        "alexandria",
        "readex pro",
        "ibm plex sans arabic",
        "noto sans arabic",
        "noto kufi arabic",
        "noto naskh arabic",
        "lateef",
        "reem kufi",
        "mada",
        "katibeh",
        "lalezar",
        "harmattan",
        "aref ruqaa",
        "mirza",
        "scheherazade",
        "kufam",
        "alhurra",
        "ge ss",
        "ff shamel",
        "shamel",
        "ping ar",
        "din next",
        "sakkal",
        "hacen",
        "sultan",
        "aljazeera",
        "alarabiya",
        "al-arabiya",
        "droid arabic kufi",
        "droid arabic naskh",
        "dubai",
        "boutros",
        "al-watan",
        "al-ahram",
        "kacst",
        "tharwat",
        "farsi simple",
        "diwani",
        "farisi",
        "koufi",
        "ruqaa",
        "naskh",
        "kassb",
        "hayah",
        "deco",
        "neo sans arabic",
        "frutiger arabic",
        "helvetica arabic",
        "dg ",
        "abdo",
        "midan",
        "fannaan",
        "motken",
        "basmalah",
        "lotus",
        "badie",
        "beirut",
        "baghdad",
        "damascus",
        "kufi-standard",
        "kufi",
        "bukra",
        "thuluth",
        "waseem",
        "nadine",
    ];
    CREATIVE_NAMES.iter().any(|k| {
        let needle = format!(" {} ", k.trim());
        joined.contains(&needle) || low_fam == *k || low_fam.starts_with(&format!("{} ", k.trim()))
    })
}

pub fn strip_registry_font_suffix(raw: &str) -> String {
    let mut s = raw.trim().to_string();
    for suffix in [
        " (TrueType & OpenType)",
        " (TrueType)",
        " (OpenType)",
        " (All types)",
    ] {
        if s.len() > suffix.len() {
            let split_idx = s.len() - suffix.len();
            if s.is_char_boundary(split_idx) && s[split_idx..].eq_ignore_ascii_case(suffix) {
                s.truncate(split_idx);
                s = s.trim().to_string();
                break;
            }
        }
    }
    s
}

/// Explicit, validated protected Windows system font check.
/// Uses exact filename matching AND exact normalized name/family matching (never substring `.contains()`),
/// ensuring core system fonts like `courbd.ttf`, `trebucbd.ttf`, `segmdl2.ttf`, and `SegoeIcons.ttf`
/// are ALWAYS protected while duplicate/non-system fonts like `MARLETT_2.TTF` or `103 Tahoma.ttf` are NOT.
pub fn is_protected_system_font(name: &str, family: &str, path: &str) -> bool {
    const PROTECTED_SYSTEM_FONT_FILES: &[&str] = &[
        // Segoe UI & Windows Icons
        "segoeui.ttf",
        "segoeuib.ttf",
        "segoeuii.ttf",
        "segoeuiz.ttf",
        "segoeuil.ttf",
        "seguili.ttf",
        "segoeuisl.ttf",
        "seguisli.ttf",
        "seguisb.ttf",
        "seguisbi.ttf",
        "seguibl.ttf",
        "seguibli.ttf",
        "seguiemj.ttf",
        "seguihis.ttf",
        "seguisym.ttf",
        "seguivar.ttf",
        "segmdl2.ttf",
        "segoeicons.ttf",
        "segoepr.ttf",
        "segoeprb.ttf",
        "segoesc.ttf",
        "segoescb.ttf",
        "holomdl2.ttf",
        "cascadiacode.ttf",
        "cascadiamono.ttf",
        "sansserifcollection.ttf",
        // Marlett & Core UI + Windows Legacy/Regional Raster System Fonts (.FON)
        "marlett.ttf",
        "micross.ttf",
        "lucon.ttf",
        "l_10646.ttf",
        "wingding.ttf",
        "webdings.ttf",
        "symbol.ttf",
        "modern.fon",
        "roman.fon",
        "script.fon",
        "sserife.fon",
        "sseriff.fon",
        "serife.fon",
        "seriff.fon",
        "coure.fon",
        "courf.fon",
        "coue1252.fon",
        "coue1255.fon",
        "coue1256.fon",
        "coue1257.fon",
        "couf1252.fon",
        "couf1255.fon",
        "couf1256.fon",
        "couf1257.fon",
        "sere1252.fon",
        "sere1255.fon",
        "sere1256.fon",
        "sere1257.fon",
        "serf1252.fon",
        "serf1255.fon",
        "serf1256.fon",
        "serf1257.fon",
        "ssee1252.fon",
        "ssee1255.fon",
        "ssee1256.fon",
        "ssee1257.fon",
        "ssef1252.fon",
        "ssef1255.fon",
        "ssef1256.fon",
        "ssef1257.fon",
        "smalle.fon",
        "smallf.fon",
        "smae1252.fon",
        "smae1255.fon",
        "smae1256.fon",
        "smaf1252.fon",
        "smaf1255.fon",
        "smaf1256.fon",
        "dosapp.fon",
        "vgasys.fon",
        "vgafix.fon",
        "vgaoem.fon",
        "8514fix.fon",
        "8514oem.fon",
        "8514sys.fon",
        // Arial
        "arial.ttf",
        "arialbd.ttf",
        "ariali.ttf",
        "arialbi.ttf",
        "ariblk.ttf",
        "arialn.ttf",
        "arialnb.ttf",
        "arialni.ttf",
        "arialnbi.ttf",
        // Tahoma
        "tahoma.ttf",
        "tahomabd.ttf",
        // Times New Roman
        "times.ttf",
        "timesbd.ttf",
        "timesi.ttf",
        "timesbi.ttf",
        // Courier New
        "cour.ttf",
        "courbd.ttf",
        "couri.ttf",
        "courbi.ttf",
        // Calibri
        "calibri.ttf",
        "calibrib.ttf",
        "calibrii.ttf",
        "calibriz.ttf",
        "calibril.ttf",
        "calibrili.ttf",
        // Cambria
        "cambria.ttc",
        "cambriab.ttf",
        "cambriai.ttf",
        "cambriaz.ttf",
        // Consolas
        "consola.ttf",
        "consolab.ttf",
        "consolai.ttf",
        "consolaz.ttf",
        // Trebuchet MS
        "trebuc.ttf",
        "trebucbd.ttf",
        "trebucit.ttf",
        "trebucbi.ttf",
        // Verdana
        "verdana.ttf",
        "verdanab.ttf",
        "verdanai.ttf",
        "verdanaz.ttf",
        // Georgia
        "georgia.ttf",
        "georgiab.ttf",
        "georgiai.ttf",
        "georgiaz.ttf",
        // Comic Sans MS & Impact
        "comic.ttf",
        "comicbd.ttf",
        "comici.ttf",
        "comicz.ttf",
        "impact.ttf",
        // Classic Office / Windows UI
        "pala.ttf",
        "palab.ttf",
        "palai.ttf",
        "palabi.ttf",
        "framd.ttf",
        "framdit.ttf",
        "gothic.ttf",
        "gothicb.ttf",
        "gothici.ttf",
        "gothicbi.ttf",
        "gara.ttf",
        "garabd.ttf",
        "garait.ttf",
        "bkant.ttf",
        "antquab.ttf",
        "antquabi.ttf",
        "antquai.ttf",
        "candara.ttf",
        "candarab.ttf",
        "candarai.ttf",
        "candaraz.ttf",
        "candaral.ttf",
        "candarali.ttf",
        "constan.ttf",
        "constanb.ttf",
        "constani.ttf",
        "constanz.ttf",
        "corbel.ttf",
        "corbelb.ttf",
        "corbeli.ttf",
        "corbelz.ttf",
        "corbell.ttf",
        "corbelli.ttf",
        "gabriola.ttf",
        "inkfree.ttf",
        "sitka.ttc",
        "sitkavf.ttf",
        "bahnschrift.ttf",
        "sylfaen.ttf",
        // Pan-Unicode & International System Fonts
        "nirmala.ttf",
        "nirmalab.ttf",
        "nirmalas.ttf",
        "nirmala.ttc",
        "gadugi.ttf",
        "gadugib.ttf",
        "ebrima.ttf",
        "ebrimabd.ttf",
        "javatext.ttf",
        "himalaya.ttf",
        "monbaiti.ttf",
        "mvboli.ttf",
        "mmrtext.ttf",
        "mmrtextb.ttf",
        "leelawui.ttf",
        "leelawdb.ttf",
        "leelauib.ttf",
        "leelawsl.ttf",
        "malgun.ttf",
        "malgunbd.ttf",
        "malgunsl.ttf",
        "meiryo.ttc",
        "meiryob.ttc",
        "msgothic.ttc",
        "msmincho.ttc",
        "yugothr.ttc",
        "yugothb.ttc",
        "yugothl.ttc",
        "yugothm.ttc",
        "simsun.ttc",
        "simsunb.ttf",
        "simsunextg.ttf",
        "simhei.ttf",
        "gulim.ttc",
        "batang.ttc",
        "mingliu.ttc",
        "mingliub.ttc",
        "msjh.ttc",
        "msjhbd.ttc",
        "msjhl.ttc",
        "msyh.ttc",
        "msyhbd.ttc",
        "msyhl.ttc",
        "deng.ttf",
        "dengb.ttf",
        "dengl.ttf",
        "simkai.ttf",
        "simfang.ttf",
        "ntailu.ttf",
        "ntailub.ttf",
        "phagspa.ttf",
        "phagspab.ttf",
        "taile.ttf",
        "taileb.ttf",
        "msyi.ttf",
        "msuighur.ttf",
        "msuighub.ttf",
        "aldhabi.ttf",
        "andlso.ttf",
        "arabtype.ttf",
        "simpo.ttf",
        "simpbdo.ttf",
        "simpfxo.ttf",
        "trado.ttf",
        "tradbdo.ttf",
        "majalla.ttf",
        "majallab.ttf",
        "urdtype.ttf",
        "urdtypeb.ttf",
        "khmerui.ttf",
        "khmeruib.ttf",
        "laoui.ttf",
        "laouib.ttf",
        "kavivanar.ttf",
    ];

    const PROTECTED_SYSTEM_FONT_NAMES: &[&str] = &[
        "segoe ui",
        "segoe ui bold",
        "segoe ui italic",
        "segoe ui bold italic",
        "segoe ui light",
        "segoe ui light italic",
        "segoe ui semilight",
        "segoe ui semilight italic",
        "segoe ui semibold",
        "segoe ui semibold italic",
        "segoe ui black",
        "segoe ui black italic",
        "segoe ui emoji",
        "segoe ui historic",
        "segoe ui symbol",
        "segoe ui variable",
        "segoe mdl2 assets",
        "segoe fluent icons",
        "segoe print",
        "segoe print bold",
        "segoe script",
        "segoe script bold",
        "hololens mdl2 assets",
        "cascadia code",
        "cascadia mono",
        "sans serif collection",
        "sansserifcollection",
        "marlett",
        "microsoft sans serif",
        "ms sans serif",
        "ms serif",
        "courier 10,12,15",
        "courier 10,12,15 (120)",
        "ms serif 8,10,12,14,18,24",
        "ms serif 8,10,12,14,18,24 (120)",
        "ms sans serif 8,10,12,14,18,24",
        "ms sans serif 8,10,12,14,18,24 (120)",
        "small fonts",
        "small fonts (120)",
        "terminal",
        "fixedsys",
        "system",
        "modern",
        "roman",
        "script",
        "ms gothic",
        "ms ui gothic",
        "ms pgothic",
        "ms gothic & ms ui gothic & ms pgothic",
        "ms mincho",
        "ms pmincho",
        "ms mincho & ms pmincho",
        "simsun-extg",
        "leelauib",
        "lucida console",
        "lucida sans unicode",
        "wingdings",
        "webdings",
        "symbol",
        "arial",
        "arial bold",
        "arial italic",
        "arial bold italic",
        "arial black",
        "arial narrow",
        "arial narrow bold",
        "arial narrow italic",
        "arial narrow bold italic",
        "tahoma",
        "tahoma bold",
        "times new roman",
        "times new roman bold",
        "times new roman italic",
        "times new roman bold italic",
        "courier new",
        "courier new bold",
        "courier new italic",
        "courier new bold italic",
        "calibri",
        "calibri bold",
        "calibri italic",
        "calibri bold italic",
        "calibri light",
        "calibri light italic",
        "cambria",
        "cambria bold",
        "cambria italic",
        "cambria bold italic",
        "cambria math",
        "consolas",
        "consolas bold",
        "consolas italic",
        "consolas bold italic",
        "trebuchet ms",
        "trebuchet ms bold",
        "trebuchet ms italic",
        "trebuchet ms bold italic",
        "verdana",
        "verdana bold",
        "verdana italic",
        "verdana bold italic",
        "georgia",
        "georgia bold",
        "georgia italic",
        "georgia bold italic",
        "comic sans ms",
        "comic sans ms bold",
        "comic sans ms italic",
        "comic sans ms bold italic",
        "impact",
        "palatino linotype",
        "palatino linotype bold",
        "palatino linotype italic",
        "palatino linotype bold italic",
        "franklin gothic medium",
        "franklin gothic medium italic",
        "century gothic",
        "century gothic bold",
        "century gothic italic",
        "century gothic bold italic",
        "garamond",
        "garamond bold",
        "garamond italic",
        "book antiqua",
        "book antiqua bold",
        "book antiqua italic",
        "book antiqua bold italic",
        "candara",
        "candara bold",
        "candara italic",
        "candara bold italic",
        "candara light",
        "candara light italic",
        "constantia",
        "constantia bold",
        "constantia italic",
        "constantia bold italic",
        "corbel",
        "corbel bold",
        "corbel italic",
        "corbel bold italic",
        "corbel light",
        "corbel light italic",
        "gabriola",
        "ink free",
        "sitka",
        "sitka text",
        "sitka small",
        "sitka display",
        "sitka heading",
        "sitka subheading",
        "sitka banner",
        "bahnschrift",
        "sylfaen",
        "nirmala ui",
        "nirmala ui bold",
        "nirmala ui semilight",
        "gadugi",
        "gadugi bold",
        "ebrima",
        "ebrima bold",
        "javanese text",
        "microsoft himalaya",
        "mongolian baiti",
        "mv boli",
        "myanmar text",
        "leelawadee",
        "leelawadee ui",
        "leelawadee ui bold",
        "leelawadee ui semilight",
        "malgun gothic",
        "malgun gothic bold",
        "malgun gothic semilight",
        "meiryo",
        "meiryo bold",
        "meiryo ui",
        "meiryo ui bold",
        "yu gothic",
        "yu gothic bold",
        "yu gothic light",
        "yu gothic medium",
        "yu gothic ui",
        "simsun",
        "nsimsun",
        "simsun-extb",
        "simhei",
        "gulim",
        "dotum",
        "batang",
        "mingliu",
        "pmingliu",
        "mingliu_hkscs",
        "mingliu-extb",
        "microsoft jhenghei",
        "microsoft jhenghei bold",
        "microsoft jhenghei light",
        "microsoft jhenghei ui",
        "microsoft yahei",
        "microsoft yahei bold",
        "microsoft yahei light",
        "microsoft yahei ui",
        "dengxian",
        "dengxian bold",
        "dengxian light",
        "kaiti",
        "fangsong",
        "microsoft new tai lue",
        "microsoft new tai lue bold",
        "microsoft phagspa",
        "microsoft phagspa bold",
        "microsoft tai le",
        "microsoft tai le bold",
        "microsoft yi baiti",
        "microsoft uighur",
        "microsoft uighur bold",
        "aldhabi",
        "andalus",
        "arabic typesetting",
        "simplified arabic",
        "simplified arabic bold",
        "simplified arabic fixed",
        "traditional arabic",
        "traditional arabic bold",
        "sakkal majalla",
        "sakkal majalla bold",
        "urdu typesetting",
        "urdu typesetting bold",
        "khmer ui",
        "khmer ui bold",
        "lao ui",
        "lao ui bold",
        "kavivanar",
    ];

    let path_trim = path.trim();
    if !path_trim.is_empty() {
        let fname = path_trim
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or(path_trim)
            .trim()
            .to_ascii_lowercase();
        if PROTECTED_SYSTEM_FONT_FILES.contains(&fname.as_str()) {
            return true;
        }
        if fname.ends_with(".fon") && !fname.contains('_') {
            const SYSTEM_FON_PREFIXES: &[&str] = &[
                "coue", "couf", "coure", "courf", "sere", "serf", "ssee", "ssef", "smae", "smaf",
                "dosapp", "vga", "8514", "ega", "cga",
            ];
            if SYSTEM_FON_PREFIXES
                .iter()
                .any(|prefix| fname.starts_with(prefix))
            {
                return true;
            }
        }
    }

    let clean_name = strip_registry_font_suffix(name).to_ascii_lowercase();
    let clean_family = strip_registry_font_suffix(family).to_ascii_lowercase();

    let matches_stem = |s: &str| -> bool {
        if s.is_empty() {
            return false;
        }
        PROTECTED_SYSTEM_FONT_FILES.iter().any(|f| {
            f.rsplit_once('.')
                .map(|(stem, _)| stem == s)
                .unwrap_or(false)
        })
    };

    PROTECTED_SYSTEM_FONT_NAMES.contains(&clean_name.as_str())
        || PROTECTED_SYSTEM_FONT_NAMES.contains(&clean_family.as_str())
        || matches_stem(&clean_name)
        || matches_stem(&clean_family)
}

pub fn is_core_font(name: &str, family: &str) -> bool {
    is_protected_system_font(name, family, "")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn test_essential_designer_catalog_structure_and_counts() {
        let categories = get_essential_designer_categories();
        assert_eq!(
            categories.len(),
            5,
            "Expected exactly 5 structured categories"
        );

        let expected_ids = [
            "ui_ux",
            "graphic_branding",
            "motion_video",
            "arabic_essential",
            "monospace_dev",
        ];
        for (cat, expected_id) in categories.iter().zip(expected_ids.iter()) {
            assert_eq!(cat.id, *expected_id);
            assert!(!cat.name_en.is_empty());
            assert!(!cat.name_ar.is_empty());
            assert!(!cat.description_en.is_empty());
            assert!(!cat.description_ar.is_empty());
            assert!(!cat.families.is_empty());
            assert!(cat.estimated_fonts > 0);
        }

        let total_estimated: usize = categories.iter().map(|c| c.estimated_fonts).sum();
        assert_eq!(total_estimated, ESSENTIAL_DESIGNER_TARGET_FONTS);

        let all_names = essential_designer_family_names();
        assert!(
            all_names.len() >= 135,
            "Catalog should contain ~135+ curated families, found {}",
            all_names.len()
        );

        // Verify zero duplicate family names across all 5 categories
        let mut seen = HashSet::new();
        for name in &all_names {
            assert!(
                seen.insert(name.to_ascii_lowercase()),
                "Duplicate family '{}' in Essential Designer catalog",
                name
            );
        }

        // Verify camelCase serialization matches UI contract
        let serialized = serde_json::to_value(&categories[0]).expect("serialize category");
        assert!(serialized.get("id").is_some());
        assert!(serialized.get("nameEn").is_some());
        assert!(serialized.get("nameAr").is_some());
        assert!(serialized.get("descriptionEn").is_some());
        assert!(serialized.get("descriptionAr").is_some());
        assert!(serialized.get("estimatedFonts").is_some());
        assert!(serialized.get("families").is_some());
    }

    #[test]
    fn test_all_essential_designer_and_commercial_fonts_protected() {
        // Every single curated Essential Designer family MUST be protected by is_essential_creative_font
        for fam in essential_designer_family_names() {
            assert!(
                is_essential_creative_font(&format!("{} Regular", fam), fam),
                "Essential Designer family '{}' must be recognized by is_essential_creative_font",
                fam
            );
        }

        // Commercial creative studio fonts MUST remain protected
        let commercial = [
            ("GE SS Two Medium", "GE SS"),
            ("FF Shamel Family Sans One Bold", "FF Shamel"),
            ("Ping AR + LT Bold", "Ping AR"),
            ("Boutros News H1", "Boutros"),
            ("DIN Next LT Arabic Regular", "DIN Next"),
            ("Avenir Next Demi Bold", "Avenir"),
            ("Helvetica Neue Bold", "Helvetica"),
            ("Futura PT Medium", "Futura"),
            ("Gotham Bold", "Gotham"),
            ("Proxima Nova SemiBold", "Proxima Nova"),
            ("Frutiger LT Arabic 55 Roman", "Frutiger"),
            ("SF Pro Display Semibold", "SF Pro"),
            ("Adobe Arabic Regular", "Adobe Arabic"),
            ("Myriad Pro Regular", "Myriad"),
            ("Satoshi Bold", "Satoshi"),
            ("Cabinet Grotesk Medium", "Cabinet Grotesk"),
            ("General Sans Regular", "General Sans"),
            ("Clash Display Semibold", "Clash Display"),
            ("Zodiak Regular", "Zodiak"),
        ];
        for (name, fam) in commercial {
            assert!(
                is_essential_creative_font(name, fam),
                "Commercial font '{}' / '{}' must remain protected",
                name,
                fam
            );
        }

        // Duplicate-numbered and junk fonts must NEVER be preserved
        assert!(!is_essential_creative_font("Inter_2", "Inter"));
        assert!(!is_essential_creative_font("Cairo (2)", "Cairo"));
        assert!(!is_essential_creative_font(
            "XyZRandomFont123",
            "XyZRandomFont123"
        ));
    }

    #[test]
    fn test_match_essential_designer_disambiguation() {
        // Overlapping prefixes must resolve to exact canonical family and category
        assert_eq!(
            match_essential_designer_family("Barlow Condensed Bold (TrueType)", "Barlow Condensed"),
            Some(("Barlow Condensed", EssentialDesignerCategory::MotionVideo))
        );
        assert_eq!(
            match_essential_designer_family("Barlow SemiBold (TrueType)", "Barlow"),
            Some(("Barlow", EssentialDesignerCategory::UiUx))
        );
        assert_eq!(
            match_essential_designer_family("Roboto Mono Bold", "Roboto Mono"),
            Some(("Roboto Mono", EssentialDesignerCategory::MonospaceDev))
        );
        assert_eq!(
            match_essential_designer_family("Roboto Regular", "Roboto"),
            Some(("Roboto", EssentialDesignerCategory::UiUx))
        );
        assert_eq!(
            match_essential_designer_family(
                "IBM Plex Sans Arabic SemiBold",
                "IBM Plex Sans Arabic"
            ),
            Some((
                "IBM Plex Sans Arabic",
                EssentialDesignerCategory::ArabicEssential
            ))
        );
        assert_eq!(
            match_essential_designer_family("IBMPlexSansArabic-Bold.ttf", ""),
            Some((
                "IBM Plex Sans Arabic",
                EssentialDesignerCategory::ArabicEssential
            ))
        );
        assert_eq!(
            match_essential_designer_family("IBM Plex Mono Regular", "IBM Plex Mono"),
            Some(("IBM Plex Mono", EssentialDesignerCategory::MonospaceDev))
        );
        assert_eq!(
            match_essential_designer_family("IBM Plex Sans Medium", "IBM Plex Sans"),
            Some(("IBM Plex Sans", EssentialDesignerCategory::UiUx))
        );
        assert_eq!(
            match_essential_designer_family("Archivo Black Regular", "Archivo Black"),
            Some(("Archivo Black", EssentialDesignerCategory::MotionVideo))
        );
        // Even if Windows registry family was truncated to "Archivo", full name still resolves to "Archivo Black"
        assert_eq!(
            match_essential_designer_family("Archivo Black Regular", "Archivo"),
            Some(("Archivo Black", EssentialDesignerCategory::MotionVideo))
        );
        // Glued CamelCase OpenType registry names must resolve accurately
        assert_eq!(
            match_essential_designer_family(
                "QuicksandBookOblique-Regular (OpenType)",
                "QuicksandBookOblique-Regular"
            ),
            Some(("Quicksand", EssentialDesignerCategory::GraphicBranding))
        );
        assert_eq!(
            match_essential_designer_family("BebasNeueBold (OpenType)", "BebasNeueBold"),
            Some(("Bebas Neue", EssentialDesignerCategory::MotionVideo))
        );
        // Historical "Big Shoulders Display" alias resolves cleanly to canonical "Big Shoulders"
        assert_eq!(
            match_essential_designer_family(
                "Big Shoulders Display Regular (TrueType)",
                "Big Shoulders Display"
            ),
            Some(("Big Shoulders", EssentialDesignerCategory::MotionVideo))
        );
        assert_eq!(
            match_essential_designer_family("Big Shoulders Bold (TrueType)", "Big Shoulders"),
            Some(("Big Shoulders", EssentialDesignerCategory::MotionVideo))
        );
        assert_eq!(
            match_essential_designer_family("Montserrat Alternates Bold", "Montserrat Alternates"),
            Some((
                "Montserrat Alternates",
                EssentialDesignerCategory::MotionVideo
            ))
        );
        assert_eq!(
            match_essential_designer_family("Amiri Quran Regular", "Amiri Quran"),
            Some(("Amiri Quran", EssentialDesignerCategory::ArabicEssential))
        );
        assert_eq!(
            match_essential_designer_family("Reem Kufi Fun Bold", "Reem Kufi Fun"),
            Some(("Reem Kufi Fun", EssentialDesignerCategory::ArabicEssential))
        );
        assert_eq!(
            match_essential_designer_family("Antonio Bold", "Antonio"),
            Some(("Antonio", EssentialDesignerCategory::MotionVideo))
        );
        assert_eq!(
            match_essential_designer_family("Bricolage Grotesk Bold", "Bricolage Grotesk"),
            Some((
                "Bricolage Grotesque",
                EssentialDesignerCategory::GraphicBranding
            ))
        );
        assert_eq!(
            match_essential_designer_family("PlusJakartaSans[wght].ttf", ""),
            Some(("Plus Jakarta Sans", EssentialDesignerCategory::UiUx))
        );

        // Unrelated substrings must NOT false-match
        assert_eq!(
            match_essential_designer_family("Teleprinter", "Teleprinter"),
            None
        );
        assert_eq!(
            match_essential_designer_family("A Soraya", "A Soraya"),
            None
        );
        assert_eq!(
            match_essential_designer_family("AM-ZAIN ORIGINAL", "AM-ZAIN ORIGINAL"),
            None
        );
        assert_eq!(
            match_essential_designer_family("Florana_Initials", "Florana_Initials"),
            None
        );
        assert_eq!(
            match_essential_designer_family("Roboto Slab Bold", "Roboto Slab"),
            None
        );
    }
}
