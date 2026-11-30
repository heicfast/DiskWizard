//! Category classification from file name (extension) and content magic
//! bytes. This is categorization, NOT carving — no recovery decisions derive
//! from it (BUILD-PLAN §5).

pub fn category(name: &str) -> &'static str {
    let lower = name.to_ascii_lowercase();
    if !lower.contains('.') {
        return "no-extension";
    }
    let ext = lower.rsplit('.').next().unwrap_or("");
    match ext {
        "jpg" | "jpeg" | "png" | "gif" | "bmp" | "webp" | "heic" | "tiff" | "raw" | "cr2"
        | "nef" => "images",
        "mp4" | "mov" | "avi" | "mkv" | "wmv" | "m4v" | "mpg" | "mpeg" => "video",
        "mp3" | "wav" | "flac" | "aac" | "ogg" | "wma" | "m4a" => "audio",
        "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "odt" | "ods" | "txt" | "md"
        | "csv" => "documents",
        "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" | "xz" => "archives",
        "exe" | "dll" | "msi" | "sys" => "applications",
        "" => "no-extension",
        _ => "other",
    }
}

/// Magic-byte sniff (honest: only formats with unambiguous, well-known
/// signatures; returns None when unknown — never a guess).
pub fn sniff(head: &[u8]) -> Option<&'static str> {
    if head.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Some("png");
    }
    if head.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some("jpeg");
    }
    if head.starts_with(b"%PDF") {
        return Some("pdf");
    }
    if head.starts_with(&[0x50, 0x4B, 0x03, 0x04]) {
        return Some("zip");
    }
    None
}

#[cfg(test)]
mod tests {
    #[test]
    fn categories_and_magic() {
        assert_eq!(super::category("photo.JPG"), "images");
        assert_eq!(super::category("archive.tar.gz"), "archives");
        assert_eq!(super::category("Makefile"), "no-extension");
        assert_eq!(
            super::sniff(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]),
            Some("png")
        );
        assert_eq!(super::sniff(b"hello"), None);
    }
}
