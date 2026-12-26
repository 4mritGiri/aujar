//! A zip file without compression, for giving away all notes at once.

fn checksum(bytes: &[u8]) -> u32 {
    let mut all = u32::MAX;

    for byte in bytes {
        all ^= u32::from(*byte);

        for _ in 0..8 {
            all = (all >> 1) ^ (0xedb8_8320 & (all & 1).wrapping_neg());
        }
    }

    !all
}

/// The files, each with its path. Names are UTF-8.
pub fn pack(files: &[(String, Vec<u8>)]) -> Option<Vec<u8>> {
    let mut out: Vec<u8> = Vec::new();
    let mut index: Vec<u8> = Vec::new();

    for (name, bytes) in files {
        let start = u32::try_from(out.len()).ok()?;
        let size = u32::try_from(bytes.len()).ok()?;
        let length = u16::try_from(name.len()).ok()?;
        let mut about = Vec::new();

        // Version, UTF-8 names, stored, and 1 January 1980.
        for part in [20_u16, 0x800, 0, 0, 0x21] {
            about.extend(part.to_le_bytes());
        }

        about.extend(checksum(bytes).to_le_bytes());
        about.extend(size.to_le_bytes());
        about.extend(size.to_le_bytes());
        about.extend(length.to_le_bytes());
        about.extend([0; 2]);

        out.extend(b"PK\x03\x04");
        out.extend(&about);
        out.extend(name.as_bytes());
        out.extend(bytes);

        index.extend(b"PK\x01\x02");
        index.extend(20_u16.to_le_bytes());
        index.extend(&about);
        index.extend([0; 10]);
        index.extend(start.to_le_bytes());
        index.extend(name.as_bytes());
    }

    let start = u32::try_from(out.len()).ok()?;
    let count = u16::try_from(files.len()).ok()?;

    out.extend(&index);
    out.extend(b"PK\x05\x06");
    out.extend([0; 4]);
    out.extend(count.to_le_bytes());
    out.extend(count.to_le_bytes());
    out.extend(u32::try_from(index.len()).ok()?.to_le_bytes());
    out.extend(start.to_le_bytes());
    out.extend([0; 2]);
    Some(out)
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_packed() {
        assert_eq!(checksum(b"123456789"), 0xcbf4_3926);

        let zip = pack(&[("a.md".to_owned(), b"one".to_vec())]).unwrap();

        // 30 + 4 + 3, 46 + 4, 22.
        assert_eq!(zip.len(), 109);
        assert!(zip.starts_with(b"PK\x03\x04"));
        assert!(zip[37..].starts_with(b"PK\x01\x02"));
        assert!(zip[87..].starts_with(b"PK\x05\x06"));
    }
}

// endregion: --- Tests
