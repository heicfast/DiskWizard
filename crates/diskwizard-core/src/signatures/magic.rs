//! The dual magic-key registry port — the reference's carve dispatch keyed
//! on the candidate's first bytes (T17-c, PORT-MATRIX §3c).
//!
//! Corpus citations:
//! - The registry builder `FUN_180004320` @ RAWSearchDLL_decompiled.c
//!   :2517-2918 installs TWO key families into one registry
//!   (`raw-dual-registry--u16-magic-keys.md` §1, §4): u32 4CC keys and
//!   u16 first-2-bytes keys (LE). Both chain to `IRawFileAnalyser`
//!   implementations; chains allow multiple analysers per key.
//! - The u32 table (§3 of `rawsearchdll--analyser-registry-census.md`,
//!   "70 unique keys"): keys are LE DWORDs of the file's first 4 bytes.
//! - The u16 table (§2 of the dual-registry doc, "39 entries decoded"):
//!   LE u16 of the file's first 2 bytes.
//! - Analyser numeric IDs: dual-registry §3 + granular-batch1 §5 — the
//!   per-format type-IDs at `*(u32*)(obj+4)`.
//!
//! Consult order: "the carve dispatch tries the u16 magic-key first
//! (cheap) then falls through to the 4CC table and signature DB" — the
//! two-table part is [CODE], the ORDER is [INFERRED] in the corpus (D22).
//! The magic-key registry is consulted FIRST overall — the JSON signs
//! serve extensions without dedicated analysers (census §5).
//!
//! The port is the DATA + DISPATCH (identification); the 106 analyser
//! classes' carving walkers are P3 (ROADMAP carving item) — only the 8
//! grammar validators documented in REF-SIGNATURES §4 are ported (validate).

/// One u32 4CC registry binding.
pub struct Magic32 {
    /// The registry key: the file's first 4 bytes read as a little-endian
    /// u32 (census §3: "keys are LE DWORDs of the first 4 bytes").
    pub key: u32,
    /// The on-disk magic bytes (the key's LE memory image) — display form.
    pub magic: &'static [u8],
    /// The format the chain carves.
    pub format: &'static str,
    /// The analyser chain (census §3's "verified examples" column; empty
    /// where the census marks the chain ambiguous "—").
    pub chain: &'static str,
    /// The numeric format/type ID where the corpus documents one
    /// (dual-registry §3, granular-batch1 §5).
    pub type_id: Option<u32>,
}

/// The u32 4CC magic-key table — every fully-spelled key in the census §3
/// table, byte-decoded (65 attributed keys + the 4 numeric structural
/// keys; the census's trailing "... numeric row" is open-ended — D22
/// records the count reconciliation against the "70 unique keys" claim).
pub static MAGIC_KEYS_32: &[Magic32] = &[
    // JPEG — 4 magics → the JPG std::map dispatch (census row 1).
    Magic32 {
        key: 0xe0ffd8ff,
        magic: b"\xff\xd8\xff\xe0",
        format: "JPEG (JFIF)",
        chain: "JPG std::map dispatch",
        type_id: None,
    },
    Magic32 {
        key: 0xe1ffd8ff,
        magic: b"\xff\xd8\xff\xe1",
        format: "JPEG (EXIF)",
        chain: "JPG std::map dispatch",
        type_id: None,
    },
    Magic32 {
        key: 0xdbffd8ff,
        magic: b"\xff\xd8\xff\xdb",
        format: "JPEG (quantization-reset)",
        chain: "JPG std::map dispatch",
        type_id: None,
    },
    Magic32 {
        key: 0xeeffd8ff,
        magic: b"\xff\xd8\xff\xee",
        format: "JPEG (Photoshop)",
        chain: "JPG std::map dispatch",
        type_id: None,
    },
    Magic32 {
        key: 0x46445025,
        magic: b"%PDF",
        format: "PDF",
        chain: "BruteForce::PdfAnalyzer",
        type_id: None,
    },
    Magic32 {
        key: 0x2a004d4d,
        magic: b"MM\x00*",
        format: "TIFF (big-endian)",
        chain: "BruteForce::TiffAnalyzer",
        type_id: None,
    },
    Magic32 {
        key: 0x002a4949,
        magic: b"II*\x00",
        format: "TIFF (little-endian)",
        chain: "BruteForce::TiffAnalyzer",
        type_id: None,
    },
    Magic32 {
        key: 0x00554949,
        magic: b"IIU\x00",
        format: "TIFF (TIFF/EP)",
        chain: "BruteForce::TiffAnalyzer",
        type_id: None,
    },
    Magic32 {
        key: 0x4f524949,
        magic: b"IIRO",
        format: "Olympus ORF",
        chain: "camera-RAW chain",
        type_id: None,
    },
    Magic32 {
        key: 0x53524949,
        magic: b"IIRS",
        format: "Olympus ORF",
        chain: "camera-RAW chain",
        type_id: None,
    },
    Magic32 {
        key: 0x524f4d4d,
        magic: b"MMOR",
        format: "Olympus ORF",
        chain: "camera-RAW chain",
        type_id: None,
    },
    Magic32 {
        key: 0x494a5546,
        magic: b"FUJI",
        format: "Fujifilm RAF",
        chain: "camera-RAW chain",
        type_id: None,
    },
    Magic32 {
        key: 0x001a4949,
        magic: b"II\x1a\x00",
        format: "Minolta MRW",
        chain: "FileMRWAnalyser",
        type_id: None,
    },
    Magic32 {
        key: 0x001a4d4d,
        magic: b"MM\x1a\x00",
        format: "Minolta MRW",
        chain: "FileMRWAnalyser",
        type_id: None,
    },
    Magic32 {
        key: 0x31685a42,
        magic: b"BZh1",
        format: "bzip2 stream (DMG payload)",
        chain: "Brance::DMGAnalyser → FileDMGAnalyser",
        type_id: None,
    },
    Magic32 {
        key: 0x62564f46,
        magic: b"FOVb",
        format: "Foveon/Sigma X3F",
        chain: "Brance::X3FAnalyser → FileX3FAnalyser",
        type_id: None,
    },
    Magic32 {
        key: 0x6d783f3c,
        magic: b"<?xm",
        format: "XML",
        chain: "HTML/SVG chain",
        type_id: None,
    },
    Magic32 {
        key: 0x3cbfbbef,
        magic: b"\xef\xbb\xbf<",
        format: "XML (UTF-8 BOM)",
        chain: "HTML/SVG chain",
        type_id: None,
    },
    Magic32 {
        key: 0x6776733c,
        magic: b"<svg",
        format: "SVG",
        chain: "HTML/SVG chain",
        type_id: None,
    },
    Magic32 {
        key: 0xb3010000,
        magic: b"\x00\x00\x01\xb3",
        format: "MPEG-PS start code",
        chain: "MPEG chain",
        type_id: None,
    },
    Magic32 {
        key: 0xba010000,
        magic: b"\x00\x00\x01\xba",
        format: "MPEG-PS start code",
        chain: "MPEG chain",
        type_id: None,
    },
    Magic32 {
        key: 0x5367674f,
        magic: b"OggS",
        format: "Ogg container",
        chain: "Brance::OGGAnalyser → CFileOggAnalyser",
        type_id: None,
    },
    Magic32 {
        key: 0x464d522e,
        magic: b".RMF",
        format: "RealMedia",
        chain: "Brance::RM_RMVBAnalyser → FileRM_RMVBAnalyser",
        type_id: None,
    },
    Magic32 {
        key: 0x342b0e06,
        magic: b"\x06\x0e\x2b\x34",
        format: "MXF (SMPTE KLVP)",
        chain: "Brance::MXFAnalyser",
        type_id: None,
    },
    Magic32 {
        key: 0x75b22630,
        magic: b"\x30\x26\xb2\x75",
        format: "ASF/WMA/WMV",
        chain: "BruteForce::CAsfAnalyser",
        type_id: None,
    },
    Magic32 {
        key: 0x0d302020,
        magic: b"\x20\x20\x30\x0d",
        format: "MPEG audio frame sync variant",
        chain: "MPEG audio chain",
        type_id: None,
    },
    Magic32 {
        key: 0x2043414d,
        magic: b"MAC ",
        format: "Monkey's Audio (APE)",
        chain: "BruteForce::CAPEAnalyser",
        type_id: None,
    },
    Magic32 {
        key: 0x694c5153,
        magic: b"SQLi",
        format: "SQLite database",
        chain: "DB chain",
        type_id: None,
    },
    Magic32 {
        key: 0xc6d3d0c5,
        magic: b"\xc5\xd0\xd3\xc6",
        format: "dBase/DBF",
        chain: "DB chain",
        type_id: None,
    },
    Magic32 {
        key: 0x30314341,
        magic: b"AC10",
        format: "AutoCAD DWG (R13+)",
        chain: "BruteForce::CDWGAnalyser",
        type_id: None,
    },
    Magic32 {
        key: 0x38464947,
        magic: b"GIF8",
        format: "GIF",
        chain: "BruteForce::CGifAnalyser",
        type_id: None,
    },
    Magic32 {
        key: 0x6468544d,
        magic: b"MThd",
        format: "Standard MIDI",
        chain: "RawSpeed::MIDAnalyser → FileMIDAnalyser",
        type_id: None,
    },
    Magic32 {
        key: 0x474e5089,
        magic: b"\x89PNG",
        format: "PNG",
        chain: "RawSpeed::PNGAnalyser → FilePNGAnalyser",
        type_id: None,
    },
    Magic32 {
        key: 0x53504238,
        magic: b"8BPS",
        format: "Photoshop PSD",
        chain: "FilePSDAnalyser",
        type_id: None,
    },
    Magic32 {
        key: 0x74725c7b,
        magic: b"{\\rt",
        format: "RTF",
        chain: "RawSpeed::RTFAnalyser → FileRTFAnalyser",
        type_id: None,
    },
    Magic32 {
        key: 0x6e696150,
        magic: b"Pain",
        format: "Paint Shop Pro",
        chain: "RawSpeed::PSPAnalyser → FilePSPAnalyser",
        type_id: None,
    },
    Magic32 {
        key: 0x21726152,
        magic: b"Rar!",
        format: "RAR",
        chain: "RawSpeed::RARAnalyser → FileRARAnalyser",
        type_id: Some(TYPE_ID_RAR4),
    },
    Magic32 {
        key: 0x66757453,
        magic: b"Stuf",
        format: "StuffIt",
        chain: "RawSpeed::SITAnalyser → FileSITAnalyser",
        type_id: None,
    },
    Magic32 {
        key: 0x7b5c52e4,
        magic: b"\xe4\x52\x5c\x7b",
        format: "LZH arc",
        chain: "LZH chain",
        type_id: None,
    },
    Magic32 {
        key: 0x00677077,
        magic: b"wpg\x00",
        format: "WordPerfect Graphics",
        chain: "RawSpeed::WpgAnalyser",
        type_id: None,
    },
    Magic32 {
        key: 0x36464d4a,
        magic: b"JMF6",
        format: "JMF6 container",
        chain: "ZIP/Dbx cluster region",
        type_id: None,
    },
    Magic32 {
        key: 0xfe12adcf,
        magic: b"\xcf\xad\x12\xfe",
        format: "MS-DOS exec/compound variant",
        chain: "",
        type_id: None,
    },
    Magic32 {
        key: 0x2c3489f7,
        magic: b"\xf7\x89\x34\x2c",
        format: "Windows thumbnail/repair variant",
        chain: "",
        type_id: None,
    },
    Magic32 {
        key: 0x04034b50,
        magic: b"PK\x03\x04",
        format: "ZIP local header",
        chain: "FileZIPAnalyser",
        type_id: None,
    },
    Magic32 {
        key: 0x435057ff,
        magic: b"\xff\x57\x50\x43",
        format: "WordPerfect",
        chain: "FileWPDAnalyser",
        type_id: None,
    },
    Magic32 {
        key: 0x9ac6cdd7,
        magic: b"\xd7\xcd\xc6\x9a",
        format: "WordPerfect",
        chain: "FileWPDAnalyser",
        type_id: None,
    },
    Magic32 {
        key: 0x00090001,
        magic: b"\x01\x00\x09\x00",
        format: "Windows thumbnail cache",
        chain: "",
        type_id: None,
    },
    Magic32 {
        key: 0x00000100,
        magic: b"\x00\x01\x00\x00",
        format: "ICO",
        chain: "FileICOAnalyser",
        type_id: None,
    },
    // The census's CUR row pairs key 0x20000 with a bytes column that does
    // not round-trip it; the KEY is the registry value (the [CODE]
    // artifact) — bytes are its LE image (real CUR files start 00 00 02 00,
    // which matches). PARITY-DELTAS D22.
    Magic32 {
        key: 0x00020000,
        magic: b"\x00\x00\x02\x00",
        format: "CUR",
        chain: "FileICOAnalyser",
        type_id: None,
    },
    Magic32 {
        key: 0x46464952,
        magic: b"RIFF",
        format: "RIFF (AVI/WAV sub-dispatch)",
        chain: "Brance::RIFFAnalyser → FileRIFFAnalyser",
        type_id: None,
    },
    Magic32 {
        key: 0x4e444221,
        magic: b"!BDN",
        format: "Bentley/BDN document",
        chain: "",
        type_id: None,
    },
    Magic32 {
        key: 0xe011cfd0,
        magic: b"\xd0\xcf\x11\xe0",
        format: "OLE compound (DOC/XLS/PPT/MSI)",
        chain: "FileOLEAnalyser → FileLowDocAnalyser",
        type_id: None,
    },
    Magic32 {
        key: 0x002da5db,
        magic: b"\xdb\xa5\x2d\x00",
        format: "Windows Help",
        chain: "FileHLPAnalyser cluster",
        type_id: None,
    },
    Magic32 {
        key: 0x002ea694,
        magic: b"\x94\xa6\x2e\x00",
        format: "old MS format",
        chain: "FileHLPAnalyser cluster",
        type_id: None,
    },
    Magic32 {
        key: 0x00035f3f,
        magic: b"\x3f\x5f\x03\x00",
        format: "Nikon NEF/other",
        chain: "",
        type_id: None,
    },
    Magic32 {
        key: 0x4d524f46,
        magic: b"FORM",
        format: "IFF (AIFF/ILBM)",
        chain: "CFileAIFAnalyzer (→ FileAUAnalyser cluster)",
        type_id: None,
    },
    Magic32 {
        key: 0x43505437,
        magic: b"7TPC",
        format: "Corel PhotoPaint (CPT7)",
        chain: "RawSpeed::CPTAnalyser",
        type_id: None,
    },
    Magic32 {
        key: 0x43505438,
        magic: b"8TPC",
        format: "Corel PhotoPaint (CPT8)",
        chain: "RawSpeed::CPTAnalyser",
        type_id: None,
    },
    Magic32 {
        key: 0x43505439,
        magic: b"9TPC",
        format: "Corel PhotoPaint (CPT9)",
        chain: "RawSpeed::CPTAnalyser",
        type_id: None,
    },
    Magic32 {
        key: 0x4643534d,
        magic: b"MSCF",
        format: "MS CAB",
        chain: "FileCABAnalyser",
        type_id: None,
    },
    Magic32 {
        key: 0x6663736d,
        magic: b"mscf",
        format: "MS CAB (lowercase key)",
        chain: "FileCABAnalyser",
        type_id: None,
    },
    Magic32 {
        key: 0x646e732e,
        magic: b".snd",
        format: "Sun/NeXT AU audio",
        chain: "FileAUAnalyser",
        type_id: None,
    },
    Magic32 {
        key: 0xa3df451a,
        magic: b"\x1a\x45\xdf\xa3",
        format: "EBML → Matroska/MKV/WebM",
        chain: "FileMKVAnalyser",
        type_id: None,
    },
    Magic32 {
        key: 0x46535449,
        magic: b"ITSF",
        format: "CHM (InfoTech Storage)",
        chain: "FileCHMAnalyser",
        type_id: None,
    },
    Magic32 {
        key: 0x4d524d00,
        magic: b"\x00MRM",
        format: "MRW variant",
        chain: "FileMRWAnalyser cluster",
        type_id: None,
    },
    // The census's trailing numeric row: format-version/length-prefixed
    // structural keys — semantics not attributed in the corpus ("—"), keys
    // verbatim. 0x35f3f / 0xfe12adcf above are the same values the row
    // repeats; 0x81, 0x1cd, 0x11c, 0x10000 are the non-magic structural
    // keys (the row is open-ended — D22).
    Magic32 {
        key: 0x81,
        magic: b"\x81\x00\x00\x00",
        format: "format-version/length-prefixed structure",
        chain: "",
        type_id: None,
    },
    Magic32 {
        key: 0x1cd,
        magic: b"\xcd\x01\x00\x00",
        format: "format-version/length-prefixed structure",
        chain: "",
        type_id: None,
    },
    Magic32 {
        key: 0x11c,
        magic: b"\x1c\x01\x00\x00",
        format: "format-version/length-prefixed structure",
        chain: "",
        type_id: None,
    },
    Magic32 {
        key: 0x10000,
        magic: b"\x00\x00\x01\x00",
        format: "format-version/length-prefixed structure",
        chain: "",
        type_id: None,
    },
];

/// One u16 first-2-bytes registry binding — the COMPLETE table reproduced
/// from the code (`FUN_180004320` @ G:2517-2913; T17-SEMANTICS §3): 33
/// distinct keys, 34 registrations (0xFFFE carries a two-member chain).
/// This supersedes the doc-level table (raw-dual-registry §2's "39
/// entries" and its FFF2-FFFF range were errata): 0xFFF8/0xFFF9 are NOT
/// registered, 0x3939 ("99") was missing from the doc, 0x4D4D is
/// RawSpeed::New3DSAnalyser (NOT TIFF — TIFF "MM\0\*" rides the 4CC key),
/// 0x4449 is BruteForce::MP3Analyzer (NOT AIFF), 0x0000 is the QuickTime
/// MOV analyser (not a "fallback chain head"), 0x0100 is the MS-Access
/// pair, and 0x2125 is a PDF-then-EPS chain. The sheet's own header count
/// ("32 distinct keys") is off by one against its 33-row enumeration — the
/// enumeration is ported (PARITY-DELTAS D21 amended).
pub struct Magic16 {
    /// The registry key: the file's first 2 bytes read as a LE u16.
    pub key: u16,
    /// The on-disk magic bytes (the key's LE memory image).
    pub magic: &'static [u8],
    /// The code-verified analyser attribution (T17-SEMANTICS §3's table).
    pub format: &'static str,
    /// The analyser chain as the code installs it.
    pub chain: &'static str,
    /// The numeric type-ID where documented.
    pub type_id: Option<u32>,
}

pub static MAGIC_KEYS_16: &[Magic16] = &[
    Magic16 {
        key: 0x0000,
        magic: b"\x00\x00",
        format: "QuickTime MOV (zero-led magic)",
        chain: "BruteForce::MovAnalyzer",
        type_id: Some(TYPE_ID_MOV),
    },
    Magic16 {
        key: 0x0100,
        magic: b"\x00\x01",
        format: "MS Access (Standard Jet DB)",
        chain: "RawSpeed::CMDBAnalyser + FileMDBAnalyser",
        type_id: Some(TYPE_ID_ACCESS),
    },
    Magic16 {
        key: 0x2125,
        magic: b"%!",
        format: "PDF-then-EPS chain (PS-style magic; real %PDF rides the 4CC key)",
        chain: "BruteForce::PdfAnalyzer → BruteForce::CEPSAnalyser",
        type_id: Some(TYPE_ID_EPS),
    },
    Magic16 {
        key: 0x213c,
        magic: b"<!",
        format: "HTML DOCTYPE/XML family",
        chain: "RawSpeed::HTMLAnalyser",
        type_id: None,
    },
    Magic16 {
        key: 0x3939,
        magic: b"99",
        format: "AutoCAD DXF",
        chain: "BruteForce::CDXFAnalyser",
        type_id: Some(TYPE_ID_DXF),
    },
    Magic16 {
        key: 0x4449,
        magic: b"ID",
        format: "MP3 (ID-led)",
        chain: "BruteForce::MP3Analyzer",
        type_id: None,
    },
    Magic16 {
        key: 0x483c,
        magic: b"<H",
        format: "HTML upper-tag family",
        chain: "RawSpeed::HTMLAnalyser",
        type_id: None,
    },
    Magic16 {
        key: 0x4c46,
        magic: b"FL",
        format: "FLV",
        chain: "Brance::FLVAnalyser / FileFLVAnalyser",
        type_id: Some(TYPE_ID_FLV),
    },
    Magic16 {
        key: 0x4d42,
        magic: b"BM",
        format: "BMP",
        chain: "FileBMPAnalyser",
        type_id: Some(TYPE_ID_BMP),
    },
    Magic16 {
        key: 0x4d4d,
        magic: b"MM",
        format: "Nintendo 3DS (New3DS)",
        chain: "RawSpeed::New3DSAnalyser",
        type_id: None,
    },
    Magic16 {
        key: 0x534d,
        magic: b"MS",
        format: "MS Money",
        chain: "FileMNYAnalyser",
        type_id: Some(TYPE_ID_MNY),
    },
    Magic16 {
        key: 0x683c,
        magic: b"<h",
        format: "HTML lower-tag family",
        chain: "RawSpeed::HTMLAnalyser",
        type_id: None,
    },
    Magic16 {
        key: 0x8b1f,
        magic: b"\x1f\x8b",
        format: "gzip",
        chain: "RawSpeed::GZAnalyzer + FileGZAnalyser",
        type_id: Some(TYPE_ID_GZ),
    },
    Magic16 {
        key: 0xf9ff,
        magic: b"\xff\xf9",
        format: "AAC ADTS (MPEG-2 audio extension sync)",
        chain: "BruteForce::CADTSAnalyser",
        type_id: Some(TYPE_ID_AAC_ADTS),
    },
    Magic16 {
        key: 0xffe2,
        magic: b"\xe2\xff",
        format: "MPEG Layer I/II sync",
        chain: "BruteForce::MP3Analyzer",
        type_id: None,
    },
    Magic16 {
        key: 0xffe3,
        magic: b"\xe3\xff",
        format: "MPEG Layer I/II sync",
        chain: "BruteForce::MP3Analyzer",
        type_id: None,
    },
    Magic16 {
        key: 0xffe4,
        magic: b"\xe4\xff",
        format: "MPEG Layer I/II sync",
        chain: "BruteForce::MP3Analyzer",
        type_id: None,
    },
    Magic16 {
        key: 0xffe5,
        magic: b"\xe5\xff",
        format: "MPEG Layer I/II sync",
        chain: "BruteForce::MP3Analyzer",
        type_id: None,
    },
    Magic16 {
        key: 0xffe6,
        magic: b"\xe6\xff",
        format: "MPEG Layer I/II sync",
        chain: "BruteForce::MP3Analyzer",
        type_id: None,
    },
    Magic16 {
        key: 0xffe7,
        magic: b"\xe7\xff",
        format: "MPEG Layer I/II sync",
        chain: "BruteForce::MP3Analyzer",
        type_id: None,
    },
    Magic16 {
        key: 0xfff1,
        magic: b"\xf1\xff",
        format: "AAC ADTS (MPEG sync)",
        chain: "BruteForce::CADTSAnalyser",
        type_id: Some(TYPE_ID_AAC_ADTS),
    },
    Magic16 {
        key: 0xfff2,
        magic: b"\xf2\xff",
        format: "MPEG audio sync",
        chain: "BruteForce::MP3Analyzer",
        type_id: None,
    },
    Magic16 {
        key: 0xfff3,
        magic: b"\xf3\xff",
        format: "MPEG audio sync",
        chain: "BruteForce::MP3Analyzer",
        type_id: None,
    },
    Magic16 {
        key: 0xfff4,
        magic: b"\xf4\xff",
        format: "MPEG audio sync",
        chain: "BruteForce::MP3Analyzer",
        type_id: None,
    },
    Magic16 {
        key: 0xfff5,
        magic: b"\xf5\xff",
        format: "MPEG audio sync",
        chain: "BruteForce::MP3Analyzer",
        type_id: None,
    },
    Magic16 {
        key: 0xfff6,
        magic: b"\xf6\xff",
        format: "MPEG audio sync",
        chain: "BruteForce::MP3Analyzer",
        type_id: None,
    },
    Magic16 {
        key: 0xfff7,
        magic: b"\xf7\xff",
        format: "MPEG audio sync",
        chain: "BruteForce::MP3Analyzer",
        type_id: None,
    },
    Magic16 {
        key: 0xfffa,
        magic: b"\xfa\xff",
        format: "MPEG audio sync",
        chain: "BruteForce::MP3Analyzer",
        type_id: None,
    },
    Magic16 {
        key: 0xfffb,
        magic: b"\xfb\xff",
        format: "MPEG audio sync",
        chain: "BruteForce::MP3Analyzer",
        type_id: None,
    },
    Magic16 {
        key: 0xfffc,
        magic: b"\xfc\xff",
        format: "MPEG audio sync",
        chain: "BruteForce::MP3Analyzer",
        type_id: None,
    },
    Magic16 {
        key: 0xfffd,
        magic: b"\xfd\xff",
        format: "MPEG audio sync",
        chain: "BruteForce::MP3Analyzer",
        type_id: None,
    },
    Magic16 {
        key: 0xfffe,
        magic: b"\xfe\xff",
        format: "MPEG audio sync + UTF-16BE BOM HTML/XML (two-member chain)",
        chain: "BruteForce::MP3Analyzer + RawSpeed::HTMLAnalyser",
        type_id: None,
    },
    Magic16 {
        key: 0xffff,
        magic: b"\xff\xff",
        format: "MPEG audio sync",
        chain: "BruteForce::MP3Analyzer",
        type_id: None,
    },
];

/// The u16 dispatch: the key for a candidate's first two bytes. The MPEG
/// sync keys are enumerated rows (not ranges — 0xFFF8/0xFFF9 do not exist
/// in the code's registrations). None when the first two bytes carry no
/// u16 binding.
pub fn dispatch_u16(first2: [u8; 2]) -> Option<&'static Magic16> {
    let key = u16::from_le_bytes(first2);
    MAGIC_KEYS_16.iter().find(|m| m.key == key)
}

/// Analyser numeric format/type IDs the corpus documents (dual-registry §3,
/// granular-batch1 §5) — the `*(u32*)(obj+4)` assignments.
pub const TYPE_ID_BMP: u32 = 0x0B;
pub const TYPE_ID_DXF: u32 = 0x19;
pub const TYPE_ID_EPS: u32 = 0x1B;
pub const TYPE_ID_GZ: u32 = 0x1F;
pub const TYPE_ID_ACCESS: u32 = 0x27;
pub const TYPE_ID_MNY: u32 = 0x28;
pub const TYPE_ID_MOV: u32 = 0x2A;
pub const TYPE_ID_AAC_ADTS: u32 = 0x2D;
pub const TYPE_ID_PST: u32 = 0x38;
pub const TYPE_ID_RAR4: u32 = 0x3A;
pub const TYPE_ID_FLV: u32 = 0x5A;
pub const TYPE_ID_HEIC: u32 = 0x7C;

/// The assistant's top-level category rollup (granular-batch1 §5):
/// 5=Graphics, 6=Document, 7=Archive, 8=Video, 9=Audio, 0xB=Other.
pub mod category_id {
    pub const GRAPHICS: u32 = 5;
    pub const DOCUMENT: u32 = 6;
    pub const ARCHIVE: u32 = 7;
    pub const VIDEO: u32 = 8;
    pub const AUDIO: u32 = 9;
    pub const OTHER: u32 = 0xB;
}

/// The u32 4CC dispatch: the FIRST binding for a candidate's first four
/// bytes — the registry's map view ("magic → first-match", census §1; the
/// multimap's all-matches projection is the same answer on this table — no
/// key is bound twice, the census's duplicate-key example MSCF/mscf being
/// two distinct keys differing only in case, §6.3). Short inputs bind
/// nothing; never a panic.
pub fn dispatch_u32(first4: &[u8]) -> Option<&'static Magic32> {
    if first4.len() < 4 {
        return None;
    }
    let key = u32::from_le_bytes([first4[0], first4[1], first4[2], first4[3]]);
    MAGIC_KEYS_32.iter().find(|m| m.key == key)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every 4CC key is the LE u32 of its own magic bytes (the census's
    /// key-encoding contract, verified row-by-row).
    #[test]
    fn u32_keys_round_trip_their_magic_bytes() {
        assert_eq!(MAGIC_KEYS_32.len(), 69);
        for m in MAGIC_KEYS_32 {
            assert_eq!(m.magic.len(), 4, "{}: 4-byte magic", m.format);
            let key = u32::from_le_bytes([m.magic[0], m.magic[1], m.magic[2], m.magic[3]]);
            assert_eq!(
                m.key, key,
                "{}: key must be the LE u32 of its bytes",
                m.format
            );
        }
    }

    /// The u16 keys round-trip the same way.
    #[test]
    fn u16_keys_round_trip_their_magic_bytes() {
        for m in MAGIC_KEYS_16 {
            assert_eq!(m.magic.len(), 2);
            assert_eq!(m.key, u16::from_le_bytes([m.magic[0], m.magic[1]]));
        }
    }

    /// Corpus-fidelity spots: the 4 JPEG keys, the case-duplicate MSCF pair,
    /// the 3-generation CPT family, the ICO/CUR pair (census §3 rows).
    #[test]
    fn census_spot_rows() {
        let jpeg_keys = [0xe0ffd8ffu32, 0xe1ffd8ff, 0xdbffd8ff, 0xeeffd8ff];
        let jpeg: Vec<u32> = MAGIC_KEYS_32
            .iter()
            .filter(|m| m.chain == "JPG std::map dispatch")
            .map(|m| m.key)
            .collect();
        assert_eq!(jpeg, jpeg_keys);
        // MSCF/mscf — duplicate keys, no case-folding (census §6.3).
        assert_eq!(
            MAGIC_KEYS_32
                .iter()
                .filter(|m| m.chain == "FileCABAnalyser")
                .count(),
            2
        );
        // CPT7/8/9 — three generations.
        assert_eq!(
            MAGIC_KEYS_32
                .iter()
                .filter(|m| m.chain == "RawSpeed::CPTAnalyser")
                .count(),
            3
        );
        // Rar! carries the documented type-ID 0x3A.
        let rar = MAGIC_KEYS_32.iter().find(|m| m.key == 0x21726152).unwrap();
        assert_eq!(rar.type_id, Some(TYPE_ID_RAR4));
        // The TIFF byte-order family + the ORF triple.
        assert_eq!(
            MAGIC_KEYS_32
                .iter()
                .filter(|m| m.chain == "BruteForce::TiffAnalyzer")
                .count(),
            3
        );
    }

    /// The u16 dispatch: exact keys, both MPEG sync ranges, the fallback
    /// keys, and no-binding bytes.
    #[test]
    fn u16_dispatch_matches_the_code_table() {
        assert_eq!(dispatch_u16(*b"BM").unwrap().format, "BMP");
        assert_eq!(dispatch_u16(*b"BM").unwrap().type_id, Some(TYPE_ID_BMP));
        // The corrected attributions (the doc's decodings superseded by
        // the code: T17-SEMANTICS §3's corrections).
        assert_eq!(
            dispatch_u16(*b"MM").unwrap().format,
            "Nintendo 3DS (New3DS)"
        );
        assert_eq!(dispatch_u16(*b"ID").unwrap().format, "MP3 (ID-led)");
        assert_eq!(dispatch_u16(*b"99").unwrap().format, "AutoCAD DXF");
        assert_eq!(
            dispatch_u16(0x0100u16.to_le_bytes()).unwrap().format,
            "MS Access (Standard Jet DB)"
        );
        assert_eq!(
            dispatch_u16(0x0000u16.to_le_bytes()).unwrap().format,
            "QuickTime MOV (zero-led magic)"
        );
        assert_eq!(
            dispatch_u16(*b"\x1f\x8b").unwrap().type_id,
            Some(TYPE_ID_GZ)
        );
        // The MPEG sync keys that exist: FFE2-FFE7, FFF1, FFF2-FFF7,
        // FFFA-FFFD, FFFE (two-member), FFFF — and F9FF.
        for key in [
            0xffe2u16, 0xffe3, 0xffe4, 0xffe5, 0xffe6, 0xffe7, 0xfff1, 0xfff2, 0xfff3, 0xfff4,
            0xfff5, 0xfff6, 0xfff7, 0xfffa, 0xfffb, 0xfffc, 0xfffd, 0xfffe, 0xffff, 0xf9ff,
        ] {
            assert!(
                dispatch_u16(key.to_le_bytes()).is_some(),
                "{key:#x} must bind"
            );
        }
        // 0xFFF8 and 0xFFF9 are NOT registered (the doc's FFF2-FFFF range
        // was an erratum) — nor the boundaries outside the blocks.
        assert!(dispatch_u16(0xfff8u16.to_le_bytes()).is_none());
        assert!(dispatch_u16(0xfff9u16.to_le_bytes()).is_none());
        assert!(dispatch_u16(0xfff0u16.to_le_bytes()).is_none());
        assert!(dispatch_u16(0xffe1u16.to_le_bytes()).is_none());
        assert!(dispatch_u16(0xffe8u16.to_le_bytes()).is_none());
        // The two-member FFFE chain carries both analysers.
        let fffe = dispatch_u16(0xfffeu16.to_le_bytes()).unwrap();
        assert_eq!(
            fffe.chain,
            "BruteForce::MP3Analyzer + RawSpeed::HTMLAnalyser"
        );
        // Unbound plain text.
        assert!(dispatch_u16(*b"ZZ").is_none());
        // The table's own shape: 33 distinct keys / 34 registrations (the
        // FFFE pair) — the sheet's "32" header is an off-by-one against
        // its own 33-row enumeration (D21 amended).
        let mut keys: Vec<u16> = MAGIC_KEYS_16.iter().map(|m| m.key).collect();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), 33);
    }

    /// The u32 dispatch on real magic bytes: PNG, ZIP, PDF, OLE, and the
    /// short-input boundary (fewer than 4 bytes: no dispatch, no panic).
    #[test]
    fn u32_dispatch_on_magics() {
        assert_eq!(dispatch_u32(b"\x89PNG").unwrap().format, "PNG");
        assert_eq!(
            dispatch_u32(b"PK\x03\x04").unwrap().format,
            "ZIP local header"
        );
        assert_eq!(dispatch_u32(b"%PDF").unwrap().format, "PDF");
        assert_eq!(
            dispatch_u32(b"\xd0\xcf\x11\xe0").unwrap().format,
            "OLE compound (DOC/XLS/PPT/MSI)"
        );
        assert!(dispatch_u32(b"\x89PN").is_none());
        assert!(dispatch_u32(b"").is_none());
        assert!(dispatch_u32(b"ZZZZ").is_none());
    }

    /// The type-ID vocabulary the corpus documents (dual-registry §3 +
    /// granular-batch1 §5) — carried verbatim.
    #[test]
    fn type_id_vocabulary() {
        assert_eq!(TYPE_ID_BMP, 0x0B);
        assert_eq!(TYPE_ID_DXF, 0x19);
        assert_eq!(TYPE_ID_EPS, 0x1B);
        assert_eq!(TYPE_ID_GZ, 0x1F);
        assert_eq!(TYPE_ID_ACCESS, 0x27);
        assert_eq!(TYPE_ID_MNY, 0x28);
        assert_eq!(TYPE_ID_MOV, 0x2A);
        assert_eq!(TYPE_ID_AAC_ADTS, 0x2D);
        assert_eq!(TYPE_ID_PST, 0x38);
        assert_eq!(TYPE_ID_RAR4, 0x3A);
        assert_eq!(TYPE_ID_FLV, 0x5A);
        assert_eq!(TYPE_ID_HEIC, 0x7C);
        assert_eq!(category_id::GRAPHICS, 5);
        assert_eq!(category_id::OTHER, 0xB);
    }
}
