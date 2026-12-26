// SPDX-License-Identifier: GPL-3.0-only
//! Generates the Windows resource file (icon, version information, manifest) without a resource compiler.
fn w16(o: &mut Vec<u8>, v: u16) { o.extend(v.to_le_bytes()) }
fn w32(o: &mut Vec<u8>, v: u32) { o.extend(v.to_le_bytes()) }
fn text(o: &mut Vec<u8>, s: &str) { for c in s.encode_utf16() { w16(o, c) } w16(o, 0) }
fn even(o: &mut Vec<u8>) { while o.len() % 4 != 0 { o.push(0) } }

/// One resource entry: type, id and data.
fn put(o: &mut Vec<u8>, kind: u16, id: u16, data: &[u8]) {
    w32(o, data.len() as u32); w32(o, 32);
    for v in [0xFFFF, kind, 0xFFFF, id] { w16(o, v) }
    w32(o, 0); w16(o, 0x1030); w16(o, if kind == 24 || kind == 0 { 0 } else { 0x409 }); w32(o, 0); w32(o, 0);
    o.extend(data); even(o)
}

/// Draws the glass icon at the given size, as an icon bitmap.
fn glass(n: i32) -> Vec<u8> {
    let color = |x: f32, y: f32| -> [f32; 3] {
        let side = 0.29 + (y - 0.21) / 0.61 * 0.08;
        if !(0.21..0.82).contains(&y) || x < side || x > 1.0 - side { [59.0, 17.0, 45.0] }
        else if y < 0.43 || y > 0.785 || x < side + 0.02 || x > 0.98 - side { [245.0, 225.0, 235.0] }
        else { [228.0, 62.0, 128.0] }
    };
    let mut o = vec![];
    for v in [40, n as u32, 2 * n as u32, 1 | 32 << 16, 0, (n * n * 4) as u32, 0, 0, 0, 0] { w32(&mut o, v) }
    for y in (0..n).rev() { for x in 0..n {
        let mut c = [0.0f32; 3];
        for i in 0..16 { let p = color((x as f32 + (i % 4) as f32 / 4.0 + 0.125) / n as f32, (y as f32 + (i / 4) as f32 / 4.0 + 0.125) / n as f32); for k in 0..3 { c[k] += p[k] / 16.0 } }
        o.extend([c[2] as u8, c[1] as u8, c[0] as u8, 255])
    } }
    o.resize(o.len() + ((n + 31) / 32 * 4 * n) as usize, 0);
    o
}

/// A block of the version information: name, value, child blocks.
fn block(name: &str, value: &[u8], words: Option<usize>, inside: &[Vec<u8>]) -> Vec<u8> {
    let mut o = vec![]; w16(&mut o, 0); w16(&mut o, words.unwrap_or(value.len()) as u16); w16(&mut o, words.is_some() as u16);
    text(&mut o, name); even(&mut o); o.extend(value);
    for b in inside { even(&mut o); o.extend(b) }
    let n = o.len() as u16; o[..2].copy_from_slice(&n.to_le_bytes()); o
}
fn version(v: &str) -> Vec<u8> {
    let p: Vec<u32> = v.split('.').map(|x| x.parse().unwrap_or(0)).collect();
    let mut f = vec![]; let (hi, lo) = (p[0] << 16 | p[1], p[2] << 16);
    for x in [0xFEEF04BD, 0x10000, hi, lo, hi, lo, 0x3F, 0, 0x40004, 1, 0, 0, 0] { w32(&mut f, x) }
    let line = |k: &str, s: &str| { let mut b = vec![]; text(&mut b, s); block(k, &b, Some(b.len() / 2), &[]) };
    let lines = [line("FileDescription", "Asmoretto"), line("ProductName", "Asmoretto"), line("FileVersion", v), line("ProductVersion", v), line("OriginalFilename", "Asmoretto.exe"), line("LegalCopyright", "GPL-3.0-only"),
        line("Comments", "Makes an Android app from the folder of the game you own. Holds no file of the game.")];
    let table = block("040904B0", &[], Some(0), &lines);
    let mut lang = vec![]; w16(&mut lang, 0x409); w16(&mut lang, 0x4B0);
    block("VS_VERSION_INFO", &f, None, &[block("StringFileInfo", &[], Some(0), &[table]), block("VarFileInfo", &[], Some(0), &[block("Translation", &lang, None, &[])])])
}

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
<dependency><dependentAssembly><assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/></dependentAssembly></dependency>
<trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security></trustInfo>
<compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application><supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/></application></compatibility>
<application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings><dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness><longPathAware xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">true</longPathAware></windowsSettings></application>
</assembly>"#;

fn main() {
    println!("cargo:rerun-if-changed=build.rs"); println!("cargo:rerun-if-changed=Cargo.toml");
    let mut o = vec![];
    w32(&mut o, 0); w32(&mut o, 32); for v in [0xFFFFu16, 0, 0xFFFF, 0] { w16(&mut o, v) } o.resize(32, 0);
    let sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256];
    let mut list = vec![]; for v in [0, 1, sizes.len() as u16] { w16(&mut list, v) }
    for (i, n) in sizes.iter().enumerate() {
        let b = glass(*n); put(&mut o, 3, i as u16 + 1, &b);
        list.extend([*n as u8, *n as u8, 0, 0]); w16(&mut list, 1); w16(&mut list, 32); w32(&mut list, b.len() as u32); w16(&mut list, i as u16 + 1);
    }
    put(&mut o, 14, 1, &list); put(&mut o, 16, 1, &version(&std::env::var("CARGO_PKG_VERSION").unwrap())); put(&mut o, 24, 1, MANIFEST.as_bytes());
    let p = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("asmoretto.res"); std::fs::write(&p, o).unwrap();
    println!("cargo:rustc-link-arg-bins={}", p.display());
    // reproducible build: no timestamp and no local paths in the binary
    println!("cargo:rustc-link-arg-bins=/MANIFEST:NO"); println!("cargo:rustc-link-arg-bins=/Brepro"); println!("cargo:rustc-link-arg-bins=/PDBALTPATH:%_PDB%");
}
