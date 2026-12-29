//! App logos for the Music panel, read from each app's own exe.
//! They are cached on disk so the saved app keeps its logo while it's closed.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use base64::Engine as _;
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::Graphics::Gdi::{
    DeleteObject, GetDC, GetDIBits, ReleaseDC, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
};
use windows_sys::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION};
use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, PrivateExtractIconsW, HICON, ICONINFO};

/// Pixels; shown at about half this so it stays sharp on high-DPI screens.
const SIZE: i32 = 64;

pub struct Icons {
    dir: PathBuf,
    /// exe -> data URL. `None` = the app is open but has no usable icon.
    cache: Mutex<HashMap<String, Option<String>>>,
}

impl Icons {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir, cache: Mutex::new(HashMap::new()) }
    }

    /// The app's logo as a PNG data URL. `pid` is any process of the app, if it's open.
    pub fn get(&self, exe: &str, pid: Option<u32>) -> Option<String> {
        if let Some(hit) = self.cache.lock().unwrap().get(exe) {
            return hit.clone();
        }
        // `exe` comes from a saved setting: only use it as a plain file name.
        let file = Path::new(exe).file_name().map(|n| self.dir.join(n).with_extension("png"));
        let fresh = pid.and_then(exe_path).and_then(|p| exe_icon(&p));
        if let (Some(png), Some(file)) = (&fresh, &file) {
            let _ = std::fs::create_dir_all(&self.dir);
            let _ = std::fs::write(file, png);
        }
        let png = fresh.or_else(|| std::fs::read(file?).ok());
        let url = png.map(|p| format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(p)));
        if url.is_some() || pid.is_some() {
            self.cache.lock().unwrap().insert(exe.to_string(), url.clone());
        }
        url
    }
}

/// Full path of a process' exe, null-terminated.
fn exe_path(pid: u32) -> Option<Vec<u16>> {
    let mut buf = vec![0u16; 1024];
    let mut len = buf.len() as u32 - 1;
    // SAFETY: `len` is the buffer's size, and the handle is closed.
    let ok = unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(h);
        ok
    };
    buf.truncate(len as usize);
    buf.push(0);
    (ok != 0).then_some(buf)
}

fn exe_icon(path: &[u16]) -> Option<Vec<u8>> {
    let mut icon: HICON = std::ptr::null_mut();
    // SAFETY: `path` is null-terminated and one icon is requested into one slot.
    let n = unsafe { PrivateExtractIconsW(path.as_ptr(), 0, SIZE, SIZE, &mut icon, std::ptr::null_mut(), 1, 0) };
    if n == 0 || n == u32::MAX || icon.is_null() {
        return None;
    }
    let rgba = icon_pixels(icon);
    // SAFETY: we own the icon.
    unsafe { DestroyIcon(icon) };

    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, SIZE as u32, SIZE as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().ok()?.write_image_data(&rgba?).ok()?;
    Some(out)
}

fn icon_pixels(icon: HICON) -> Option<Vec<u8>> {
    let mut px = vec![0u8; (SIZE * SIZE * 4) as usize];
    // SAFETY: the buffer holds SIZE x SIZE 32-bit pixels as described by `bmi`; GDI objects are freed.
    let rows = unsafe {
        let mut info: ICONINFO = std::mem::zeroed();
        if GetIconInfo(icon, &mut info) == 0 {
            return None;
        }
        let mut bmi: BITMAPINFO = std::mem::zeroed();
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = SIZE;
        bmi.bmiHeader.biHeight = -SIZE; // top row first
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB;
        let dc = GetDC(std::ptr::null_mut());
        let rows = GetDIBits(dc, info.hbmColor, 0, SIZE as u32, px.as_mut_ptr().cast(), &mut bmi, DIB_RGB_COLORS);
        ReleaseDC(std::ptr::null_mut(), dc);
        DeleteObject(info.hbmColor);
        DeleteObject(info.hbmMask);
        rows
    };
    if rows != SIZE {
        return None;
    }
    let opaque = px.chunks_exact(4).all(|p| p[3] == 0); // old icons have no alpha channel
    for p in px.chunks_exact_mut(4) {
        p.swap(0, 2); // BGRA -> RGBA
        if opaque {
            p[3] = 255;
        }
    }
    Some(px)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_icon_and_keeps_it_for_closed_apps() {
        let dir = std::env::temp_dir().join(format!("nbox-test-{}-icons", std::process::id()));
        let path: Vec<u16> = r"C:\Windows\explorer.exe".encode_utf16().chain([0]).collect();
        let png = exe_icon(&path).unwrap();
        assert!(png.starts_with(b"\x89PNG"));

        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("some app.png"), &png).unwrap();
        let icons = Icons::new(dir.clone());
        assert!(icons.get("some app.exe", None).unwrap().starts_with("data:image/png;base64,"));
        assert!(icons.get("unknown.exe", None).is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
