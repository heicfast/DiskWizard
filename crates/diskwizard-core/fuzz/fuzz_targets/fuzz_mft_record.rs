#![no_main]
// Fuzz the MFT record parser + USA fixup: no crash, no panic, no unbounded loop.
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if data.len() < 1024 {
        return;
    }
    let mut buf = data[..1024].to_vec();
    let _ = diskwizard_core::ntfs::record::validate_and_fixup(&mut buf, 512);
    let _ = diskwizard_core::ntfs::record::parse_header(&buf);
});
