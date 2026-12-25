use crate::sha256;
use std::fs;
use std::os::raw::{c_int, c_ulong};

extern "C" {
    fn kubrick_decode_jpeg(
        data: *const u8,
        len: c_ulong,
        out: *mut *mut u8,
        width: *mut c_int,
        height: *mut c_int,
    ) -> c_int;
    fn kubrick_decode_webp(
        data: *const u8,
        len: usize,
        out: *mut *mut u8,
        width: *mut c_int,
        height: *mut c_int,
    ) -> c_int;
    fn kubrick_free(ptr: *mut u8);
    fn kubrick_webp_free(ptr: *mut u8);
}

#[link(name = "z")]
extern "C" {
    fn uncompress(dest: *mut u8, dest_len: *mut c_ulong, source: *const u8, source_len: c_ulong) -> c_int;
    fn compress2(
        dest: *mut u8,
        dest_len: *mut c_ulong,
        source: *const u8,
        source_len: c_ulong,
        level: c_int,
    ) -> c_int;
    fn compressBound(source_len: c_ulong) -> c_ulong;
    fn crc32(crc: c_ulong, buf: *const u8, len: u32) -> c_ulong;
}

#[derive(Clone, Debug)]
pub struct RgbImage {
    pub width: i32,
    pub height: i32,
    pub pixels: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct Crop {
    pub image: RgbImage,
    pub box_: (i32, i32, i32, i32),
    pub method: String,
}

const PNG_SIG: &[u8] = b"\x89PNG\r\n\x1a\n";

pub fn file_sha256(path: &str) -> Result<String, String> {
    let data = fs::read(path).map_err(|e| format!("cannot read {}: {}", path, e))?;
    Ok(sha256::sha256_hex(&data))
}

pub fn load_rgb(path: &str) -> Result<RgbImage, String> {
    let data = fs::read(path).map_err(|e| format!("cannot read {}: {}", path, e))?;
    if data.starts_with(PNG_SIG) {
        return decode_png(&data);
    }
    if !pillow_available() {
        return Err(format!(
            "{} is not an 8-bit PNG and Pillow is not installed; install the board-vision extra or convert the board to PNG",
            path
        ));
    }
    decode_with_image(path, &data)
}

fn pillow_available() -> bool {
    std::process::Command::new("python3")
        .args(["-c", "import PIL.Image"])
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

fn decode_with_image(path: &str, data: &[u8]) -> Result<RgbImage, String> {
    if data.starts_with(&[0xFF, 0xD8]) {
        return decode_jpeg(path, data);
    }
    if data.len() >= 12 && &data[..4] == b"RIFF" && &data[8..12] == b"WEBP" {
        return decode_webp(path, data);
    }
    let decoded = image::load_from_memory(data).map_err(|err| format!("cannot decode {}: {}", path, err))?;
    let rgb = decoded.to_rgb8();
    Ok(RgbImage {
        width: rgb.width() as i32,
        height: rgb.height() as i32,
        pixels: rgb.into_raw(),
    })
}

fn decode_jpeg(path: &str, data: &[u8]) -> Result<RgbImage, String> {
    unsafe {
        let mut out: *mut u8 = std::ptr::null_mut();
        let mut width = 0;
        let mut height = 0;
        if kubrick_decode_jpeg(data.as_ptr(), data.len() as c_ulong, &mut out, &mut width, &mut height) == 0
            || out.is_null()
        {
            return Err(format!("cannot decode {}: JPEG", path));
        }
        let len = width as usize * height as usize * 3;
        let pixels = std::slice::from_raw_parts(out, len).to_vec();
        kubrick_free(out);
        Ok(RgbImage { width, height, pixels })
    }
}

fn decode_webp(path: &str, data: &[u8]) -> Result<RgbImage, String> {
    unsafe {
        let mut out: *mut u8 = std::ptr::null_mut();
        let mut width = 0;
        let mut height = 0;
        if kubrick_decode_webp(data.as_ptr(), data.len(), &mut out, &mut width, &mut height) == 0 || out.is_null() {
            return Err(format!("cannot decode {}: WebP", path));
        }
        let len = width as usize * height as usize * 3;
        let pixels = std::slice::from_raw_parts(out, len).to_vec();
        kubrick_webp_free(out);
        Ok(RgbImage { width, height, pixels })
    }
}

pub fn decode_png(data: &[u8]) -> Result<RgbImage, String> {
    if !data.starts_with(PNG_SIG) {
        return Err("not a PNG file".into());
    }
    let mut offset = PNG_SIG.len();
    let mut header: Option<(u32, u32, u8, u8, u8, u8, u8)> = None;
    let mut palette = Vec::new();
    let mut idat = Vec::new();
    while offset + 8 <= data.len() {
        let length = u32::from_be_bytes(data[offset..offset + 4].try_into().unwrap()) as usize;
        let kind = &data[offset + 4..offset + 8];
        if offset + 12 + length > data.len() {
            return Err("PNG chunk is truncated".into());
        }
        let body = &data[offset + 8..offset + 8 + length];
        offset += 12 + length;
        match kind {
            b"IHDR" => {
                if body.len() < 13 {
                    return Err("PNG IHDR truncated".into());
                }
                header = Some((
                    u32::from_be_bytes(body[0..4].try_into().unwrap()),
                    u32::from_be_bytes(body[4..8].try_into().unwrap()),
                    body[8],
                    body[9],
                    body[10],
                    body[11],
                    body[12],
                ));
            }
            b"PLTE" => palette = body.to_vec(),
            b"IDAT" => idat.extend_from_slice(body),
            b"IEND" => break,
            _ => {}
        }
    }
    let (width, height, depth, color, _c, _f, interlace) =
        header.ok_or_else(|| "PNG has no IHDR chunk".to_string())?;
    if depth != 8 || interlace != 0 || ![0u8, 2, 3, 4, 6].contains(&color) {
        return Err(format!(
            "PNG bit depth {}, color type {}, interlace {} is not supported",
            depth, color, interlace
        ));
    }
    if width == 0 || height == 0 || (width as u64) * (height as u64) > 40_000_000 {
        return Err("PNG dimensions are out of range".into());
    }
    if color == 3 && palette.is_empty() {
        return Err("palette PNG has no PLTE chunk".into());
    }
    let raw = inflate(&idat)?;
    let channels = match color {
        0 | 3 => 1,
        2 => 3,
        4 => 2,
        6 => 4,
        _ => 1,
    };
    let stride = width as usize * channels;
    if raw.len() < height as usize * (stride + 1) {
        return Err("PNG data is truncated".into());
    }
    let rows = unfilter(&raw, width as usize, height as usize, channels)?;
    Ok(RgbImage {
        width: width as i32,
        height: height as i32,
        pixels: to_rgb(&rows, color, &palette)?,
    })
}

fn inflate(src: &[u8]) -> Result<Vec<u8>, String> {
    let mut dest_len: c_ulong = (src.len() as c_ulong) * 20 + 1024;
    for _ in 0..8 {
        let mut dest = vec![0u8; dest_len as usize];
        let rc = unsafe {
            uncompress(
                dest.as_mut_ptr(),
                &mut dest_len,
                src.as_ptr(),
                src.len() as c_ulong,
            )
        };
        if rc == 0 {
            dest.truncate(dest_len as usize);
            return Ok(dest);
        }
        dest_len *= 2;
    }
    Err("PNG data is corrupt".into())
}

fn unfilter(raw: &[u8], width: usize, height: usize, bpp: usize) -> Result<Vec<u8>, String> {
    let stride = width * bpp;
    let mut out = vec![0u8; height * stride];
    let mut previous = vec![0u8; stride];
    let mut position = 0;
    for row in 0..height {
        let kind = raw[position];
        let mut line = raw[position + 1..position + 1 + stride].to_vec();
        position += stride + 1;
        match kind {
            0 => {}
            1 => {
                for i in bpp..stride {
                    line[i] = line[i].wrapping_add(line[i - bpp]);
                }
            }
            2 => {
                for i in 0..stride {
                    line[i] = line[i].wrapping_add(previous[i]);
                }
            }
            3 => {
                for i in 0..stride {
                    let left = if i >= bpp { line[i - bpp] } else { 0 };
                    line[i] = line[i].wrapping_add(((left as u16 + previous[i] as u16) / 2) as u8);
                }
            }
            4 => {
                for i in 0..stride {
                    let left = if i >= bpp { line[i - bpp] } else { 0 };
                    let corner = if i >= bpp { previous[i - bpp] } else { 0 };
                    line[i] = line[i].wrapping_add(paeth(left, previous[i], corner));
                }
            }
            _ => return Err(format!("PNG filter type {} is not valid", kind)),
        }
        out[row * stride..(row + 1) * stride].copy_from_slice(&line);
        previous = line;
    }
    Ok(out)
}

fn paeth(left: u8, up: u8, corner: u8) -> u8 {
    let estimate = left as i32 + up as i32 - corner as i32;
    let to_left = (estimate - left as i32).abs();
    let to_up = (estimate - up as i32).abs();
    let to_corner = (estimate - corner as i32).abs();
    if to_left <= to_up && to_left <= to_corner {
        left
    } else if to_up <= to_corner {
        up
    } else {
        corner
    }
}

fn to_rgb(rows: &[u8], color: u8, palette: &[u8]) -> Result<Vec<u8>, String> {
    match color {
        2 => Ok(rows.to_vec()),
        6 => {
            let mut out = vec![0u8; rows.len() / 4 * 3];
            for i in 0..rows.len() / 4 {
                out[i * 3] = rows[i * 4];
                out[i * 3 + 1] = rows[i * 4 + 1];
                out[i * 3 + 2] = rows[i * 4 + 2];
            }
            Ok(out)
        }
        0 => {
            let mut out = vec![0u8; rows.len() * 3];
            for i in 0..rows.len() {
                out[i * 3] = rows[i];
                out[i * 3 + 1] = rows[i];
                out[i * 3 + 2] = rows[i];
            }
            Ok(out)
        }
        4 => {
            let gray: Vec<u8> = rows.iter().step_by(2).cloned().collect();
            let mut out = vec![0u8; gray.len() * 3];
            for i in 0..gray.len() {
                out[i * 3] = gray[i];
                out[i * 3 + 1] = gray[i];
                out[i * 3 + 2] = gray[i];
            }
            Ok(out)
        }
        _ => {
            let mut out = Vec::new();
            for index in rows {
                let start = *index as usize * 3;
                if start + 3 > palette.len() {
                    return Err("PNG palette index is out of range".into());
                }
                out.extend_from_slice(&palette[start..start + 3]);
            }
            Ok(out)
        }
    }
}

impl RgbImage {
    pub fn pixel(&self, x: i32, y: i32) -> (u8, u8, u8) {
        let offset = ((y * self.width + x) * 3) as usize;
        (
            self.pixels[offset],
            self.pixels[offset + 1],
            self.pixels[offset + 2],
        )
    }
}

pub fn crop(image: &RgbImage, box_: (i32, i32, i32, i32)) -> RgbImage {
    let (left, top, right, bottom) = box_;
    let width = right - left;
    let mut pixels = Vec::new();
    for y in top..bottom {
        let start = ((y * image.width + left) * 3) as usize;
        let end = ((y * image.width + right) * 3) as usize;
        pixels.extend_from_slice(&image.pixels[start..end]);
    }
    RgbImage {
        width,
        height: bottom - top,
        pixels,
    }
}

pub fn isolate_subject(image: &RgbImage, box_: Option<&crate::value::Value>) -> Crop {
    if let Some(raw) = box_ {
        if let Some(coords) = normalized_box(image, raw) {
            return Crop {
                image: crop(image, coords),
                box_: coords,
                method: "plan_box".into(),
            };
        }
    }
    if let Some(found) = foreground_box(image, 40) {
        return Crop {
            image: crop(image, found),
            box_: found,
            method: "border_contrast".into(),
        };
    }
    let full = (0, 0, image.width, image.height);
    Crop {
        image: image.clone(),
        box_: full,
        method: "full_frame".into(),
    }
}

pub fn normalized_box(image: &RgbImage, raw: &crate::value::Value) -> Option<(i32, i32, i32, i32)> {
    let items = raw.as_array()?;
    if items.len() != 4 {
        return None;
    }
    let mut values = Vec::new();
    for item in items {
        match item {
            crate::value::Value::Int(n) => values.push(*n as f64),
            crate::value::Value::Float(n) => values.push(*n),
            _ => return None,
        }
    }
    let (x0, y0, x1, y1) = (values[0], values[1], values[2], values[3]);
    if !(0.0 <= x0 && x0 < x1 && x1 <= 1.0 && 0.0 <= y0 && y0 < y1 && y1 <= 1.0) {
        return None;
    }
    Some((
        (x0 * image.width as f64) as i32,
        (y0 * image.height as f64) as i32,
        (((x0 * image.width as f64) as i32) + 1).max((x1 * image.width as f64).round() as i32),
        (((y0 * image.height as f64) as i32) + 1).max((y1 * image.height as f64).round() as i32),
    ))
}

fn foreground_box(image: &RgbImage, tolerance: i32) -> Option<(i32, i32, i32, i32)> {
    let background = border_color(image);
    let total = image.width * image.height;
    let mut step = 1;
    while (total / (step * step)) > 200_000 {
        step += 1;
    }
    let mut left = image.width;
    let mut top = image.height;
    let mut right = -1;
    let mut bottom = -1;
    let mut hits = 0;
    let mut samples = 0;
    let mut y = 0;
    while y < image.height {
        let mut x = 0;
        while x < image.width {
            samples += 1;
            let (r, g, b) = image.pixel(x, y);
            let d = (r as i32 - background.0 as i32)
                .abs()
                .max((g as i32 - background.1 as i32).abs())
                .max((b as i32 - background.2 as i32).abs());
            if d > tolerance {
                hits += 1;
                left = left.min(x);
                right = right.max(x);
                top = top.min(y);
                bottom = bottom.max(y);
            }
            x += step;
        }
        y += step;
    }
    if hits == 0 || samples == 0 {
        return None;
    }
    let share = hits as f64 / samples as f64;
    if share < 0.005 || share > 0.95 {
        return None;
    }
    let pad_x = 1.max((image.width as f64 * 0.04) as i32);
    let pad_y = 1.max((image.height as f64 * 0.04) as i32);
    Some((
        0.max(left - pad_x),
        0.max(top - pad_y),
        image.width.min(right + step + pad_x),
        image.height.min(bottom + step + pad_y),
    ))
}

fn border_color(image: &RgbImage) -> (u8, u8, u8) {
    let mut samples = Vec::new();
    let step_x = 1.max(image.width / 32);
    let step_y = 1.max(image.height / 32);
    let mut x = 0;
    while x < image.width {
        samples.push(image.pixel(x, 0));
        samples.push(image.pixel(x, image.height - 1));
        x += step_x;
    }
    let mut y = 0;
    while y < image.height {
        samples.push(image.pixel(0, y));
        samples.push(image.pixel(image.width - 1, y));
        y += step_y;
    }
    let mut rs: Vec<u8> = samples.iter().map(|p| p.0).collect();
    let mut gs: Vec<u8> = samples.iter().map(|p| p.1).collect();
    let mut bs: Vec<u8> = samples.iter().map(|p| p.2).collect();
    rs.sort();
    gs.sort();
    bs.sort();
    let mid = samples.len() / 2;
    (rs[mid], gs[mid], bs[mid])
}

#[allow(dead_code)]
fn _keep_compress() {
    let _ = compressBound;
    let _ = compress2;
    let _ = crc32;
}
