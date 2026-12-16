use anyhow::{anyhow, Result};
use std::{io::Read, path::Path};
/// Read one array from an `.npz` (zip of `.npy`) as `f32`, returning (data, shape).
pub fn read_npz_array(npz_path: &Path, name: &str) -> Result<(Vec<f32>, Vec<usize>)> {
    let file = std::fs::File::open(npz_path)?;
    let mut zip = zip::ZipArchive::new(file)?;
    let entry_name = format!("{}.npy", name);

    let mut buf = Vec::new();
    {
        let mut entry = zip
            .by_name(&entry_name)
            .map_err(|_| anyhow!("{} not found in {}", entry_name, npz_path.display()))?;
        entry.read_to_end(&mut buf)?;
    }
    parse_npy(&buf)
}

/// Minimal `.npy` v1/v2 parser → f32 data + shape. Supports `<f4` and `<f8`,
/// C-contiguous (fortran_order == False).
fn parse_npy(bytes: &[u8]) -> Result<(Vec<f32>, Vec<usize>)> {
    if bytes.len() < 10 || &bytes[0..6] != b"\x93NUMPY" {
        return Err(anyhow!("Not a .npy file"));
    }
    let major = bytes[6];
    let (header_len, header_start) = if major >= 2 {
        let hl = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
        (hl, 12usize)
    } else {
        let hl = u16::from_le_bytes([bytes[8], bytes[9]]) as usize;
        (hl, 10usize)
    };
    let header = std::str::from_utf8(&bytes[header_start..header_start + header_len])?;

    let descr = extract_between(header, "'descr':", ",")
        .or_else(|| extract_between(header, "'descr': ", ","))
        .ok_or_else(|| anyhow!("npy: no descr"))?;
    let descr = descr.trim().trim_matches('\'');
    let fortran = header.contains("'fortran_order': True");
    if fortran {
        return Err(anyhow!("npy: fortran_order not supported"));
    }

    // shape tuple
    let shape_str =
        extract_between(header, "'shape':", ")").ok_or_else(|| anyhow!("npy: no shape"))?;
    let shape: Vec<usize> = shape_str
        .trim()
        .trim_start_matches('(')
        .split(',')
        .filter_map(|s| s.trim().parse::<usize>().ok())
        .collect();

    let data_start = header_start + header_len;
    let raw = &bytes[data_start..];

    let data: Vec<f32> = match descr {
        d if d.ends_with("f4") => raw
            .chunks_exact(4)
            .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect(),
        d if d.ends_with("f8") => raw
            .chunks_exact(8)
            .map(|c| f64::from_le_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]]) as f32)
            .collect(),
        other => return Err(anyhow!("npy: unsupported dtype {}", other)),
    };

    Ok((data, shape))
}

fn extract_between(s: &str, start: &str, end: &str) -> Option<String> {
    let i = s.find(start)? + start.len();
    let rest = &s[i..];
    let j = rest.find(end)?;
    Some(rest[..j].to_string())
}
