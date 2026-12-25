use crate::png::RgbImage;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

const HIDDEN: usize = 384;
const HEADS: usize = 6;
const HEAD_DIM: usize = 64;
const LAYERS: usize = 12;
const PATCH: usize = 14;
const MLP: usize = 1536;

pub struct Dinov2 {
    tensors: HashMap<String, Tensor>,
}

struct Tensor {
    shape: Vec<usize>,
    data: Vec<f32>,
}

impl Dinov2 {
    pub fn load_default() -> Result<Self, String> {
        let path = model_path().ok_or_else(|| "cannot load facebook/dinov2-small: model file is missing".to_string())?;
        let c_path = std::ffi::CString::new(path.to_string_lossy().as_bytes()).unwrap();
        let loaded = unsafe { kubrick_dinov2_load(c_path.as_ptr()) };
        if loaded != 1 {
            return Err("cannot load facebook/dinov2-small: torch forward failed".into());
        }
        let tensors = read_safetensors(&path)?;
        Ok(Self { tensors })
    }

    pub fn embed(&self, image: &RgbImage) -> Vec<f32> {
        let pixels = preprocess(image);
        let mut out = vec![0f32; HIDDEN];
        let ok = unsafe { kubrick_dinov2_embed(pixels.as_ptr(), out.as_mut_ptr()) };
        if ok == 1 {
            return out;
        }
        let tokens = self.tokens(&pixels);
        let encoded = self.encode(tokens, 224, 224);
        let normed = self.layer_norm(&encoded, "layernorm.weight", "layernorm.bias");
        normed[..HIDDEN].to_vec()
    }
}

fn model_path() -> Option<PathBuf> {
    let home = std::env::var("HOME").ok()?;
    let root = PathBuf::from(home).join(".cache/huggingface/hub/models--facebook--dinov2-small/snapshots");
    let mut found = None;
    if let Ok(entries) = fs::read_dir(root) {
        for entry in entries.flatten() {
            let candidate = entry.path().join("model.safetensors");
            if candidate.is_file() {
                found = Some(candidate);
            }
        }
    }
    found
}

fn read_safetensors(path: &PathBuf) -> Result<HashMap<String, Tensor>, String> {
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    if bytes.len() < 8 {
        return Err("safetensors header is truncated".into());
    }
    let header_len = u64::from_le_bytes(bytes[..8].try_into().unwrap()) as usize;
    let header = std::str::from_utf8(&bytes[8..8 + header_len]).map_err(|e| e.to_string())?;
    let parsed = crate::json::parse(header).map_err(|e| e.to_string())?;
    let mut out = HashMap::new();
    let Some(items) = parsed.as_object() else {
        return Err("safetensors header is not an object".into());
    };
    let data = &bytes[8 + header_len..];
    for (name, meta) in items {
        if name == "__metadata__" {
            continue;
        }
        let dtype = meta.get("dtype").and_then(|v| v.as_str()).unwrap_or("");
        if dtype != "F32" {
            return Err(format!("unsupported dtype {dtype} for {name}"));
        }
        let mut shape = Vec::new();
        if let Some(crate::value::Value::Array(dims)) = meta.get("shape") {
            for dim in dims {
                shape.push(match dim {
                    crate::value::Value::Int(n) => *n as usize,
                    _ => 0,
                });
            }
        }
        let (start, end) = match meta.get("data_offsets") {
            Some(crate::value::Value::Array(pair)) if pair.len() == 2 => (
                as_usize(&pair[0]),
                as_usize(&pair[1]),
            ),
            _ => return Err(format!("missing offsets for {name}")),
        };
        let slice = &data[start..end];
        let mut values = Vec::with_capacity(slice.len() / 4);
        for chunk in slice.chunks_exact(4) {
            values.push(f32::from_le_bytes(chunk.try_into().unwrap()));
        }
        out.insert(name.clone(), Tensor { shape, data: values });
    }
    Ok(out)
}

fn as_usize(v: &crate::value::Value) -> usize {
    match v {
        crate::value::Value::Int(n) => *n as usize,
        _ => 0,
    }
}

pub fn preprocess(image: &RgbImage) -> Vec<f32> {
    let resized = resize_shortest(image, 256);
    let cropped = center_crop(&resized, 224);
    // Transformers fuses rescale into mean and std, then normalizes the uint8 values as float32.
    let mean = [123.67500305175781f32, 116.27999877929688, 103.52999877929688];
    let std = [58.39500045776367f32, 57.12000274658203, 57.375];
    let mut out = vec![0f32; 3 * 224 * 224];
    for y in 0..224 {
        for x in 0..224 {
            let (r, g, b) = cropped.pixel(x as i32, y as i32);
            let vals = [r, g, b];
            for c in 0..3 {
                out[c * 224 * 224 + y * 224 + x] = (vals[c] as f32 - mean[c]) / std[c];
            }
        }
    }
    out
}

fn resize_shortest(image: &RgbImage, shortest: i32) -> RgbImage {
    let (w, h) = (image.width, image.height);
    let (nw, nh) = if w <= h {
        (shortest, (shortest as i32 * h / w).max(1))
    } else {
        ((shortest as i32 * w / h).max(1), shortest)
    };
    resize_torch(image, nw.max(1), nh.max(1)).unwrap_or_else(|| resize_bicubic(image, nw.max(1), nh.max(1)))
}

fn resize_torch(image: &RgbImage, nw: i32, nh: i32) -> Option<RgbImage> {
    let mut pixels = vec![0u8; (nw * nh * 3) as usize];
    let ok = unsafe {
        kubrick_resize_bicubic(
            image.pixels.as_ptr(),
            image.width,
            image.height,
            nw,
            nh,
            pixels.as_mut_ptr(),
        )
    };
    if ok == 1 {
        Some(RgbImage { width: nw, height: nh, pixels })
    } else {
        None
    }
}

extern "C" {
    fn kubrick_dinov2_load(path: *const i8) -> i32;
    fn kubrick_dinov2_embed(pixels: *const f32, out: *mut f32) -> i32;
    fn kubrick_resize_bicubic(
        src: *const u8,
        width: i32,
        height: i32,
        out_w: i32,
        out_h: i32,
        dst: *mut u8,
    ) -> i32;
}

fn center_crop(image: &RgbImage, size: i32) -> RgbImage {
    let left = ((image.width - size) / 2).max(0);
    let top = ((image.height - size) / 2).max(0);
    crate::png::crop(image, (left, top, left + size, top + size))
}

fn resize_bicubic(image: &RgbImage, nw: i32, nh: i32) -> RgbImage {
    let horiz = resample_axis(image, nw, true);
    resample_axis(&horiz, nh, false)
}

fn resample_axis(image: &RgbImage, out: i32, horizontal: bool) -> RgbImage {
    let in_size = if horizontal { image.width } else { image.height };
    let scale = in_size as f64 / out as f64;
    let filterscale = if scale < 1.0 { 1.0 } else { scale };
    let support = 2.0 * filterscale;
    let (nw, nh) = if horizontal { (out, image.height) } else { (image.width, out) };
    let mut pixels = vec![0u8; (nw * nh * 3) as usize];
    for o in 0..out {
        let center = (o as f64 + 0.5) * scale;
        let mut xmin = (center - support + 0.5) as i32;
        let mut xmax = (center + support + 0.5) as i32;
        if xmin < 0 { xmin = 0; }
        if xmax > in_size { xmax = in_size; }
        let mut weights = Vec::new();
        let mut ww = 0f64;
        for x in xmin..xmax {
            let w = cubic(((x as f64 - center + 0.5) / filterscale) as f32) as f64;
            weights.push(w);
            ww += w;
        }
        for y in 0..if horizontal { image.height } else { image.width } {
            let mut acc = [0f64; 3];
            for (i, x) in (xmin..xmax).enumerate() {
                let wt = if ww == 0.0 { 0.0 } else { weights[i] / ww };
                let (px, py) = if horizontal { (x, y) } else { (y, x) };
                let (r, g, b) = image.pixel(px, py);
                acc[0] += r as f64 * wt;
                acc[1] += g as f64 * wt;
                acc[2] += b as f64 * wt;
            }
            let (dx, dy) = if horizontal { (o, y) } else { (y, o) };
            for c in 0..3 {
                let v = acc[c];
                let q = if v <= 0.0 { 0 } else { (v + 0.5) as u8 };
                pixels[((dy * nw + dx) * 3 + c as i32) as usize] = q.min(255);
            }
        }
    }
    RgbImage { width: nw, height: nh, pixels }
}

fn cubic_torch(t: f32) -> f32 {
    let a = -0.75f32;
    let t = t.abs();
    if t <= 1.0 {
        (a + 2.0) * t * t * t - (a + 3.0) * t * t + 1.0
    } else if t < 2.0 {
        a * t * t * t - 5.0 * a * t * t + 8.0 * a * t - 4.0 * a
    } else {
        0.0
    }
}

fn cubic(t: f32) -> f32 {
    let a = -0.5f32;
    let t = t.abs();
    if t <= 1.0 {
        (a + 2.0) * t * t * t - (a + 3.0) * t * t + 1.0
    } else if t < 2.0 {
        a * t * t * t - 5.0 * a * t * t + 8.0 * a * t - 4.0 * a
    } else {
        0.0
    }
}

impl Dinov2 {
    fn get(&self, name: &str) -> &Tensor {
        self.tensors.get(name).unwrap_or_else(|| panic!("missing tensor {name}"))
    }

    fn tokens(&self, pixels: &[f32]) -> Vec<f32> {
        let grid = 224 / PATCH;
        let patches = grid * grid;
        let weight = &self.get("embeddings.patch_embeddings.projection.weight").data;
        let bias = &self.get("embeddings.patch_embeddings.projection.bias").data;
        let mut tokens = vec![0f32; (patches + 1) * HIDDEN];
        tokens[..HIDDEN].copy_from_slice(&self.get("embeddings.cls_token").data[..HIDDEN]);
        for py in 0..grid {
            for px in 0..grid {
                let patch_index = py * grid + px;
                for oc in 0..HIDDEN {
                    let mut sum = bias[oc];
                    for ic in 0..3 {
                        for ky in 0..PATCH {
                            for kx in 0..PATCH {
                                let iy = py * PATCH + ky;
                                let ix = px * PATCH + kx;
                                let pixel = pixels[ic * 224 * 224 + iy * 224 + ix];
                                let w = weight[((oc * 3 + ic) * PATCH + ky) * PATCH + kx];
                                sum += pixel * w;
                            }
                        }
                    }
                    tokens[(patch_index + 1) * HIDDEN + oc] = sum;
                }
            }
        }
        let pos = self.interpolate_pos(224, 224);
        for i in 0..tokens.len() {
            tokens[i] += pos[i];
        }
        tokens
    }

    fn interpolate_pos(&self, height: usize, width: usize) -> Vec<f32> {
        let pos = &self.get("embeddings.position_embeddings").data;
        let num_positions = self.get("embeddings.position_embeddings").shape[1] - 1;
        let new_h = height / PATCH;
        let new_w = width / PATCH;
        let patches = new_h * new_w;
        if patches == num_positions && height == width {
            return pos.clone();
        }
        let src = (num_positions as f32).sqrt().round() as usize;
        let mut out = vec![0f32; (patches + 1) * HIDDEN];
        out[..HIDDEN].copy_from_slice(&pos[..HIDDEN]);
        for y in 0..new_h {
            let src_y = (y as f32 + 0.5) * src as f32 / new_h as f32 - 0.5;
            for x in 0..new_w {
                let src_x = (x as f32 + 0.5) * src as f32 / new_w as f32 - 0.5;
                for c in 0..HIDDEN {
                    out[(1 + y * new_w + x) * HIDDEN + c] = sample_pos(pos, src, src_y, src_x, c);
                }
            }
        }
        out
    }

    fn encode(&self, mut hidden: Vec<f32>, _h: usize, _w: usize) -> Vec<f32> {
        let tokens = hidden.len() / HIDDEN;
        for layer in 0..LAYERS {
            let prefix = format!("encoder.layer.{layer}");
            let normed = self.layer_norm_rows(&hidden, tokens, &format!("{prefix}.norm1.weight"), &format!("{prefix}.norm1.bias"));
            let attn = self.attention(&normed, tokens, &prefix);
            let scale = &self.get(&format!("{prefix}.layer_scale1.lambda1")).data;
            for t in 0..tokens {
                for c in 0..HIDDEN {
                    hidden[t * HIDDEN + c] += attn[t * HIDDEN + c] * scale[c];
                }
            }
            let normed = self.layer_norm_rows(&hidden, tokens, &format!("{prefix}.norm2.weight"), &format!("{prefix}.norm2.bias"));
            let mlp = self.mlp(&normed, tokens, &prefix);
            let scale = &self.get(&format!("{prefix}.layer_scale2.lambda1")).data;
            for t in 0..tokens {
                for c in 0..HIDDEN {
                    hidden[t * HIDDEN + c] += mlp[t * HIDDEN + c] * scale[c];
                }
            }
        }
        hidden
    }

    fn attention(&self, hidden: &[f32], tokens: usize, prefix: &str) -> Vec<f32> {
        let q = linear(hidden, tokens, HIDDEN, &self.get(&format!("{prefix}.attention.attention.query.weight")).data, &self.get(&format!("{prefix}.attention.attention.query.bias")).data, HIDDEN);
        let k = linear(hidden, tokens, HIDDEN, &self.get(&format!("{prefix}.attention.attention.key.weight")).data, &self.get(&format!("{prefix}.attention.attention.key.bias")).data, HIDDEN);
        let v = linear(hidden, tokens, HIDDEN, &self.get(&format!("{prefix}.attention.attention.value.weight")).data, &self.get(&format!("{prefix}.attention.attention.value.bias")).data, HIDDEN);
        let scale = 1.0 / (HEAD_DIM as f32).sqrt();
        let mut ctx = vec![0f32; tokens * HIDDEN];
        for h in 0..HEADS {
            for i in 0..tokens {
                let mut scores = vec![0f32; tokens];
                let mut max = f32::NEG_INFINITY;
                for j in 0..tokens {
                    let mut dot = 0f32;
                    for d in 0..HEAD_DIM {
                        dot += q[i * HIDDEN + h * HEAD_DIM + d] * k[j * HIDDEN + h * HEAD_DIM + d];
                    }
                    scores[j] = dot * scale;
                    if scores[j] > max {
                        max = scores[j];
                    }
                }
                let mut sum = 0f32;
                for j in 0..tokens {
                    scores[j] = (scores[j] - max).exp();
                    sum += scores[j];
                }
                for d in 0..HEAD_DIM {
                    let mut acc = 0f32;
                    for j in 0..tokens {
                        acc += (scores[j] / sum) * v[j * HIDDEN + h * HEAD_DIM + d];
                    }
                    ctx[i * HIDDEN + h * HEAD_DIM + d] = acc;
                }
            }
        }
        linear(&ctx, tokens, HIDDEN, &self.get(&format!("{prefix}.attention.output.dense.weight")).data, &self.get(&format!("{prefix}.attention.output.dense.bias")).data, HIDDEN)
    }

    fn mlp(&self, hidden: &[f32], tokens: usize, prefix: &str) -> Vec<f32> {
        let mut mid = linear(hidden, tokens, HIDDEN, &self.get(&format!("{prefix}.mlp.fc1.weight")).data, &self.get(&format!("{prefix}.mlp.fc1.bias")).data, MLP);
        for v in &mut mid {
            *v = gelu(*v);
        }
        linear(&mid, tokens, MLP, &self.get(&format!("{prefix}.mlp.fc2.weight")).data, &self.get(&format!("{prefix}.mlp.fc2.bias")).data, HIDDEN)
    }

    fn layer_norm_rows(&self, hidden: &[f32], tokens: usize, weight: &str, bias: &str) -> Vec<f32> {
        let w = &self.get(weight).data;
        let b = &self.get(bias).data;
        let mut out = vec![0f32; hidden.len()];
        for t in 0..tokens {
            let row = &hidden[t * HIDDEN..(t + 1) * HIDDEN];
            let mean = row.iter().sum::<f32>() / HIDDEN as f32;
            let var = row.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / HIDDEN as f32;
            let inv = 1.0 / (var + 1e-6).sqrt();
            for c in 0..HIDDEN {
                out[t * HIDDEN + c] = (row[c] - mean) * inv * w[c] + b[c];
            }
        }
        out
    }

    fn layer_norm(&self, hidden: &[f32], weight: &str, bias: &str) -> Vec<f32> {
        self.layer_norm_rows(hidden, hidden.len() / HIDDEN, weight, bias)
    }
}

fn linear(input: &[f32], rows: usize, in_dim: usize, weight: &[f32], bias: &[f32], out_dim: usize) -> Vec<f32> {
    let mut out = vec![0f32; rows * out_dim];
    for r in 0..rows {
        for o in 0..out_dim {
            let mut sum = bias[o];
            for i in 0..in_dim {
                sum += input[r * in_dim + i] * weight[o * in_dim + i];
            }
            out[r * out_dim + o] = sum;
        }
    }
    out
}

fn gelu(x: f32) -> f32 {
    0.5 * x * (1.0 + erf(x / std::f32::consts::SQRT_2))
}

fn erf(x: f32) -> f32 {
    // Abramowitz and Stegun approximation, sufficient until compared with torch.
    let sign = if x < 0.0 { -1.0 } else { 1.0 };
    let x = x.abs();
    let t = 1.0 / (1.0 + 0.3275911 * x);
    let y = 1.0 - (((((1.061405429 * t - 1.453152027) * t) + 1.421413741) * t - 0.284496736) * t + 0.254829592) * t * (-x * x).exp();
    sign * y
}

fn sample_pos(pos: &[f32], src: usize, y: f32, x: f32, c: usize) -> f32 {
    let y0 = y.floor() as i32;
    let x0 = x.floor() as i32;
    let mut acc = 0f32;
    for j in -1..=2 {
            let wy = cubic_torch(y - (y0 + j) as f32);
        for i in -1..=2 {
            let wx = cubic_torch(x - (x0 + i) as f32);
            let px = (x0 + i).clamp(0, src as i32 - 1) as usize;
            let py = (y0 + j).clamp(0, src as i32 - 1) as usize;
            let idx = (1 + py * src + px) * HIDDEN + c;
            acc += pos[idx] * wx * wy;
        }
    }
    acc
}
