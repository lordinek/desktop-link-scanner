//! Tiny anti-aliased rasterizer: shapes are drawn into a straight-colour BGRA buffer plus a
//! separate silhouette mask. After GDI text is drawn on top, `finish` premultiplies by the mask.

pub type Rgb = (u8, u8, u8);

pub fn hex(s: &str) -> Rgb {
    let v = u32::from_str_radix(s.trim_start_matches('#'), 16).unwrap_or(0);
    (((v >> 16) & 255) as u8, ((v >> 8) & 255) as u8, (v & 255) as u8)
}

pub struct Canvas {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u8>,   // BGRA, straight colour
    pub mask: Vec<u8>, // silhouette coverage 0..255
}

fn cov(d: f32) -> f32 {
    (0.5 - d).clamp(0.0, 1.0)
}

impl Canvas {
    pub fn new(w: i32, h: i32) -> Canvas {
        Canvas { w, h, px: vec![0; (w * h * 4) as usize], mask: vec![0; (w * h) as usize] }
    }

    fn put(&mut self, x: i32, y: i32, c: Rgb, a: f32) {
        if a <= 0.0 || x < 0 || y < 0 || x >= self.w || y >= self.h {
            return;
        }
        let i = ((y * self.w + x) * 4) as usize;
        let mix = |old: u8, new: u8| (old as f32 + (new as f32 - old as f32) * a).round() as u8;
        self.px[i] = mix(self.px[i], c.2);
        self.px[i + 1] = mix(self.px[i + 1], c.1);
        self.px[i + 2] = mix(self.px[i + 2], c.0);
        self.px[i + 3] = 255;
    }

    fn raise_mask(&mut self, x: i32, y: i32, a: f32) {
        if x < 0 || y < 0 || x >= self.w || y >= self.h {
            return;
        }
        let m = &mut self.mask[(y * self.w + x) as usize];
        *m = (*m).max((a * 255.0).round() as u8);
    }

    /// Rounded rectangle; `silhouette` also grows the window shape.
    pub fn rrect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, c: Rgb, silhouette: bool) {
        let (cx, cy) = (x + w / 2.0, y + h / 2.0);
        for py in (y.floor() as i32 - 1)..=((y + h).ceil() as i32 + 1) {
            for pxx in (x.floor() as i32 - 1)..=((x + w).ceil() as i32 + 1) {
                let (qx, qy) = ((pxx as f32 + 0.5 - cx).abs() - (w / 2.0 - r), (py as f32 + 0.5 - cy).abs() - (h / 2.0 - r));
                let d = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r;
                let a = cov(d);
                self.put(pxx, py, c, a);
                if silhouette {
                    self.raise_mask(pxx, py, a);
                }
            }
        }
    }

    pub fn circle(&mut self, cx: f32, cy: f32, r: f32, c: Rgb, silhouette: bool) {
        for py in ((cy - r).floor() as i32 - 1)..=((cy + r).ceil() as i32 + 1) {
            for pxx in ((cx - r).floor() as i32 - 1)..=((cx + r).ceil() as i32 + 1) {
                let d = ((pxx as f32 + 0.5 - cx).powi(2) + (py as f32 + 0.5 - cy).powi(2)).sqrt() - r;
                let a = cov(d);
                self.put(pxx, py, c, a);
                if silhouette {
                    self.raise_mask(pxx, py, a);
                }
            }
        }
    }

    pub fn ring(&mut self, cx: f32, cy: f32, r: f32, width: f32, c: Rgb) {
        for py in ((cy - r).floor() as i32 - 1)..=((cy + r).ceil() as i32 + 1) {
            for pxx in ((cx - r).floor() as i32 - 1)..=((cx + r).ceil() as i32 + 1) {
                let d = (((pxx as f32 + 0.5 - cx).powi(2) + (py as f32 + 0.5 - cy).powi(2)).sqrt() - (r - width / 2.0)).abs() - width / 2.0;
                self.put(pxx, py, c, cov(d));
            }
        }
    }

    /// Line with round caps.
    pub fn line(&mut self, a: (f32, f32), b: (f32, f32), width: f32, c: Rgb) {
        let (min_x, max_x) = (a.0.min(b.0) - width, a.0.max(b.0) + width);
        let (min_y, max_y) = (a.1.min(b.1) - width, a.1.max(b.1) + width);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len2 = (dx * dx + dy * dy).max(1e-6);
        for py in (min_y.floor() as i32)..=(max_y.ceil() as i32) {
            for pxx in (min_x.floor() as i32)..=(max_x.ceil() as i32) {
                let (qx, qy) = (pxx as f32 + 0.5 - a.0, py as f32 + 0.5 - a.1);
                let t = ((qx * dx + qy * dy) / len2).clamp(0.0, 1.0);
                let d = ((qx - dx * t).powi(2) + (qy - dy * t).powi(2)).sqrt() - width / 2.0;
                self.put(pxx, py, c, cov(d));
            }
        }
    }

    /// Straight colour + mask -> premultiplied BGRA ready for UpdateLayeredWindow.
    pub fn finish(&mut self) {
        for i in 0..(self.w * self.h) as usize {
            let a = self.mask[i] as u32;
            let o = i * 4;
            for k in 0..3 {
                self.px[o + k] = ((self.px[o + k] as u32 * a + 127) / 255) as u8;
            }
            self.px[o + 3] = a as u8;
        }
    }
}

impl Canvas {
    /// Filled polygon (even-odd) with anti-aliased edges.
    pub fn polygon(&mut self, pts: &[(f32, f32)], c: Rgb, silhouette: bool) {
        let n = pts.len();
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for p in pts {
            x0 = x0.min(p.0);
            y0 = y0.min(p.1);
            x1 = x1.max(p.0);
            y1 = y1.max(p.1);
        }
        for py in (y0.floor() as i32 - 1)..=(y1.ceil() as i32 + 1) {
            for pxx in (x0.floor() as i32 - 1)..=(x1.ceil() as i32 + 1) {
                let (qx, qy) = (pxx as f32 + 0.5, py as f32 + 0.5);
                let mut dmin = f32::MAX;
                let mut inside = false;
                let mut j = n - 1;
                for i in 0..n {
                    let (a, b) = (pts[i], pts[j]);
                    if (a.1 > qy) != (b.1 > qy) && qx < (b.0 - a.0) * (qy - a.1) / (b.1 - a.1) + a.0 {
                        inside = !inside;
                    }
                    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                    let t = (((qx - a.0) * dx + (qy - a.1) * dy) / (dx * dx + dy * dy).max(1e-6)).clamp(0.0, 1.0);
                    dmin = dmin.min(((qx - a.0 - dx * t).powi(2) + (qy - a.1 - dy * t).powi(2)).sqrt());
                    j = i;
                }
                let d = if inside { -dmin } else { dmin };
                let a = cov(d);
                self.put(pxx, py, c, a);
                if silhouette {
                    self.raise_mask(pxx, py, a);
                }
            }
        }
    }
}
