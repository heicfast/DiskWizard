//! Result classification and filtering — clean-room ports of the reference
//! product's config-driven classification layer:
//! - `category`: the FileFilter.xml membership table (1,481 extensions
//!   across 8 categories — the reference's COMPLETE membership set; corpus
//!   `og-codebase/FileFilter.xml`, REF-SIGNATURES §5.1-5.3, erratum #5).
//! - junk filter: FilterFolder.ini's verbatim lists (REF-SIGNATURES §6,
//!   `og-codebase/config/FilterFolder.ini`).
//! - `priority_rank`: PriorityDisplayType.xml's 5-tier presentation order
//!   with the 2-digit within-category sort keys (REF-SIGNATURES §5.4,
//!   `og-codebase/config/PriorityDisplayType.xml`).
//! - `summary_group`: FilterFolder.ini's SumaryFileType unification groups.
//! - `sniff`: re-based on the u32 magic-key registry (signatures::magic —
//!   T17's entry surface, REF-SIGNATURES §3.2; PARITY-DELTAS D22).
//!
//! The data is functional constants derived from the corpus config (ADR 0003:
//! algorithms, semantics, and functional constants cross over; the XML/INI
//! *expression* never does). Clean-room: the behavior is the reference's
//! (name equality for filtering; membership for classification; tier+key for
//! ordering); the representation is idiomatic Rust.

/// Junk folders never shown in results (FilterFolder.ini `FolderName`).
pub const JUNK_FOLDERS: &[&str] = &[
    "Config.Msi",
    "$Windows.~BT",
    "$Windows.~WS",
    "$Windows.~TMP",
];

/// Junk files never shown in results (FilterFolder.ini `FileName`).
pub const JUNK_FILES: &[&str] = &[
    "desktop.ini",
    "._.DS_Store",
    ".DS_Store",
    "$UsnJrnl",
    "IndexerVolumeGuid",
    "WPSettings.dat",
    "MountPointManagerRemoteDatabase",
];

/// Localized "New Folder" + system folders the reference suppresses
/// (FilterFolder.ini `FatFilterName` — name equality; D10 documents the
/// matching scope as equality, not substring).
pub const JUNK_FOLDER_NAMES: &[&str] = &[
    "New Folder",
    "新建文件夹",
    "新建資料夾",
    "新しいフォルダー",
    "새 폴더",
    "Neuer Ordner",
    "Nova pasta",
    "Nuova cartella",
    "Nueva carpeta",
    "Nouveau dossier",
    "System Volume Information",
    "AadRecoveryPasswordDelete",
    "ClientRecoveryPasswordRotation",
    "FveDecryptedVolumeFolder",
];

/// True when a FOLDER name matches any junk list (equality — the reference's
/// rule, REF-SIGNATURES §6). Applies to the folder node itself; children
/// stay (the corpus documents folder suppression, not subtree removal).
pub fn is_junk_folder(name: &str) -> bool {
    JUNK_FOLDERS.contains(&name) || JUNK_FOLDER_NAMES.contains(&name)
}

/// True when a FILE name matches the junk file list (equality).
pub fn is_junk_file(name: &str) -> bool {
    JUNK_FILES.contains(&name)
}

/// Category from the file NAME — the FileFilter.xml membership port.
/// Unknown extensions fall to "other" (the reference's catch-all — the
/// Other category lists zero extensions by design). No dot / empty
/// extension: the product keeps its "no-extension" bucket (the corpus
/// documents no such bucket; PARITY-DELTAS records it).
pub fn category(name: &str) -> &'static str {
    let lower = name.to_ascii_lowercase();
    // Empty stem (".gitignore"-style lead-dot names): NTFS/Win32 treat the
    // dot as part of the name — the same rule the IPC layer's extension_of
    // applies; no extension, no membership.
    let Some((stem, ext)) = lower.rsplit_once('.') else {
        return "no-extension";
    };
    if stem.is_empty() || ext.is_empty() {
        return "no-extension";
    }
    match ext {
        // Graphic (319 extensions — REF-SIGNATURES §5.3)
        "2bp" | "3d" | "3d2" | "3d4" | "3da" | "3df" | "3dl" | "3dm" | "3dmf" | "3fr" => "graphics",
        "3mf" | "8pbs" | "8xi" | "aae" | "adc" | "afphoto" | "afx" | "agif" | "agp" | "ai" => {
            "graphics"
        }
        "aic" | "albm" | "amp" | "ani" | "apm" | "apng" | "appicon" | "arr" | "artwork" | "arw" => {
            "graphics"
        }
        "asat" | "avif" | "biz" | "blend" | "blz" | "bm2" | "bmp" | "bpn" | "c4d" | "cad" => {
            "graphics"
        }
        "cag" | "cal" | "cals" | "cam" | "cd2" | "cd5" | "cdg" | "cdr" | "cdx" | "ce" => "graphics",
        "cgm" | "ch3" | "cil" | "cin" | "cinemadng" | "cit" | "clip" | "clk" | "cmx" | "cpc" => {
            "graphics"
        }
        "cpd" | "cpt" | "cr2" | "cr3" | "crw" | "csl" | "csm" | "ct" | "cur" | "cut" => "graphics",
        "cv5" | "cvg" | "cvi" | "cvs" | "cvx" | "dcd" | "dcf" | "dcr" | "dds" | "design" => {
            "graphics"
        }
        "dgn" | "dib" | "djvu" | "dng" | "dpp" | "dpx" | "dsc" | "dtw" | "dxf" | "ecw" => {
            "graphics"
        }
        "emf" | "eps" | "epx" | "erf" | "exif" | "exr" | "fac" | "face" | "fal" | "fbm" => {
            "graphics"
        }
        "fff" | "fh10" | "fh11" | "fh3" | "fh7" | "fh8" | "fh9" | "fmz" | "fpx" | "fxg" => {
            "graphics"
        }
        "fzb" | "gdb" | "gfb" | "gif" | "gim" | "gmbck" | "gmp" | "gpd" | "gpr" | "graffle" => {
            "graphics"
        }
        "gro" | "grob" | "gry" | "gsd" | "gue" | "hcr" | "hdp" | "hdr" | "heic" | "heif" => {
            "graphics"
        }
        "hp" | "hpg" | "hpgl" | "ic1" | "ic2" | "ic3" | "icb" | "icn" | "icns" | "ico" => {
            "graphics"
        }
        "icon" | "idml" | "iiq" | "ilbm" | "imj" | "incx" | "indb" | "indd" | "indl" | "insp" => {
            "graphics"
        }
        "int" | "inx" | "iv" | "j2c" | "j2k" | "jas" | "jb2" | "jfi" | "jfif" | "jia" => "graphics",
        "jif" | "jiff" | "jnb" | "jng" | "jp2" | "jpc" | "jpd" | "jpe" | "jpeg" | "jpf" => {
            "graphics"
        }
        "jpg" | "jpx" | "jtf" | "jxr" | "kdc" | "lox" | "lrcat" | "lwo" | "lws" | "ma" => {
            "graphics"
        }
        "max" | "mb" | "mdc" | "mdp" | "mef" | "mix" | "mnc" | "mng" | "mos" | "mp" => "graphics",
        "mpo" | "mrw" | "ncr" | "nef" | "neo" | "nrw" | "odi" | "orf" | "oti" | "pbm" => "graphics",
        "pc1" | "pc2" | "pc3" | "pcd" | "pct" | "pcx" | "pdd" | "pdg" | "pdn" | "pe4" => "graphics",
        "pef" | "pfl" | "pgm" | "pi1" | "pi2" | "pi3" | "pi4" | "pi5" | "pi6" | "pic" => "graphics",
        "pict" | "pictclipping" | "pix" | "pla" | "pln" | "plt" | "pm" | "png" | "pntg" | "pod" => {
            "graphics"
        }
        "pp5" | "ppf" | "ppm" | "ps" | "psb" | "psd" | "psp" | "ptx" | "pwl" | "pwp" => "graphics",
        "pws" | "pwt" | "px" | "pxm" | "pxr" | "qpt" | "qti" | "qxb" | "qxd" | "qxl" => "graphics",
        "qxp" | "raf" | "raw" | "ray" | "rgb" | "ric" | "rif" | "rix" | "run" | "rw2" => "graphics",
        "rwl" | "scg" | "sci" | "scp" | "scr" | "scu" | "sdr" | "sdt" | "sfw" | "sgi" => "graphics",
        "shg" | "shp" | "si" | "skf" | "skp" | "spp" | "sr2" | "srf" | "srw" | "stl" => "graphics",
        "sun" | "svg" | "swi" | "taac" | "tcw" | "tga" | "thm" | "tif" | "tiff" | "tjp" => {
            "graphics"
        }
        "tn1" | "tn2" | "tn3" | "tny" | "tpl" | "ufo" | "vff" | "vna" | "vsd" | "vss" => "graphics",
        "vst" | "vwx" | "wbd" | "wbz" | "wdp" | "webp" | "wmf" | "x3f" | "x3i" | "xar" => {
            "graphics"
        }
        "xbm" | "xcf" | "xd" | "xhw" | "xpm" | "yaodl" | "ydl" | "zbr" | "zpr" => "graphics",
        // Document (432 extensions — REF-SIGNATURES §5.3)
        "123" | "1cd" | "1st" | "3ds" | "abw" | "ac5" | "ac6" | "accdb" | "addin" | "adp" => {
            "document"
        }
        "afdesign" | "afz" | "als" | "amb" | "ans" | "anx" | "art" | "asc" | "ascii" | "asd" => {
            "document"
        }
        "bak" | "bbs" | "bdp" | "bean" | "bib" | "bkf" | "blp" | "bna" | "boc" | "bok" => {
            "document"
        }
        "brk" | "bundle" | "c" | "can" | "celtx" | "cfb" | "cfg" | "chk" | "chm" | "class" => {
            "document"
        }
        "cod" | "comicdoc" | "config" | "cpg" | "cpp" | "crwl" | "cs" | "css" | "cst" | "csv" => {
            "document"
        }
        "ctw" | "cwk" | "cxt" | "d2s" | "db" | "db3" | "dbt" | "dgs" | "dmf" | "dne" => "document",
        "doc" | "docm" | "docx" | "dot" | "dotm" | "dotx" | "dox" | "dpdoc" | "drp" | "dsn" => {
            "document"
        }
        "dtp" | "dwg" | "dwt" | "dx" | "eaf" | "ebml" | "eddx" | "elfo" | "emb" | "enc" => {
            "document"
        }
        "enl" | "eot" | "epb" | "epub" | "ess" | "etx" | "euc" | "ewd" | "extentions" | "faq" => {
            "document"
        }
        "fax" | "fb2" | "fbl" | "fcpevent" | "fdf" | "fdr" | "fdt" | "fdx" | "ff7" | "fft" => {
            "document"
        }
        "fil" | "flr" | "fm" | "fm3" | "fmp12" | "fos" | "fp7" | "fs" | "ftw" | "fxm" => "document",
        "fzd" | "ged" | "geo" | "gp3" | "gp4" | "gp5" | "gpn" | "gps" | "gpx" | "gsm" => "document",
        "gthr" | "h" | "hfp" | "hht" | "hlp" | "hs" | "htc" | "htm" | "html" | "hwp" => "document",
        "hwpx" | "hz" | "iba" | "ibank" | "icash" | "icc" | "icml" | "ics" | "ifc" | "iil" => {
            "document"
        }
        "ildoc" | "ind" | "inf" | "inp" | "ipf" | "ipynb" | "iso9660" | "java" | "jis" | "jks" => {
            "document"
        }
        "jlb" | "jp1" | "js" | "json" | "jst" | "jtd" | "jtdc" | "jtt" | "jttc" | "kdb" => {
            "document"
        }
        "kdbx" | "key" | "keychain" | "klg" | "knt" | "kon" | "kwd" | "latex" | "layout"
        | "lbt" => "document",
        "lis" | "lit" | "lnk" | "lnt" | "log" | "lp2" | "lrc" | "lst" | "ltr" | "lue" => "document",
        "luf" | "lwp" | "lxfml" | "lyt" | "lyx" | "lzh" | "m" | "manifest" | "map" | "mat" => {
            "document"
        }
        "md" | "mdb" | "me" | "mell" | "mellel" | "mht" | "mhtml" | "mindnode" | "mm" | "mmap" => {
            "document"
        }
        "mnt" | "mny" | "mobi" | "mof" | "mpp" | "mps" | "msg" | "muse" | "mw" | "mwd" => {
            "document"
        }
        "mwp" | "myo" | "ncx" | "nes" | "nfo" | "nib" | "notebook" | "notes" | "now"
        | "numbers" => "document",
        "nwctxt" | "ocr" | "odg" | "odif" | "odo" | "odp" | "ods" | "odt" | "ofl" | "old" => {
            "document"
        }
        "olk14msgsource" | "olk15message" | "one" | "opa" | "openbsd" | "opf" | "opj" | "opml"
        | "ort" | "osp" => "document",
        "ott" | "p65" | "p7s" | "paf" | "pages" | "pcbdoc" | "pcblib" | "pdb" | "pdf" | "pek" => {
            "document"
        }
        "pem" | "pfx" | "pgd" | "php" | "pjt" | "pld5" | "plist" | "pm3" | "pm4" | "pm5" => {
            "document"
        }
        "pm6" | "pmd" | "pos" | "pot" | "potm" | "potx" | "ppa" | "ppam" | "ppj" | "pps" => {
            "document"
        }
        "ppsm" | "ppsx" | "ppt" | "pptm" | "pptx" | "prc" | "prjpcb" | "prn" | "prproj" | "prt" => {
            "document"
        }
        "psafe3" | "pss" | "psw" | "ptf" | "pts" | "ptxp" | "pub" | "puz" | "pvj" | "pvm" => {
            "document"
        }
        "pwi" | "py" | "qbb" | "qcf" | "qm" | "qpw" | "rad" | "rdb" | "readme" | "resjson" => {
            "document"
        }
        "rfb" | "rfi" | "rft" | "riff" | "rp" | "rph" | "rpt" | "rst" | "rtd" | "rtf" => "document",
        "rtfd" | "rtx" | "rvt" | "rzn" | "safetext" | "sam" | "save" | "sbk" | "schdoc"
        | "schlib" => "document",
        "scpt" | "scw" | "sda" | "sdc" | "sdw" | "sh3d" | "shw" | "sim" | "sitx" | "sketch" => {
            "document"
        }
        "sldprt" | "slk" | "sln" | "sls" | "sms" | "sqlite" | "srt" | "std" | "storedata"
        | "stw" => "document",
        "sty" | "sud" | "swift" | "sxc" | "sxd" | "sxi" | "sxw" | "tab" | "tex" | "text" => {
            "document"
        }
        "textclipping" | "thmx" | "thp" | "tib" | "tlb" | "tm" | "tmd" | "trec" | "ttf" | "txt" => {
            "document"
        }
        "u3i" | "uasset" | "unauth" | "unx" | "url" | "utf8" | "utxt" | "vbs" | "vcf"
        | "vcproj" => "document",
        "vdi" | "vpj" | "vsdx" | "wb1" | "wbk" | "wcm" | "webloc" | "wfp" | "wk1" | "wk2" => {
            "document"
        }
        "wk3" | "wk4" | "wks" | "wn" | "woff" | "woff2" | "wp" | "wp4" | "wp5" | "wp6" => {
            "document"
        }
        "wp7" | "wpa" | "wpd" | "wpg" | "wpl" | "wps" | "wpt" | "wpw" | "wri" | "wsd" => "document",
        "wsh" | "wtf" | "xdw" | "xib" | "xif" | "xla" | "xlam" | "xlb" | "xlf" | "xlr" => {
            "document"
        }
        "xls" | "xlsb" | "xlsm" | "xlsx" | "xlt" | "xltm" | "xltx" | "xmcd" | "xmind" | "xml" => {
            "document"
        }
        "xmp" | "xms" | "xps" | "xsl" | "xy" | "xy3" | "xyp" | "xyw" | "ybk" | "yml" => "document",
        "zdp" | "zw" => "document",
        // Email (19 extensions — REF-SIGNATURES §5.3)
        "bkl" | "bks" | "bms" | "chat" | "dbx" | "edb" | "efx" | "email" | "eml" | "emlx" => {
            "email"
        }
        "idx" | "imapmbox" | "jfx" | "mbox" | "mbx" | "nsf" | "pab" | "pst" | "sdm" => "email",
        // Audio (281 extensions — REF-SIGNATURES §5.3)
        "3gp2" | "a52" | "aa" | "aa3" | "aac" | "aax" | "abc" | "ac3" | "acc" | "acm" => "audio",
        "act" | "afc" | "aif" | "aifc" | "aiff" | "akp" | "al" | "alaw" | "alp" | "amr" => "audio",
        "amz" | "aob" | "ape" | "apf" | "apl" | "asx" | "at3" | "atrac" | "au" | "aud" => "audio",
        "awb" | "bwf" | "caf" | "cda" | "cdda" | "cfa" | "chord" | "cidb" | "cmf" | "copy" => {
            "audio"
        }
        "cpr" | "crd" | "cue" | "cwp" | "dct" | "ddt" | "dewf" | "df2" | "dfc" | "dig" => "audio",
        "dls" | "dmsa" | "dmse" | "drg" | "ds2" | "dsf" | "dsm" | "dsp" | "dss" | "dts" => "audio",
        "dtswav" | "dvf" | "dwd" | "ear" | "efa" | "efe" | "efk" | "efq" | "efs" | "efv" => "audio",
        "emd" | "emp" | "emx" | "ens" | "esps" | "f2r" | "f32" | "f3r" | "f64" | "far" => "audio",
        "flac" | "flp" | "fls" | "fsm" | "fzf" | "fzv" | "g721" | "g723" | "g726" | "gig" => {
            "audio"
        }
        "gp" | "gpk" | "hma" | "idf" | "iff" | "imf" | "imp" | "ins" | "it" | "iti" => "audio",
        "its" | "jam" | "k25" | "k26" | "kar" | "kin" | "kit" | "kmp" | "koz" | "kpl" => "audio",
        "krz" | "ksc" | "ksf" | "kt2" | "kt3" | "ktp" | "l" | "la" | "lib" | "lqt" => "audio",
        "lso" | "lvp" | "lwv" | "m1a" | "m2a" | "m4a" | "m4p" | "m4r" | "ma1" | "mac" => "audio",
        "med" | "mid" | "midi" | "miniusf" | "mka" | "mlp" | "mmf" | "mmm" | "mmp" | "mo3" => {
            "audio"
        }
        "mp+" | "mp1" | "mp2" | "mp3" | "mp3pro" | "mp_" | "mpa" | "mpc" | "mpga" | "mpu" => {
            "audio"
        }
        "msv" | "mt2" | "mte" | "mti" | "mtm" | "mui" | "mus" | "musx" | "nap" | "ngrr" => "audio",
        "nki" | "nra" | "nrt" | "nsa" | "nst" | "ntn" | "nvf" | "nwc" | "odm" | "oga" => "audio",
        "ogg" | "ogm" | "oma" | "omg" | "oog" | "opus" | "ove" | "pna" | "ppc" | "ppcx" => "audio",
        "pvc" | "qcp" | "r1m" | "ra" | "ram" | "rax" | "rbs" | "rex" | "rfl" | "rmf" => "audio",
        "rmi" | "rmj" | "rmm" | "rmx" | "rng" | "rns" | "rpp" | "rso" | "rts" | "rx2" => "audio",
        "s3m" | "saf" | "sb" | "sc4" | "sct" | "sdat" | "seg" | "sesx" | "sf" | "sf2" => "audio",
        "sfk" | "sfl" | "shn" | "sib" | "sid" | "smf" | "smp" | "smpl" | "snd" | "sng" => "audio",
        "sou" | "sppack" | "sprg" | "spx" | "sseq" | "ssnd" | "stm" | "stx" | "svx" | "sw" => {
            "audio"
        }
        "swa" | "syh" | "syw" | "syx" | "tak" | "td0" | "tfmx" | "thx" | "toc" | "tsp" => "audio",
        "tta" | "txw" | "u" | "ub" | "ul" | "ulaw" | "ulw" | "umx" | "usf" | "usflib" => "audio",
        "uw" | "uwf" | "vag" | "val" | "vc3" | "voc" | "voi" | "vox" | "vpm" | "vqf" => "audio",
        "vrf" | "vyf" | "w01" | "wav" | "wave" | "wax" | "wfb" | "wma" | "wow" | "wrk" => "audio",
        "wus" | "wv" | "xa" | "xm" | "xmf" | "xmi" | "xrns" | "xsb" | "zrv" | "zvd" => "audio",
        "zvr" => "audio",
        // Video (216 extensions — REF-SIGNATURES §5.3)
        "3g2" | "3gp" | "3gpp" | "3gpp2" | "3mm" | "3p2" | "60d" | "aaf" | "aep" | "ajp" => "video",
        "amv" | "arf" | "ari" | "arx" | "asf" | "avd" | "avi" | "bdmv" | "bik" | "bin" => "video",
        "bix" | "bmk" | "box" | "braw" | "bs4" | "bsf" | "byu" | "camrec" | "cel" | "clpi" => {
            "video"
        }
        "cpi" | "crm" | "csf" | "cvc" | "d2v" | "d3v" | "dat" | "dav" | "dce" | "dck" => "video",
        "ddat" | "dif" | "dir" | "divx" | "dlx" | "dmb" | "dmsm" | "dmss" | "dnc" | "dpg" => {
            "video"
        }
        "dream" | "dsy" | "dv" | "dv-avi" | "dv4" | "dvdmedia" | "dvr-ms" | "dvx" | "dxr"
        | "evo" => "video",
        "exo" | "eye" | "f4v" | "fbr" | "fbx" | "fbz" | "fcp" | "fla" | "flc" | "flh" => "video",
        "fli" | "flv" | "gts" | "gvi" | "gvp" | "h264" | "hdmov" | "hdtv" | "hik" | "hkm" => {
            "video"
        }
        "ifo" | "insv" | "ipt" | "iva" | "ivf" | "ivm" | "ivr" | "ivs" | "jdr" | "lrf" => "video",
        "lrv" | "lsf" | "lsx" | "m15" | "m1pg" | "m1v" | "m21" | "m2p" | "m2t" | "m2ts" => "video",
        "m2v" | "m3u" | "m4b" | "m4e" | "m4v" | "m75" | "media" | "mgv" | "mjp" | "mjpg" => "video",
        "mkv" | "mlv" | "mmv" | "mnv" | "mod" | "modd" | "moff" | "moi" | "moov" | "mov" => "video",
        "movie" | "mp2v" | "mp4" | "mp4v" | "mpe" | "mpeg" | "mpeg4" | "mpg" | "mpg2" | "mpv" => {
            "video"
        }
        "mpv2" | "mts" | "mtv" | "mxf" | "mys" | "nev" | "nsv" | "ogv" | "ogx" | "pgi" => "video",
        "pls" | "pmf" | "pmg" | "pva" | "pvr" | "pxv" | "qpl" | "qt" | "qtl" | "qtm" => "video",
        "qtz" | "r3d" | "rcproject" | "rec" | "rm" | "rms" | "rmvb" | "roq" | "rpm" | "rsv" => {
            "video"
        }
        "rt" | "rum" | "rv" | "sbt" | "scm" | "scn" | "sdv" | "sfvidcap" | "smi" | "smil" => {
            "video"
        }
        "smk" | "smv" | "str" | "svi" | "swf" | "tivo" | "tod" | "tp" | "tp0" | "tpd" => "video",
        "tpr" | "ts" | "tvs" | "vc1" | "vcr" | "vcv" | "vdo" | "vem" | "vf" | "vfw" => "video",
        "vgz" | "vid" | "viv" | "vivo" | "vob" | "vod" | "vp3" | "vp6" | "vro" | "webm" => "video",
        "wlmp" | "wm" | "wmp" | "wmv" | "wmx" | "wp3" | "wtv" | "wvx" | "xfl" | "xlmv" => "video",
        "xvid" | "yuv" | "zm1" | "zm2" | "zm3" | "zmv" => "video",
        // Archive (213 extensions — REF-SIGNATURES §5.3)
        "4mp" | "7z" | "7zip" | "a00" | "a01" | "a02" | "abcddb" | "ace" | "ain" | "alz" => {
            "archive"
        }
        "apk" | "apz" | "ar" | "arc" | "arh" | "arj" | "ark" | "axx" | "b64" | "ba" => "archive",
        "bat" | "bh" | "boo" | "bz" | "bz2" | "bzip" | "bzip2" | "c00" | "c01" | "c02" => "archive",
        "cab" | "car" | "cat" | "cb7" | "cbr" | "cbt" | "cbz" | "cmz" | "cp9" | "cpgz" => "archive",
        "dar" | "dd" | "deb" | "dgc" | "dist" | "diz" | "dll" | "dmg" | "dsv" | "ecs" => "archive",
        "efw" | "enex" | "epi" | "exe" | "f" | "fdp" | "gca" | "gz" | "gzi" | "gzip" => "archive",
        "ha" | "hbc" | "hbc2" | "hbe" | "hki" | "hki1" | "hki2" | "hki3" | "hpk" | "hyp" => {
            "archive"
        }
        "ice" | "img" | "ipa" | "ipg" | "ipk" | "ish" | "iso" | "ita" | "itl" | "j" => "archive",
        "jar" | "jgz" | "jic" | "kgb" | "lbr" | "lemon" | "lha" | "lnx" | "lqr" | "ltz" => {
            "archive"
        }
        "lxo" | "lz" | "lzm" | "lzma" | "lzo" | "lzx" | "mcz" | "mint" | "mou" | "mpkg" => {
            "archive"
        }
        "msi" | "oar" | "olm" | "otf" | "p7m" | "pack" | "package" | "pae" | "pak" | "paq6" => {
            "archive"
        }
        "paq7" | "paq8" | "par2" | "pbi" | "pcv" | "pea" | "pet" | "pexe" | "pf" | "pfa" => {
            "archive"
        }
        "pfb" | "pim" | "pit" | "piz" | "pkg" | "ppz" | "pup" | "pwa" | "qda" | "r0" => "archive",
        "r00" | "r01" | "r02" | "r03" | "r1" | "r2" | "r30" | "rar" | "rar5" | "rev" => "archive",
        "rk" | "rnc" | "rp9" | "rte" | "rz" | "rzs" | "s00" | "s01" | "s02" | "s7z" => "archive",
        "sar" | "sdi" | "sdn" | "sea" | "sen" | "sfs" | "sfx" | "sh" | "shar" | "shk" => "archive",
        "shr" | "sit" | "spt" | "sqx" | "sqz" | "swm" | "sys" | "tar" | "tax" | "tax2015" => {
            "archive"
        }
        "taz" | "tbz" | "tbz2" | "tg" | "tgz" | "tlz" | "tlzma" | "ttc" | "txz" | "tz" => "archive",
        "uc2" | "uha" | "uzip" | "vhd" | "vhdx" | "vsi" | "wad" | "war" | "wim" | "wot" => {
            "archive"
        }
        "xef" | "xez" | "xmcdz" | "xpi" | "xx" | "xz" | "y" | "yz" | "z" | "z01" => "archive",
        "z02" | "z03" | "z04" | "zap" | "zfsendtotarget" | "zi" | "zip" | "zipx" | "zix" | "zl" => {
            "archive"
        }
        "zoo" | "zpi" | "zz" => "archive",
        // Bookmarks (1 extensions — REF-SIGNATURES §5.3)
        "bookmarks" => "bookmarks",
        _ => "other",
    }
}

/// Extension unification groups (FilterFolder.ini `SumaryFileType`):
/// families the summary view counts as ONE type. Input: lowercase extension
/// without the dot. `None` = no group.
pub fn summary_group(ext: &str) -> Option<&'static str> {
    match ext {
        "ai" | "pdf" => Some("ai/pdf"),
        "aif" | "aiff" => Some("aif/aiff"),
        "asf" | "wma" | "wmv" => Some("asf/wma/wmv"),
        "htm" | "html" => Some("htm/html"),
        "jpeg" | "jpg" => Some("jpeg/jpg"),
        "m4a" | "m4p" | "m4v" | "mp4" => Some("m4a/m4p/m4v/mp4"),
        "mkv" | "webm" => Some("mkv/webm"),
        "mov" | "mpeg" | "mpg" => Some("mov/mpeg/mpg"),
        "rm" | "rmvb" => Some("rm/rmvb"),
        "tif" | "tiff" => Some("tif/tiff"),
        "docx" | "pptx" | "xlsx" | "zip" => Some("docx/pptx/xlsx/zip"),
        _ => None,
    }
}

/// The priority tier + within-tier sort key for an extension
/// (PriorityDisplayType.xml port, REF-SIGNATURES §5.4). Tier: Picture 0,
/// Video 1, Document 2, Audio 3, Archive 4. Extensions outside the 35
/// alias entries get tier 5 / key 0 — outside every display tier (the
/// reference orders only its 5 tiers; PARITY-DELTAS D16 records the
/// tie-break: stable by extension name).
pub fn priority_rank(ext: &str) -> (u8, u8) {
    match ext {
        // Picture (tier 0)
        "jpg" => (0, 0),
        "png" => (0, 1),
        "jpeg" => (0, 2),
        "gif" => (0, 3),
        "tif" => (0, 4),
        "eps" => (0, 5),
        "psd" => (0, 6),
        "bmp" => (0, 7),
        "ico" => (0, 8),
        // Video (tier 1)
        "mp4" => (1, 0),
        "mov" => (1, 1),
        "avi" => (1, 2),
        "swf" => (1, 3),
        "m4v" => (1, 4),
        "fla" => (1, 5),
        "wmv" => (1, 6),
        // Document (tier 2)
        "doc" => (2, 0),
        "docx" => (2, 1),
        "pdf" => (2, 2),
        "xls" => (2, 3),
        "xlsx" => (2, 4),
        "ppt" => (2, 5),
        "pptx" => (2, 6),
        // Audio (tier 3)
        "mp3" => (3, 0),
        "wav" => (3, 1),
        "wma" => (3, 2),
        "m4a" => (3, 3),
        "ape" => (3, 4),
        "flac" => (3, 5),
        "aac" => (3, 6),
        // Archive (tier 4)
        "zip" => (4, 0),
        "rar" => (4, 1),
        "7z" => (4, 2),
        "tar" => (4, 3),
        "gzip" => (4, 4),
        _ => (5, 0),
    }
}

/// Magic-byte sniff, re-based on the ported u32 magic-key registry
/// (signatures::magic — T17's entry surface, ROADMAP item 4). The
/// observable surface: the reference's own registry dispatch reads the
/// first FOUR bytes, so the PNG check widens from the 8-byte signature to
/// the registry's 4-byte key and the JPEG check narrows from the 3-byte
/// `\xFF\xD8\xFF` prefix to the registry's four enumerated keys
/// (E0/E1/DB/EE) — PARITY-DELTAS D22. Returns None when no key fires —
/// never a guess.
pub fn sniff(head: &[u8]) -> Option<&'static str> {
    // The registry's LE-u32 keys (census §3): PNG 0x474e5089, the four
    // JPEG keys, PDF 0x46445025 ("%PDF"), ZIP 0x04034b50.
    match crate::signatures::magic::dispatch_u32(head)?.key {
        0x474e_5089 => Some("png"),
        0xe0ff_d8ff | 0xe1ff_d8ff | 0xdbff_d8ff | 0xeeff_d8ff => Some("jpeg"),
        0x4644_5025 => Some("pdf"),
        0x0403_4b50 => Some("zip"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// FileFilter.xml membership (REF-SIGNATURES §5.1-5.3, erratum #5: 8
    /// categories / 1,481 unique extensions): spot members per category,
    /// verified against the corpus config's own census.
    #[test]
    fn filefilter_membership() {
        // Graphic
        assert_eq!(category("photo.JPG"), "graphics");
        assert_eq!(category("raw.nef"), "graphics");
        assert_eq!(category("shot.heic"), "graphics");
        assert_eq!(category("icon.ico"), "graphics");
        // Document
        assert_eq!(category("report.pdf"), "document");
        assert_eq!(category("notes.md"), "document");
        assert_eq!(category("data.csv"), "document");
        assert_eq!(category("main.cpp"), "document");
        // Email
        assert_eq!(category("mail.eml"), "email");
        assert_eq!(category("archive.pst"), "email");
        // Audio
        assert_eq!(category("song.flac"), "audio");
        assert_eq!(category("song.mp3"), "audio");
        assert_eq!(category("podcast.m4a"), "audio");
        // Video — m4b is a Video member in FileFilter.xml (verified census)
        assert_eq!(category("clip.mkv"), "video");
        assert_eq!(category("clip.mp4"), "video");
        assert_eq!(category("clip.m2ts"), "video");
        assert_eq!(category("audiobook.m4b"), "video");
        // Archive
        assert_eq!(category("bundle.7z"), "archive");
        assert_eq!(category("disk.iso"), "archive");
        assert_eq!(category("pack.apk"), "archive");
        // Bookmarks
        assert_eq!(category("marks.bookmarks"), "bookmarks");
        // Unknown → the Other catch-all (0 listed extensions by design)
        assert_eq!(category("data.zzzz"), "other");
        // No dot → the product's no-extension bucket
        assert_eq!(category("Makefile"), "no-extension");
        // ".gitignore": the dot-lead name's "extension" is empty — NTFS/Win32
        // treat the lead dot as part of the name, not an extension separator.
        assert_eq!(category(".gitignore"), "no-extension");
    }

    /// The md cross-category duplicate resolves to Document (FileFilter.xml
    /// document order: the Document category precedes Archive — the
    /// reference's classification pass walks the categories in file order).
    #[test]
    fn cross_category_duplicate_resolves_to_first() {
        assert_eq!(category("notes.md"), "document");
        assert_eq!(category("clip.ari"), "video"); // Video precedes Archive
    }

    /// Junk filter — FilterFolder.ini verbatim lists (REF-SIGNATURES §6).
    #[test]
    fn junk_filter_lists() {
        // FolderName
        assert!(is_junk_folder("Config.Msi"));
        assert!(is_junk_folder("$Windows.~BT"));
        assert!(!is_junk_folder("Documents"));
        // FatFilterName: the localized New-Folder set + SVI + BitLocker artifacts
        assert!(is_junk_folder("New Folder"));
        assert!(is_junk_folder("新建文件夹"));
        assert!(is_junk_folder("System Volume Information"));
        assert!(is_junk_folder("FveDecryptedVolumeFolder"));
        assert!(!is_junk_folder("My Documents"));
        // FileName
        assert!(is_junk_file("desktop.ini"));
        assert!(is_junk_file("$UsnJrnl"));
        assert!(is_junk_file(".DS_Store"));
        assert!(!is_junk_file("notes.txt"));
        // Equality, never substring (D10)
        assert!(!is_junk_file("desktop.ini.bak"));
        assert!(!is_junk_folder("Config.Msi.backup"));
    }

    /// PriorityDisplayType.xml tiers + 2-digit within-tier keys (§5.4).
    #[test]
    fn priority_tiers_and_keys() {
        // Tier order: Picture 0, Video 1, Document 2, Audio 3, Archive 4.
        let (jpg_t, jpg_k) = priority_rank("jpg");
        let (mp4_t, _) = priority_rank("mp4");
        let (doc_t, _) = priority_rank("doc");
        let (mp3_t, _) = priority_rank("mp3");
        let (zip_t, _) = priority_rank("zip");
        assert_eq!((jpg_t, mp4_t, doc_t, mp3_t, zip_t), (0, 1, 2, 3, 4));
        // Within-tier keys follow the alias digits: jpg 00 < png 01 < jpeg 02.
        assert_eq!(jpg_k, 0);
        assert!(priority_rank("png").1 > jpg_k);
        assert!(priority_rank("jpeg").1 > priority_rank("png").1);
        // Outside the 35 aliases: tier 5 — after every display tier.
        assert_eq!(priority_rank("zzz"), (5, 0));
        // gzip is the 04 key of the Archive tier.
        assert_eq!(priority_rank("gzip"), (4, 4));
    }

    /// SumaryFileType unification groups (§6): families counted as one.
    /// The group's member ORDER preserves the config's own listing order
    /// (jpg_jpeg → "jpeg/jpg" as listed; never re-sorted).
    #[test]
    fn summary_groups() {
        assert_eq!(summary_group("jpg"), Some("jpeg/jpg"));
        assert_eq!(summary_group("jpeg"), Some("jpeg/jpg"));
        assert_eq!(summary_group("aif"), Some("aif/aiff"));
        assert_eq!(summary_group("aiff"), Some("aif/aiff"));
        assert_eq!(summary_group("mp4"), Some("m4a/m4p/m4v/mp4"));
        assert_eq!(summary_group("docx"), Some("docx/pptx/xlsx/zip"));
        assert_eq!(summary_group("zzz"), None);
    }

    /// Magic sniff through the registry dispatch: the four labels the
    /// surface always answered, now resolved through the ported u32 keys.
    #[test]
    fn magic_sniff() {
        assert_eq!(
            sniff(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]),
            Some("png")
        );
        // The registry's 4-byte dispatch (D22): PNG with the key alone;
        // JPEG through each of the four enumerated keys; unknown → None.
        assert_eq!(sniff(&[0x89, b'P', b'N', b'G']), Some("png"));
        assert_eq!(sniff(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("jpeg"));
        assert_eq!(sniff(&[0xFF, 0xD8, 0xFF, 0xE1]), Some("jpeg"));
        assert_eq!(sniff(&[0xFF, 0xD8, 0xFF, 0xDB]), Some("jpeg"));
        assert_eq!(sniff(&[0xFF, 0xD8, 0xFF, 0xEE]), Some("jpeg"));
        assert_eq!(sniff(b"%PDF"), Some("pdf"));
        assert_eq!(sniff(&[0x50, 0x4B, 0x03, 0x04]), Some("zip"));
        assert_eq!(sniff(b"hello"), None);
        // A JPEG variant outside the four enumerated keys (D22: the
        // pre-port 3-byte prefix accepted it; the registry dispatch does
        // not).
        assert_eq!(sniff(&[0xFF, 0xD8, 0xFF, 0xE2]), None);
        // Registry formats outside the four labels stay None — sniff's
        // observable contract is the four.
        assert_eq!(sniff(b"BM\x00\x00"), None);
    }
}

#[cfg(test)]
mod fidelity {
    //! Corpus-fidelity test: the ported membership table against the FULL
    //! FileFilter.xml census (every unique (extension, category) pair, in
    //! config document order — the reference's classification pass walks
    //! categories in file order, so a cross-category duplicate resolves to
    //! the FIRST category in document order). The pair list is functional
    //! data derived from the corpus config (ADR 0003), generated mechanically
    //! from `og-codebase/FileFilter.xml` (REF-SIGNATURES §5.2: 8 categories,
    //! 1,481 unique extensions, 1,483 first-category pairs after the 2
    //! cross-category duplicates).
    use super::*;

    #[test]
    fn membership_matches_the_corpus_census() {
        let pairs: &[(&str, &str)] = include!("filefilter_pairs.rs");
        for (ext, cat) in pairs {
            let name = format!("probe.{ext}");
            assert_eq!(
                category(&name),
                category_id(cat),
                "extension {ext} must classify per the corpus FileFilter.xml"
            );
        }
    }

    fn category_id(reference_name: &str) -> &'static str {
        match reference_name {
            "Graphic" => "graphics",
            "Document" => "document",
            "Email" => "email",
            "Audio" => "audio",
            "Video" => "video",
            "Other" => "other",
            "Archive" => "archive",
            "Bookmarks" => "bookmarks",
            _ => unreachable!("the census has exactly 8 categories"),
        }
    }
}
