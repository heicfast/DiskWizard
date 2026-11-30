//! Attribute headers: resident and non-resident layouts (REF-NTFS-DEEP.md;
//! REF-FORENSIC.md — TSK). $ATTRIBUTE_LIST following is bounded and
//! cycle-guarded (see mft.rs); this module only decodes what is in the record.

use super::{read_u16, read_u32, read_u64};
use crate::error::{Error, Result};

pub const ATTR_STANDARD_INFORMATION: u32 = 0x10;
pub const ATTR_ATTRIBUTE_LIST: u32 = 0x20;
pub const ATTR_FILE_NAME: u32 = 0x30;
pub const ATTR_VOLUME_NAME: u32 = 0x60;
pub const ATTR_VOLUME_INFORMATION: u32 = 0x70;
pub const ATTR_DATA: u32 = 0x80;
pub const ATTR_INDEX_ROOT: u32 = 0x90;
pub const ATTR_INDEX_ALLOCATION: u32 = 0xA0;
pub const ATTR_BITMAP: u32 = 0xB0;

pub const ATTR_FLAG_COMPRESSED: u16 = 0x0001;
pub const ATTR_FLAG_ENCRYPTED: u16 = 0x4000;
pub const ATTR_FLAG_SPARSE: u16 = 0x8000;

pub const MAX_ATTRIBUTES: usize = 1024;

#[derive(Debug, Clone)]
pub struct Resident {
    /// Absolute offset of the content within the record buffer.
    pub content_offset: usize,
    pub content_len: u32,
}

#[derive(Debug, Clone)]
pub struct NonResident {
    pub start_vcn: u64,
    pub last_vcn: u64,
    /// Absolute offset of the runlist within the record buffer.
    pub runlist_offset: usize,
    pub runlist_len: usize,
    pub allocated_size: u64,
    pub real_size: u64,
    pub initialized_size: u64,
    pub compressed: bool,
    pub encrypted: bool,
    pub sparse: bool,
}

#[derive(Debug, Clone)]
pub enum AttrData {
    Resident(Resident),
    NonResident(NonResident),
}

#[derive(Debug, Clone)]
pub struct Attribute {
    pub attr_type: u32,
    pub id: u16,
    pub name: Option<String>,
    pub data: AttrData,
}

impl Attribute {
    pub fn is_unnamed(&self) -> bool {
        self.name.is_none()
    }
    pub fn name_is(&self, want: &str) -> bool {
        self.name.as_deref() == Some(want)
    }
}

fn decode_name(buf: &[u8], offset: usize, chars: usize) -> Result<String> {
    let end = offset
        .checked_add(chars * 2)
        .ok_or_else(|| Error::parse("attribute name length overflow", offset))?;
    if end > buf.len() {
        return Err(Error::parse("attribute name overruns record", offset));
    }
    let units: Vec<u16> = (0..chars)
        .map(|i| u16::from_le_bytes([buf[offset + 2 * i], buf[offset + 2 * i + 1]]))
        .collect();
    Ok(String::from_utf16_lossy(&units))
}

/// Iterate attributes from `start` (the record's attributes offset) within
/// `end` (the record's used size). Stops at the 0xFFFFFFFF end marker.
pub fn iterate(buf: &[u8], start: usize, end: usize) -> Result<Vec<Attribute>> {
    if end > buf.len() {
        return Err(Error::parse("attribute end beyond record", start));
    }
    let mut out = Vec::new();
    let mut off = start;
    loop {
        if off + 4 > end || off + 4 > buf.len() {
            break;
        }
        let attr_type = read_u32(buf, off)?;
        if attr_type == 0xFFFF_FFFF {
            break;
        }
        if off + 0x18 > end {
            return Err(Error::parse("attribute header truncated", off));
        }
        let len = read_u32(buf, off + 4)? as usize;
        if len < 0x18 {
            return Err(Error::parse("attribute length below minimum", off));
        }
        if off.checked_add(len).is_none_or(|e| e > end) {
            return Err(Error::parse("attribute length overruns record", off));
        }
        let non_resident = buf[off + 8] != 0;
        let name_len = buf[off + 9] as usize;
        let name_offset = read_u16(buf, off + 10)? as usize;
        let flags = read_u16(buf, off + 12)?;
        let id = read_u16(buf, off + 14)?;
        if name_len > 0 && name_offset + name_len * 2 > len {
            return Err(Error::parse("attribute name overruns attribute", off + 10));
        }
        let name = if name_len > 0 {
            Some(decode_name(buf, off + name_offset, name_len)?)
        } else {
            None
        };
        let data = if !non_resident {
            let content_len = read_u32(buf, off + 16)?;
            let content_offset = read_u16(buf, off + 20)? as usize;
            if content_offset + content_len as usize > len {
                return Err(Error::parse(
                    "resident content overruns attribute",
                    off + 20,
                ));
            }
            AttrData::Resident(Resident {
                content_offset: off + content_offset,
                content_len,
            })
        } else {
            if len < 0x40 {
                return Err(Error::parse(
                    "non-resident attribute shorter than 0x40",
                    off,
                ));
            }
            if off + 0x40 > end {
                return Err(Error::parse("non-resident header truncated", off));
            }
            let start_vcn = read_u64(buf, off + 16)?;
            let last_vcn = read_u64(buf, off + 24)?;
            let runlist_offset = read_u16(buf, off + 32)? as usize;
            let allocated_size = read_u64(buf, off + 40)?;
            let real_size = read_u64(buf, off + 48)?;
            let initialized_size = read_u64(buf, off + 56)?;
            if runlist_offset < 0x40 || runlist_offset > len {
                return Err(Error::parse("runlist offset outside attribute", off + 32));
            }
            AttrData::NonResident(NonResident {
                start_vcn,
                last_vcn,
                runlist_offset: off + runlist_offset,
                runlist_len: len - runlist_offset,
                allocated_size,
                real_size,
                initialized_size,
                compressed: flags & ATTR_FLAG_COMPRESSED != 0,
                encrypted: flags & ATTR_FLAG_ENCRYPTED != 0,
                sparse: flags & ATTR_FLAG_SPARSE != 0,
            })
        };
        out.push(Attribute {
            attr_type,
            id,
            name,
            data,
        });
        off += len;
        if out.len() > MAX_ATTRIBUTES {
            return Err(Error::parse("attribute count exceeds engine bound", off));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Minimal unnamed resident $DATA attribute followed by an end marker.
    fn resident_record(content: &[u8]) -> Vec<u8> {
        let total = 0x18 + content.len();
        let mut b = vec![0u8; total + 4];
        b[0..4].copy_from_slice(&ATTR_DATA.to_le_bytes());
        b[4..8].copy_from_slice(&(total as u32).to_le_bytes());
        b[8] = 0; // resident
        b[9] = 0; // no name
        b[10..12].copy_from_slice(&0x18u16.to_le_bytes()); // name offset
        b[16..20].copy_from_slice(&(content.len() as u32).to_le_bytes());
        b[20..22].copy_from_slice(&0x18u16.to_le_bytes()); // content offset
        b[0x18..0x18 + content.len()].copy_from_slice(content);
        b[total..total + 4].copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
        b
    }

    #[test]
    fn resident_attribute_decodes() {
        let b = resident_record(b"hello");
        let attrs = iterate(&b, 0, b.len() - 4).unwrap();
        assert_eq!(attrs.len(), 1);
        assert_eq!(attrs[0].attr_type, ATTR_DATA);
        assert!(attrs[0].is_unnamed());
        match &attrs[0].data {
            AttrData::Resident(r) => {
                assert_eq!(
                    &b[r.content_offset..r.content_offset + r.content_len as usize],
                    b"hello"
                );
            }
            AttrData::NonResident(_) => panic!("expected resident"),
        }
    }

    #[test]
    fn non_resistant_overrun_rejected() {
        let mut b = resident_record(b"x");
        b[4] = 0xFF; // length field: 0xFF.. huge
        b[5] = 0xFF;
        b[6] = 0x00;
        b[7] = 0x00;
        assert!(iterate(&b, 0, b.len() - 4).is_err());
    }

    fn non_resident_record() -> Vec<u8> {
        // $DATA non-resident: start_vcn 0, last_vcn 3, runlist at 0x40,
        // sizes set; runlist bytes at 0x40: [0x11, 4, 5, 0]
        let mut b = vec![0u8; 0x44];
        b[0..4].copy_from_slice(&ATTR_DATA.to_le_bytes());
        b[4..8].copy_from_slice(&(0x44u32).to_le_bytes());
        b[8] = 1; // non-resident
        b[16..24].copy_from_slice(&0u64.to_le_bytes());
        b[24..32].copy_from_slice(&3u64.to_le_bytes());
        b[32..34].copy_from_slice(&0x40u16.to_le_bytes());
        b[40..48].copy_from_slice(&2048u64.to_le_bytes());
        b[48..56].copy_from_slice(&2048u64.to_le_bytes());
        b[56..64].copy_from_slice(&2048u64.to_le_bytes());
        b[0x40] = 0x11;
        b[0x41] = 4;
        b[0x42] = 5;
        b[0x43] = 0;
        b
    }

    #[test]
    fn non_resident_header_decodes() {
        let b = non_resident_record();
        let attrs = iterate(&b, 0, b.len()).unwrap();
        assert_eq!(attrs.len(), 1);
        match &attrs[0].data {
            AttrData::NonResident(n) => {
                assert_eq!(n.last_vcn, 3);
                assert_eq!(n.real_size, 2048);
                assert_eq!(
                    &b[n.runlist_offset..n.runlist_offset + n.runlist_len],
                    &[0x11, 4, 5, 0]
                );
            }
            AttrData::Resident(_) => panic!("expected non-resident"),
        }
    }
}
