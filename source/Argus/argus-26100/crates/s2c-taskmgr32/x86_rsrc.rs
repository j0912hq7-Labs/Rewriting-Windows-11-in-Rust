//! Build-time adapter for the single, data-only resource object produced by
//! s2c-win-hardening. Both ABIs represent a resource RVA as a 32-bit field.
//! https://learn.microsoft.com/windows/win32/debug/pe-format

const AMD64: u16 = 0x8664;
const I386: u16 = 0x014c;
const ADDR32NB: u16 = 3;
const DIR32NB: u16 = 7;

fn word(data: &[u8], pos: usize) -> Result<u16, &'static str> {
    let raw = data
        .get(pos..)
        .and_then(|rest| rest.first_chunk::<2>())
        .ok_or("truncated COFF word")?;
    Ok(u16::from_le_bytes(*raw))
}

fn dword(data: &[u8], pos: usize) -> Result<usize, &'static str> {
    let raw = data
        .get(pos..)
        .and_then(|rest| rest.first_chunk::<4>())
        .ok_or("truncated COFF dword")?;
    Ok(u32::from_le_bytes(*raw) as usize)
}

/// Accept only the exact object layout emitted by this project's resource
/// builder. Never reinterpret instruction bytes, imported symbols or a PE.
pub fn i386_rsrc(mut data: Vec<u8>) -> Result<Vec<u8>, &'static str> {
    if word(&data, 0)? != AMD64
        || word(&data, 2)? != 1
        || dword(&data, 12)? != 1
        || dword(&data, 16)? != 0
        || data.get(20..28) != Some(b".rsrc\0\0\0")
        || dword(&data, 40)? != 60
        || dword(&data, 48)? != 0
        || word(&data, 54)? != 0
        || dword(&data, 56)? != 0x4000_0040
    {
        return Err("expected one read-only AMD64 .rsrc section");
    }
    let size = dword(&data, 36)?;
    let reloc = dword(&data, 44)?;
    let count = usize::from(word(&data, 52)?);
    let symbols = dword(&data, 8)?;
    if count == 0
        || 60usize.checked_add(size) != Some(reloc)
        || reloc.checked_add(count * 10) != Some(symbols)
        || symbols.checked_add(22) != Some(data.len())
        || &data[symbols..symbols + 8] != b".rsrc\0\0\0"
        || dword(&data, symbols + 8)? != 0
        || dword(&data, symbols + 12)? != 1
        || word(&data, symbols + 16)? != 3
        || dword(&data, symbols + 18)? != 4
    {
        return Err("unexpected resource bounds or section symbol");
    }
    let rsrc = &data[60..reloc];
    let mut seen = std::collections::BTreeSet::new();
    for pos in (reloc..symbols).step_by(10) {
        let site = dword(&data, pos)?;
        if dword(&data, pos + 4)? != 0
            || word(&data, pos + 8)? != ADDR32NB
            || !site.is_multiple_of(4)
            || !seen.insert(site)
            || site.checked_add(16).is_none_or(|end| end > size)
        {
            return Err("invalid .rsrc relocation");
        }
        let start = dword(rsrc, site)?;
        let bytes = dword(rsrc, site + 4)?;
        if start < site + 16 || bytes == 0 || start.checked_add(bytes).is_none_or(|end| end > size)
        {
            return Err("resource entry outside the section");
        }
    }
    data[..2].copy_from_slice(&I386.to_le_bytes());
    for pos in (reloc..symbols).step_by(10) {
        data[pos + 8..pos + 10].copy_from_slice(&DIR32NB.to_le_bytes());
    }
    // The only section is non-executable resource data. Declare that the
    // object has no unsafe exception handlers so /SAFESEH remains enabled.
    // This standard i386 COFF feature symbol precedes the string table.
    data[12..16].copy_from_slice(&2u32.to_le_bytes());
    data.truncate(symbols + 18);
    data.extend_from_slice(b"@feat.00");
    data.extend_from_slice(&1u32.to_le_bytes());
    data.extend_from_slice(&(-1i16).to_le_bytes());
    data.extend_from_slice(&[0, 0, 3, 0]); // Type, static storage, no auxiliaries.
    data.extend_from_slice(&4u32.to_le_bytes());
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn object() -> Vec<u8> {
        let mut b = vec![0u8; 132];
        for (at, value) in [
            (0, 0x0001_8664u32),
            (8, 110),
            (12, 1),
            (36, 40),
            (40, 60),
            (44, 100),
            (52, 1),
            (56, 0x4000_0040),
            (60, 32),
            (64, 8),
            (108, 3),
            (122, 1),
            (126, 3),
            (128, 4),
        ] {
            b[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        b[20..28].copy_from_slice(b".rsrc\0\0\0");
        b[110..118].copy_from_slice(b".rsrc\0\0\0");
        b
    }

    #[test]
    fn retains_resource_data_and_declares_safeseh_for_the_i386_object() {
        let original = object();
        let result = i386_rsrc(original.clone()).unwrap();
        assert_eq!(word(&result, 0), Ok(I386));
        assert_eq!(word(&result, 108), Ok(DIR32NB));
        assert_eq!(&result[2..12], &original[2..12]);
        assert_eq!(dword(&result, 12), Ok(2));
        assert_eq!(&result[16..108], &original[16..108]);
        assert_eq!(&result[110..128], &original[110..128]);
        assert_eq!(&result[128..136], b"@feat.00");
        assert_eq!(dword(&result, 136), Ok(1));
        assert_eq!(word(&result, 140), Ok(0xffff));
        assert_eq!(&result[142..146], &[0, 0, 3, 0]);
        assert_eq!(&result[146..], &original[128..]);
    }

    #[test]
    fn rejects_truncation_and_invalid_boundaries() {
        let original = object();
        for end in 0..original.len() {
            assert!(i386_rsrc(original[..end].to_vec()).is_err());
        }
        for at in [
            0, 2, 8, 12, 16, 20, 36, 40, 44, 48, 52, 54, 56, 60, 64, 100, 104, 108, 110, 122, 126,
            128,
        ] {
            let mut bad = original.clone();
            bad[at..at + 4].fill(0xff);
            assert!(i386_rsrc(bad).is_err(), "offset {at}");
        }
    }
}
