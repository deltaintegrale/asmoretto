// SPDX-License-Identifier: GPL-3.0-only
//! Unpacks the zip appended to this program.
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Component, Path};

const BROKEN: &str = "This copy of Asmoretto.exe is damaged. Download it again.";
fn u16_(b: &[u8], i: usize) -> usize { u16::from_le_bytes([b[i], b[i + 1]]) as usize }
fn u32_(b: &[u8], i: usize) -> usize { u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]) as usize }

/// Unpacks everything into `to`. `far` receives the progress (0 to 1) and returns false to cancel.
pub fn all(to: &Path, far: impl Fn(f32) -> bool) -> Result<(), String> {
    let bad = |_| BROKEN.to_string();
    let mut f = File::open(std::env::current_exe().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let len = f.metadata().map_err(|e| e.to_string())?.len();
    // find the end-of-central-directory record
    let tail = len.min(70_000); f.seek(SeekFrom::Start(len - tail)).map_err(bad)?;
    let mut b = vec![]; f.read_to_end(&mut b).map_err(bad)?;
    let e = b.windows(4).rposition(|w| w == b"PK\x05\x06").filter(|e| e + 22 <= b.len()).ok_or(BROKEN)?;
    let (count, size, start) = (u16_(&b, e + 10), u32_(&b, e + 12) as u64, u32_(&b, e + 16) as u64);
    let list = (len - tail + e as u64).checked_sub(size).ok_or(BROKEN)?; let base = list.checked_sub(start).ok_or(BROKEN)?;
    f.seek(SeekFrom::Start(list)).map_err(bad)?; let mut l = vec![0; size as usize]; f.read_exact(&mut l).map_err(bad)?;
    let mut i = 0;
    for n in 0..count {
        if l.len() < i + 46 || &l[i..i + 4] != b"PK\x01\x02" { return Err(BROKEN.into()) }
        let (how, packed, full, name, at) = (u16_(&l, i + 10), u32_(&l, i + 20), u32_(&l, i + 24), u16_(&l, i + 28), u32_(&l, i + 42) as u64);
        let name_ = std::str::from_utf8(l.get(i + 46..i + 46 + name).ok_or(BROKEN)?).map_err(|_| BROKEN)?.to_string();
        i += 46 + name + u16_(&l, i + 30) + u16_(&l, i + 32);
        if name_.ends_with('/') { continue }
        let p = Path::new(&name_); if p.components().any(|c| !matches!(c, Component::Normal(_))) { return Err(BROKEN.into()) }
        let mut h = [0; 30]; f.seek(SeekFrom::Start(base + at)).map_err(bad)?; f.read_exact(&mut h).map_err(bad)?;
        f.seek(SeekFrom::Current((u16_(&h, 26) + u16_(&h, 28)) as i64)).map_err(bad)?;
        let mut d = vec![0; packed]; f.read_exact(&mut d).map_err(bad)?;
        if how == 8 { d = miniz_oxide::inflate::decompress_to_vec_with_limit(&d, full).map_err(|_| BROKEN)? }
        if d.len() != full { return Err(BROKEN.into()) }
        let p = to.join(p); if let Some(q) = p.parent() { fs::create_dir_all(q).map_err(|e| e.to_string())? }
        fs::write(&p, d).map_err(|e| format!("Unpacking to the temporary folder failed: {e}"))?;
        if !far(n as f32 / count as f32) { return Err(String::new()) }
    }
    Ok(())
}
