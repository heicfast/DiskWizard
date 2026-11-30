#![no_main]
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = diskwizard_core::ntfs::runlist::decode(data);
});
