// SPDX-License-Identifier: GPL-3.0-only
//! Reads the data files: from a folder next to the program on a computer, from the APK's assets on a phone.
use serde_json::Value;

#[cfg(not(target_os = "android"))]
mod imp {
    use std::path::PathBuf;
    use std::sync::OnceLock;
    pub fn root() -> &'static PathBuf {
        static R: OnceLock<PathBuf> = OnceLock::new();
        R.get_or_init(|| {
            let mut c: Vec<PathBuf> = vec![];
            if let Ok(p) = std::env::var("ASMO_DATA") { c.push(p.into()) }
            if let Ok(e) = std::env::current_exe() { for a in e.ancestors().skip(1).take(4) { c.push(a.join("data")) } }
            c.push("data".into());
            c.push(concat!(env!("CARGO_MANIFEST_DIR"), "/data").into());
            c.iter().find(|p| p.join("db.json").exists()).cloned().unwrap_or("data".into())
        })
    }
    pub fn read(name: &str) -> Option<Vec<u8>> { std::fs::read(root().join(name)).ok() }
    /// Reads only the first bytes of a file, to detect its format.
    pub fn head(name: &str) -> Option<[u8; 12]> { use std::io::Read; let mut b = [0; 12]; std::fs::File::open(root().join(name)).ok()?.read_exact(&mut b).ok()?; Some(b) }
    pub fn save_dir() -> PathBuf {
        if let Ok(p) = std::env::var("ASMO_SAVE") { return p.into() }
        root().parent().map(|p| p.join("save")).unwrap_or("save".into())
    }
}

#[cfg(target_os = "android")]
pub mod imp {
    use macroquad::miniquad::native::android::{attach_jni_env, ndk_sys, AAssetManager_fromJava, ACTIVITY};
    use std::ffi::CString;
    use std::sync::atomic::{AtomicPtr, Ordering};
    static MGR: AtomicPtr<ndk_sys::AAssetManager> = AtomicPtr::new(std::ptr::null_mut());
    /// The first call must come from the main thread; other threads then use the cached pointer.
    pub fn manager() -> *mut ndk_sys::AAssetManager {
        let p = MGR.load(Ordering::Acquire);
        if !p.is_null() { return p }
        unsafe {
            let env = attach_jni_env();
            let class = (**env).GetObjectClass.unwrap()(env, ACTIVITY);
            let mid = (**env).GetMethodID.unwrap()(env, class, c"getAssets".as_ptr() as _, c"()Landroid/content/res/AssetManager;".as_ptr() as _);
            let o = (**env).CallObjectMethod.unwrap()(env, ACTIVITY, mid);
            let o = (**env).NewGlobalRef.unwrap()(env, o);
            let m = AAssetManager_fromJava(env, o);
            MGR.store(m, Ordering::Release);
            m
        }
    }
    pub fn read(name: &str) -> Option<Vec<u8>> {
        unsafe {
            let n = CString::new(name).ok()?;
            let a = ndk_sys::AAssetManager_open(manager(), n.as_ptr() as _, 2);
            if a.is_null() { return None }
            let len = ndk_sys::AAsset_getLength64(a) as usize;
            let mut v = vec![0u8; len];
            let mut at = 0;
            while at < len {
                let r = ndk_sys::AAsset_read(a, v[at..].as_mut_ptr() as _, (len - at) as _);
                if r <= 0 { break }
                at += r as usize;
            }
            ndk_sys::AAsset_close(a);
            (at == len).then_some(v)
        }
    }
    /// Reads only the first bytes of a file, to detect its format.
    pub fn head(name: &str) -> Option<[u8; 12]> {
        unsafe {
            let n = CString::new(name).ok()?;
            let a = ndk_sys::AAssetManager_open(manager(), n.as_ptr() as _, 1);
            if a.is_null() { return None }
            let mut b = [0u8; 12];
            let r = ndk_sys::AAsset_read(a, b.as_mut_ptr() as _, 12);
            ndk_sys::AAsset_close(a);
            (r == 12).then_some(b)
        }
    }
    /// An uncompressed asset as (file descriptor, offset, length).
    pub fn open_fd(name: &str) -> Option<(i32, i64, i64)> {
        unsafe {
            let n = CString::new(name).ok()?;
            let a = ndk_sys::AAssetManager_open(manager(), n.as_ptr() as _, 0);
            if a.is_null() { return None }
            let (mut s, mut l) = (0i64, 0i64);
            let fd = ndk_sys::AAsset_openFileDescriptor64(a, &mut s as *mut _ as _, &mut l as *mut _ as _);
            ndk_sys::AAsset_close(a);
            (fd >= 0).then_some((fd, s, l))
        }
    }
    pub fn save_dir() -> std::path::PathBuf {
        // the app's own files folder; it depends on the installed package name
        let me = std::fs::read("/proc/self/cmdline").map(|b| b.split(|c| *c == 0).next().map(|s| String::from_utf8_lossy(s).to_string()).unwrap_or_default()).unwrap_or_default();
        let me = if me.is_empty() { "local.asmoretto" } else { me.split(':').next().unwrap() };
        for p in [format!("/data/user/0/{me}/files"), format!("/data/data/{me}/files")] {
            if std::fs::create_dir_all(&p).is_ok() { return p.into() }
        }
        format!("/data/data/{me}/files").into()
    }
}

pub use imp::*;
pub fn has(name: &str) -> bool { head(name).is_some() }

pub fn json(name: &str) -> Value { read(name).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null) }

/// Loads a save file. Older versions stored the original asset names; convert them here.
pub fn load_save(name: &str) -> Value {
    let Ok(mut s) = std::fs::read_to_string(save_dir().join(name)) else { return Value::Null };
    if let Some(n) = json("names.json").as_object() { for (old, new) in n { if let Some(new) = new.as_str() { s = s.replace(old.as_str(), new) } } }
    serde_json::from_str(&s).unwrap_or(Value::Null)
}
pub fn write_save(name: &str, v: &Value) {
    let d = save_dir();
    let _ = std::fs::create_dir_all(&d);
    let t = d.join(format!("{name}.new"));
    if std::fs::write(&t, serde_json::to_vec(v).unwrap_or_default()).is_ok() { let _ = std::fs::rename(&t, d.join(name)); }
}
