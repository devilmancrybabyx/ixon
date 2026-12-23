//! High-speed image downloading, perimeter floodfill, edge defringing,
//! native Win32 icon extraction, and multi-resolution `.ico` generation.

use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use image::imageops::FilterType;
use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use sha2::{Digest, Sha256};

use crate::config::{IconResolution, cache_dir, icons_dir};

const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

/// Thread-safe image fetcher with in-memory LRU-ish byte cache and disk cache.
#[derive(Clone)]
pub struct IconEngine {
    client: reqwest::blocking::Client,
    mem_cache: Arc<Mutex<HashMap<String, Arc<[u8]>>>>,
}

impl Default for IconEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl IconEngine {
    /// Creates a pooled HTTP client optimized for parallel thumbnail fetches.
    #[must_use]
    pub fn new() -> Self {
        let client = reqwest::blocking::Client::builder()
            .user_agent(USER_AGENT)
            .connect_timeout(Duration::from_millis(2500))
            .timeout(Duration::from_millis(5500))
            .pool_max_idle_per_host(32)
            .build()
            .unwrap_or_else(|_| reqwest::blocking::Client::new());
        Self {
            client,
            mem_cache: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    #[must_use]
    pub fn client(&self) -> &reqwest::blocking::Client {
        &self.client
    }

    /// Computes disk cache path for a URL using SHA-256.
    #[must_use]
    pub fn cache_path(url: &str) -> PathBuf {
        let mut hasher = Sha256::new();
        hasher.update(url.as_bytes());
        let digest = hasher.finalize();
        let mut hex = String::with_capacity(64);
        for b in digest {
            use std::fmt::Write as _;
            let _ = write!(&mut hex, "{b:02x}");
        }
        cache_dir().join(format!("{hex}.img"))
    }

    /// Returns cached image bytes from RAM or disk without performing any network call.
    #[must_use]
    pub fn get_cached(&self, url: &str) -> Option<Arc<[u8]>> {
        if let Ok(map) = self.mem_cache.lock()
            && let Some(bytes) = map.get(url)
        {
            return Some(Arc::clone(bytes));
        }
        let path = Self::cache_path(url);
        let data = fs::read(&path).ok()?;
        if data.is_empty() {
            return None;
        }
        let arc: Arc<[u8]> = Arc::from(data);
        if let Ok(mut map) = self.mem_cache.lock() {
            if map.len() > 240 {
                map.clear();
            }
            map.insert(url.to_owned(), Arc::clone(&arc));
        }
        Some(arc)
    }

    /// Downloads raw image bytes with RAM + disk caching.
    pub fn download_image(&self, url: &str) -> Result<Arc<[u8]>> {
        if let Some(cached) = self.get_cached(url) {
            return Ok(cached);
        }
        let resp = self
            .client
            .get(url)
            .header(
                "Accept",
                "image/avif,image/webp,image/png,image/x-icon,image/*,*/*;q=0.8",
            )
            .send()
            .with_context(|| format!("failed to request image {url}"))?
            .error_for_status()
            .with_context(|| format!("image server returned error for {url}"))?;
        let bytes = resp.bytes().context("failed to read image body")?;
        if bytes.is_empty() {
            return Err(anyhow!("empty image response from {url}"));
        }
        let arc: Arc<[u8]> = Arc::from(bytes.as_ref());
        let _ = fs::create_dir_all(cache_dir());
        let _ = fs::write(Self::cache_path(url), bytes.as_ref());
        if let Ok(mut map) = self.mem_cache.lock() {
            if map.len() > 240 {
                map.clear();
            }
            map.insert(url.to_owned(), Arc::clone(&arc));
        }
        Ok(arc)
    }

    /// Downloads/reads an icon source, defringes white halos, and writes a multi-res `.ico`.
    pub fn create_icon_for_target(
        &self,
        source: &str,
        target_name: &str,
        resolution: IconResolution,
        dest_dir: Option<&Path>,
    ) -> Result<PathBuf> {
        let dir = dest_dir.map(Path::to_path_buf).unwrap_or_else(icons_dir);
        fs::create_dir_all(&dir)
            .with_context(|| format!("failed to create icon dir {}", dir.display()))?;

        let raw_img = if source.starts_with("http://") || source.starts_with("https://") {
            let bytes = self.download_image(source)?;
            decode_image_bytes(&bytes)?
        } else {
            let p = Path::new(source);
            if is_shell_binary(p) {
                extract_shell_icon(p)?
            } else {
                let bytes =
                    fs::read(p).with_context(|| format!("failed to read {}", p.display()))?;
                decode_image_bytes(&bytes)?
            }
        };

        let clean_name: String = target_name
            .chars()
            .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '_' | '-'))
            .collect::<String>()
            .trim()
            .to_owned();
        let stem = if clean_name.is_empty() {
            "icon"
        } else {
            &clean_name
        };

        let mut hasher = Sha256::new();
        hasher.update(source.as_bytes());
        let digest = hasher.finalize();
        let short_hash = format!(
            "{:02x}{:02x}{:02x}{:02x}",
            digest[0], digest[1], digest[2], digest[3]
        );
        let ico_path = dir.join(format!("{stem}_{short_hash}.ico"));

        write_multi_res_ico(&raw_img, &ico_path, resolution)?;
        Ok(ico_path)
    }

    /// Removes in-memory thumbnail cache entries to keep working set tiny.
    pub fn clear_mem_cache(&self) {
        if let Ok(mut map) = self.mem_cache.lock() {
            map.clear();
            map.shrink_to_fit();
        }
    }
}

/// Decodes raw PNG, ICO, WebP, JPEG, or BMP bytes into RGBA.
pub fn decode_image_bytes(bytes: &[u8]) -> Result<RgbaImage> {
    let img = image::load_from_memory(bytes).context("failed to decode image bytes")?;
    Ok(img.into_rgba8())
}

/// Removes outer near-white backgrounds via border floodfill and strips anti-aliased white halos.
#[must_use]
pub fn ensure_transparent_background(mut img: RgbaImage, tolerance: u8) -> RgbaImage {
    let (w, h) = img.dimensions();
    if w <= 2 || h <= 2 {
        return img;
    }

    let is_near_white = |p: Rgba<u8>| p[0] >= 225 && p[1] >= 225 && p[2] >= 225;
    let corners = [(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1)];
    let min_alpha = img.pixels().map(|p| p[3]).min().unwrap_or(255);

    if min_alpha >= 240 && corners.iter().any(|&(x, y)| is_near_white(*img.get_pixel(x, y))) {
        let seeds = [
            (0, 0),
            (w - 1, 0),
            (0, h - 1),
            (w - 1, h - 1),
            (w / 2, 0),
            (w / 2, h - 1),
            (0, h / 2),
            (w - 1, h / 2),
        ];
        floodfill_transparent(&mut img, &seeds, tolerance);
    }

    // Two fast passes removing outer white halo pixels touching transparency.
    if img.pixels().any(|p| p[3] < 250) {
        let total = (w as usize) * (h as usize);
        let mut to_clear = Vec::with_capacity(total / 16);
        for _ in 0..2 {
            to_clear.clear();
            let raw = img.as_raw();
            for y in 0..h {
                for x in 0..w {
                    let idx = ((y * w + x) as usize) * 4;
                    let a = raw[idx + 3];
                    if a == 0 {
                        continue;
                    }
                    let touches_trans = x == 0
                        || y == 0
                        || x + 1 == w
                        || y + 1 == h
                        || raw[idx - 1] == 0
                        || raw[idx + 7] == 0
                        || raw[idx - (w as usize) * 4 + 3] == 0
                        || raw[idx + (w as usize) * 4 + 3] == 0;
                    if touches_trans
                        && raw[idx] > 185
                        && raw[idx + 1] > 185
                        && raw[idx + 2] > 185
                    {
                        to_clear.push(idx + 3);
                    }
                }
            }
            if to_clear.is_empty() {
                break;
            }
            let raw_mut = img.as_mut();
            for &alpha_idx in &to_clear {
                raw_mut[alpha_idx] = 0;
            }
        }
    }

    img
}

fn floodfill_transparent(img: &mut RgbaImage, seeds: &[(u32, u32)], tolerance: u8) {
    let (w, h) = img.dimensions();
    let mut visited = vec![false; (w as usize) * (h as usize)];
    let mut queue = VecDeque::new();
    let tol = i16::from(tolerance);

    for &(sx, sy) in seeds {
        let p = *img.get_pixel(sx, sy);
        if p[0] >= 225 && p[1] >= 225 && p[2] >= 225 {
            let i = (sy * w + sx) as usize;
            if !visited[i] {
                visited[i] = true;
                queue.push_back((sx, sy, p));
            }
        }
    }

    while let Some((x, y, base)) = queue.pop_front() {
        let cur = *img.get_pixel(x, y);
        let close = (i16::from(cur[0]) - i16::from(base[0])).abs() <= tol
            && (i16::from(cur[1]) - i16::from(base[1])).abs() <= tol
            && (i16::from(cur[2]) - i16::from(base[2])).abs() <= tol;
        if !close {
            continue;
        }
        img.put_pixel(x, y, Rgba([0, 0, 0, 0]));
        let neighbors = [
            x.checked_sub(1).map(|nx| (nx, y)),
            (x + 1 < w).then_some((x + 1, y)),
            y.checked_sub(1).map(|ny| (x, ny)),
            (y + 1 < h).then_some((x, y + 1)),
        ];
        for (nx, ny) in neighbors.into_iter().flatten() {
            let ni = (ny * w + nx) as usize;
            if !visited[ni] {
                visited[ni] = true;
                queue.push_back((nx, ny, base));
            }
        }
    }
}

/// Resizes preserving aspect ratio onto a centered transparent square canvas.
#[must_use]
pub fn fit_square(img: &RgbaImage, size: u32) -> RgbaImage {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 || size == 0 {
        return RgbaImage::new(size.max(1), size.max(1));
    }
    let scale = (size as f32 / w as f32).min(size as f32 / h as f32);
    let nw = ((w as f32 * scale).round() as u32).max(1);
    let nh = ((h as f32 * scale).round() as u32).max(1);
    let resized = image::imageops::resize(img, nw, nh, FilterType::Lanczos3);
    let mut canvas = RgbaImage::new(size, size);
    let ox = (size - nw) / 2;
    let oy = (size - nh) / 2;
    image::imageops::overlay(&mut canvas, &resized, i64::from(ox), i64::from(oy));
    canvas
}

/// Writes a valid Windows multi-resolution `.ico` file using PNG-compressed frames
/// (supported since Windows Vista, tiny files, razor-sharp at 256×256).
pub fn write_multi_res_ico(
    raw_img: &RgbaImage,
    output_path: &Path,
    resolution: IconResolution,
) -> Result<()> {
    let cleaned = ensure_transparent_background(raw_img.clone(), 40);
    let sizes = resolution.ico_sizes();

    // Encode each frame as PNG inside ICO container (Vista+ standard, preserves full alpha).
    let mut frames: Vec<(u32, Vec<u8>)> = Vec::with_capacity(sizes.len());
    for &sz in &sizes {
        let fitted = fit_square(&cleaned, sz);
        let mut png_bytes = Vec::new();
        DynamicImage::ImageRgba8(fitted)
            .write_to(&mut std::io::Cursor::new(&mut png_bytes), ImageFormat::Png)
            .context("failed to encode ICO PNG frame")?;
        frames.push((sz, png_bytes));
    }

    let count = u16::try_from(frames.len()).context("too many ICO frames")?;
    let mut ico = Vec::new();
    // ICONDIR header (6 bytes)
    ico.extend_from_slice(&0u16.to_le_bytes()); // reserved
    ico.extend_from_slice(&1u16.to_le_bytes()); // type = ICO
    ico.extend_from_slice(&count.to_le_bytes());

    let mut offset = 6u32 + u32::from(count) * 16u32;
    for (sz, png) in &frames {
        let dim_byte = if *sz >= 256 { 0u8 } else { *sz as u8 };
        let len = u32::try_from(png.len()).context("ICO frame exceeds u32")?;
        ico.push(dim_byte); // width
        ico.push(dim_byte); // height
        ico.push(0); // color count
        ico.push(0); // reserved
        ico.extend_from_slice(&1u16.to_le_bytes()); // planes
        ico.extend_from_slice(&32u16.to_le_bytes()); // bpp
        ico.extend_from_slice(&len.to_le_bytes());
        ico.extend_from_slice(&offset.to_le_bytes());
        offset = offset.checked_add(len).context("ICO offset overflow")?;
    }
    for (_, png) in &frames {
        ico.extend_from_slice(png);
    }

    if let Some(parent) = output_path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(output_path, ico)
        .with_context(|| format!("failed to write ICO {}", output_path.display()))?;
    Ok(())
}

#[must_use]
pub fn is_shell_binary(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "exe" | "dll" | "lnk" | "ocx"))
}

/// Extracts a high-resolution RGBA icon from a Windows `.exe`, `.dll`, `.lnk`, or folder.
pub fn extract_shell_icon(path: &Path) -> Result<RgbaImage> {
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC,
        DeleteObject, GetDIBits, GetObjectW, BITMAP,
    };
    use windows::Win32::UI::Shell::{SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGetFileInfoW};
    use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, ICONINFO};
    use windows::core::PCWSTR;

    let path_w: Vec<u16> = path
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();

    let mut shfi = SHFILEINFOW::default();
    // SAFETY: path_w is NUL-terminated and shfi is initialized to valid zeroed memory.
    let ok = unsafe {
        SHGetFileInfoW(
            PCWSTR(path_w.as_ptr()),
            windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(&mut shfi),
            u32::try_from(std::mem::size_of::<SHFILEINFOW>()).unwrap_or(0),
            SHGFI_ICON | SHGFI_LARGEICON,
        )
    };
    if ok == 0 || shfi.hIcon.is_invalid() {
        return Err(anyhow!("could not extract icon from {}", path.display()));
    }

    let hicon = shfi.hIcon;
    let mut info = ICONINFO::default();
    // SAFETY: hicon is a valid icon handle returned by SHGetFileInfoW.
    let got_info = unsafe { GetIconInfo(hicon, &mut info) };
    if got_info.is_err() {
        // SAFETY: releasing valid hicon handle before returning error.
        unsafe {
            let _ = DestroyIcon(hicon);
        }
        return Err(anyhow!("GetIconInfo failed for {}", path.display()));
    }

    let result = (|| -> Result<RgbaImage> {
        let mut bm = BITMAP::default();
        // SAFETY: info.hbmColor is queried for its bitmap metadata into initialized BITMAP.
        let read = unsafe {
            GetObjectW(
                info.hbmColor.into(),
                i32::try_from(std::mem::size_of::<BITMAP>()).unwrap_or(0),
                Some((&mut bm as *mut BITMAP).cast()),
            )
        };
        if read == 0 || bm.bmWidth <= 0 || bm.bmHeight <= 0 {
            return Err(anyhow!("invalid icon bitmap dimensions"));
        }
        let w = bm.bmWidth as u32;
        let h = bm.bmHeight as u32;
        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: u32::try_from(std::mem::size_of::<BITMAPINFOHEADER>()).unwrap_or(40),
                biWidth: bm.bmWidth,
                biHeight: -bm.bmHeight, // top-down DIB
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pixels = vec![0u8; (w as usize) * (h as usize) * 4];
        // SAFETY: CreateCompatibleDC(None) creates a memory DC compatible with screen.
        let hdc = unsafe { CreateCompatibleDC(None) };
        if hdc.is_invalid() {
            return Err(anyhow!("CreateCompatibleDC failed"));
        }
        // SAFETY: pixels buffer is sized for w*h*4 BGRA bytes; hdc is valid; bmi is initialized.
        let lines = unsafe {
            GetDIBits(
                hdc,
                info.hbmColor,
                0,
                h,
                Some(pixels.as_mut_ptr().cast()),
                &mut bmi,
                DIB_RGB_COLORS,
            )
        };
        // SAFETY: releasing memory DC created above.
        unsafe {
            let _ = DeleteDC(hdc);
        }
        if lines == 0 {
            return Err(anyhow!("GetDIBits returned zero lines"));
        }
        // Convert BGRA -> RGBA.
        for chunk in pixels.chunks_exact_mut(4) {
            chunk.swap(0, 2);
        }
        RgbaImage::from_raw(w, h, pixels).context("invalid RGBA buffer length")
    })();

    // SAFETY: always free GDI bitmaps and icon handle returned by Windows.
    unsafe {
        if !info.hbmColor.is_invalid() {
            let _ = DeleteObject(info.hbmColor.into());
        }
        if !info.hbmMask.is_invalid() {
            let _ = DeleteObject(info.hbmMask.into());
        }
        let _ = DestroyIcon(hicon);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defringes_white_halo_and_removes_white_bg() {
        let mut img = RgbaImage::from_pixel(64, 64, Rgba([255, 255, 255, 255]));
        for y in 20..44 {
            for x in 20..44 {
                img.put_pixel(x, y, Rgba([20, 100, 240, 255]));
            }
        }
        let out = ensure_transparent_background(img, 40);
        assert_eq!(out.get_pixel(0, 0)[3], 0);
        assert_eq!(*out.get_pixel(32, 32), Rgba([20, 100, 240, 255]));

        let mut fringe = RgbaImage::from_pixel(32, 32, Rgba([0, 0, 0, 0]));
        for y in 10..22 {
            for x in 10..22 {
                fringe.put_pixel(x, y, Rgba([20, 100, 240, 255]));
            }
        }
        fringe.put_pixel(9, 16, Rgba([245, 245, 245, 160]));
        let cleaned = ensure_transparent_background(fringe, 40);
        assert_eq!(cleaned.get_pixel(9, 16)[3], 0);
        assert_eq!(*cleaned.get_pixel(16, 16), Rgba([20, 100, 240, 255]));
    }

    #[test]
    fn writes_valid_multi_res_ico_header() {
        let img = RgbaImage::from_pixel(64, 64, Rgba([124, 92, 252, 255]));
        let out = std::env::temp_dir().join("ixon_test_multi.ico");
        write_multi_res_ico(&img, &out, IconResolution::Multi).expect("ico write");
        let bytes = fs::read(&out).expect("read ico");
        let _ = fs::remove_file(&out);
        assert_eq!(&bytes[0..4], &[0, 0, 1, 0]); // ICONDIR ICO magic
        assert_eq!(u16::from_le_bytes([bytes[4], bytes[5]]), 8); // 8 sizes
    }
}
