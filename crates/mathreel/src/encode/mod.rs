//! Output encoders. All of them return bytes; writing files is the caller's job.

pub mod gif;
pub mod svg;

/// Encode straight RGBA8 pixels as PNG. Fully opaque images are stored as RGB.
pub fn png(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
    let opaque = rgba.chunks_exact(4).all(|p| p[3] == 255);
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::High);
        if opaque {
            enc.set_color(png::ColorType::Rgb);
            let rgb: Vec<u8> = rgba.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
            let mut wr = enc.write_header().expect("png header");
            wr.write_image_data(&rgb).expect("png data");
        } else {
            enc.set_color(png::ColorType::Rgba);
            let mut wr = enc.write_header().expect("png header");
            wr.write_image_data(rgba).expect("png data");
        }
    }
    out
}

/// Shared byte buffer so the PNG writer can own a `Write` while we keep the bytes.
#[derive(Clone, Default)]
struct SharedBuf(std::rc::Rc<std::cell::RefCell<Vec<u8>>>);

impl std::io::Write for SharedBuf {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.0.borrow_mut().extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Incremental APNG writer. Each frame stores only the rectangle that changed since the
/// previous frame.
pub struct ApngWriter {
    buf: SharedBuf,
    writer: Option<png::Writer<SharedBuf>>,
    prev: Option<Vec<u8>>,
    w: u32,
    h: u32,
}

impl ApngWriter {
    pub fn new(w: u32, h: u32, frames: u32, fps: f64) -> ApngWriter {
        let buf = SharedBuf::default();
        let mut enc = png::Encoder::new(buf.clone(), w, h);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::Balanced);
        enc.set_animated(frames.max(1), 0).expect("apng");
        let (num, den) = fps_to_delay(fps);
        enc.set_frame_delay(num, den).expect("apng delay");
        let writer = enc.write_header().expect("apng header");
        ApngWriter { buf, writer: Some(writer), prev: None, w, h }
    }

    pub fn add(&mut self, rgba: &[u8]) {
        assert_eq!(rgba.len(), (self.w * self.h * 4) as usize);
        let rgb: Vec<u8> = rgba.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
        let Some(wr) = self.writer.as_mut() else { return };
        let (w, h) = (self.w as usize, self.h as usize);
        let rect = match &self.prev {
            None => Some((0, 0, w, h)),
            Some(prev) => changed_rect(prev, &rgb, w, h, 3),
        };
        // An unchanged frame still needs a (1x1) frame record to keep timing.
        let (x0, y0, x1, y1) = rect.unwrap_or((0, 0, 1, 1));
        if (x0, y0, x1, y1) == (0, 0, w, h) {
            wr.reset_frame_position().expect("apng");
            wr.reset_frame_dimension().expect("apng");
            wr.write_image_data(&rgb).expect("apng frame");
        } else {
            // position first back to the corner, so the new size always fits
            wr.reset_frame_position().expect("apng");
            wr.set_frame_dimension((x1 - x0) as u32, (y1 - y0) as u32).expect("apng");
            wr.set_frame_position(x0 as u32, y0 as u32).expect("apng");
            let mut sub = Vec::with_capacity((x1 - x0) * (y1 - y0) * 3);
            for y in y0..y1 {
                sub.extend_from_slice(&rgb[(y * w + x0) * 3..(y * w + x1) * 3]);
            }
            wr.write_image_data(&sub).expect("apng frame");
        }
        self.prev = Some(rgb);
    }

    pub fn finish(mut self) -> Vec<u8> {
        if let Some(w) = self.writer.take() {
            w.finish().expect("apng finish");
        }
        let out = self.buf.0.borrow().clone();
        out
    }
}

/// Bounding rectangle (x0, y0, x1, y1) of pixels that differ, or None if identical.
pub(crate) fn changed_rect(a: &[u8], b: &[u8], w: usize, h: usize, bpp: usize) -> Option<(usize, usize, usize, usize)> {
    let row = w * bpp;
    let mut y0 = None;
    let mut y1 = 0;
    for y in 0..h {
        if a[y * row..(y + 1) * row] != b[y * row..(y + 1) * row] {
            if y0.is_none() {
                y0 = Some(y);
            }
            y1 = y + 1;
        }
    }
    let y0 = y0?;
    let mut x0 = w;
    let mut x1 = 0;
    for y in y0..y1 {
        let ra = &a[y * row..(y + 1) * row];
        let rb = &b[y * row..(y + 1) * row];
        for x in 0..w {
            if ra[x * bpp..(x + 1) * bpp] != rb[x * bpp..(x + 1) * bpp] {
                x0 = x0.min(x);
                break;
            }
        }
        for x in (0..w).rev() {
            if ra[x * bpp..(x + 1) * bpp] != rb[x * bpp..(x + 1) * bpp] {
                x1 = x1.max(x + 1);
                break;
            }
        }
    }
    Some((x0, y0, x1, y1))
}

fn fps_to_delay(fps: f64) -> (u16, u16) {
    let r = fps.round();
    if (fps - r).abs() < 1e-9 && (1.0..=1000.0).contains(&r) {
        (1, r as u16)
    } else {
        (1000, (fps * 1000.0).round().clamp(1.0, 65535.0) as u16)
    }
}
