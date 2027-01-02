//! The client-side framebuffer: RGBA8 pixels ready for the UI to upload as an image.

/// An RFB pixel format (16 bytes on the wire, `PIXEL_FORMAT` in RFC 6143).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PixelFormat {
    pub bpp: u8,
    pub depth: u8,
    pub big_endian: bool,
    pub true_colour: bool,
    pub rmax: u16,
    pub gmax: u16,
    pub bmax: u16,
    pub rshift: u8,
    pub gshift: u8,
    pub bshift: u8,
}

impl Default for PixelFormat {
    fn default() -> Self {
        PixelFormat {
            bpp: 32,
            depth: 24,
            big_endian: false,
            true_colour: true,
            rmax: 255,
            gmax: 255,
            bmax: 255,
            rshift: 16,
            gshift: 8,
            bshift: 0,
        }
    }
}

impl PixelFormat {
    /// Decodes the 16-byte pixel format from `ServerInit`.
    pub fn from_bytes(b: &[u8]) -> PixelFormat {
        PixelFormat {
            bpp: b[0],
            depth: b[1],
            big_endian: b[2] != 0,
            true_colour: b[3] != 0,
            rmax: u16::from_be_bytes([b[4], b[5]]),
            gmax: u16::from_be_bytes([b[6], b[7]]),
            bmax: u16::from_be_bytes([b[8], b[9]]),
            rshift: b[10],
            gshift: b[11],
            bshift: b[12],
        }
    }

    /// True when Framyne can decode pixels in this format.
    pub fn supported(&self) -> bool {
        if !self.true_colour {
            return false;
        }
        if self.bpp != 32 && self.bpp != 16 && self.bpp != 8 {
            return false;
        }
        if self.rmax == 0 || self.gmax == 0 || self.bmax == 0 {
            return false;
        }
        let bpp = self.bpp as u64;
        if self.rshift as u64 + 16 > bpp
            || self.gshift as u64 + 16 > bpp
            || self.bshift as u64 + 16 > bpp
        {
            return false;
        }
        true
    }

    /// Bytes per pixel in this format (1, 2 or 4).
    pub fn bytes_per_pixel(&self) -> u64 {
        self.bpp as u64 / 8
    }

    /// True for the overwhelmingly common format: 32 bpp little-endian BGRX with 8 bits per channel.
    pub fn is_fast_bgrx(&self) -> bool {
        self.bpp == 32
            && self.true_colour
            && !self.big_endian
            && self.rmax == 255
            && self.gmax == 255
            && self.bmax == 255
            && self.rshift == 16
            && self.gshift == 8
            && self.bshift == 0
    }

    /// True for the 32 bpp big-endian RGBX variant.
    pub fn is_fast_rgbx_be(&self) -> bool {
        self.bpp == 32
            && self.true_colour
            && self.big_endian
            && self.rmax == 255
            && self.gmax == 255
            && self.bmax == 255
            && self.rshift == 24
            && self.gshift == 16
            && self.bshift == 8
    }
}

#[cfg(target_arch = "x86_64")]
fn is_x86_64_ssse3() -> bool {
    use std::sync::atomic::{AtomicU8, Ordering};
    static STATE: AtomicU8 = AtomicU8::new(0);
    match STATE.load(Ordering::Relaxed) {
        0 => {
            let ok = std::is_x86_feature_detected!("ssse3");
            STATE.store(if ok { 1 } else { 2 }, Ordering::Relaxed);
            ok
        }
        1 => true,
        _ => false,
    }
}

/// Converts clipped BGRX rows to RGBA8 four pixels at a time with SSSE3 (`pshufb`).
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "ssse3")]
#[allow(clippy::too_many_arguments)]
unsafe fn convert_bgrx_ssse3(
    src: &[u8],
    src_stride: usize,
    dst: &mut [u8],
    dst_stride: usize,
    dst_base: usize,
    cw: usize,
    ch: usize,
    step: usize,
) {
    use core::arch::x86_64::*;
    // BGRX -> RGBX byte order within each 16-byte group, then OR the opaque alpha byte.
    let shuffle = _mm_setr_epi8(2, 1, 0, 3, 6, 5, 4, 7, 10, 9, 8, 11, 14, 13, 12, 15);
    let alpha = _mm_set1_epi32(0xFF00_0000u32 as i32);
    unsafe {
        for row in 0..ch {
            let sp = src.as_ptr().add(row * src_stride);
            let dp = dst.as_mut_ptr().add(dst_base + row * dst_stride);
            let mut col = 0usize;
            while col + 4 <= cw {
                let v = _mm_loadu_si128(sp.add(col * step) as *const __m128i);
                let shuffled = _mm_shuffle_epi8(v, shuffle);
                let out = _mm_or_si128(shuffled, alpha);
                _mm_storeu_si128(dp.add(col * 4) as *mut __m128i, out);
                col += 4;
            }
            while col < cw {
                let s = sp.add(col * step);
                let d = dp.add(col * 4);
                *d = *s.add(2);
                *d.add(1) = *s.add(1);
                *d.add(2) = *s;
                *d.add(3) = 255;
                col += 1;
            }
        }
    }
}

fn read_pixel_value(pf: &PixelFormat, b: &[u8], at: usize) -> u32 {
    match pf.bpp {
        32 => {
            if pf.big_endian {
                u32::from_be_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
            } else {
                u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
            }
        }
        16 => {
            if pf.big_endian {
                u16::from_be_bytes([b[at], b[at + 1]]) as u32
            } else {
                u16::from_le_bytes([b[at], b[at + 1]]) as u32
            }
        }
        _ => b[at] as u32,
    }
}

fn scale_channel(v: u32, max: u16) -> u8 {
    let m = max as u32;
    ((v * 255 + m / 2) / m) as u8
}

/// Decodes one pixel into straight RGBA8. Used by tests and the slow path.
pub fn rgba_at(pf: &PixelFormat, b: &[u8], at: usize) -> [u8; 4] {
    if pf.is_fast_bgrx() {
        return [b[at + 2], b[at + 1], b[at], 255];
    }
    if pf.is_fast_rgbx_be() {
        return [b[at + 1], b[at + 2], b[at + 3], 255];
    }
    let v = read_pixel_value(pf, b, at);
    let r = (v >> pf.rshift) & pf.rmax as u32;
    let g = (v >> pf.gshift) & pf.gmax as u32;
    let bl = (v >> pf.bshift) & pf.bmax as u32;
    [
        scale_channel(r, pf.rmax),
        scale_channel(g, pf.gmax),
        scale_channel(bl, pf.bmax),
        255,
    ]
}

/// Bounded dirty-region log shared between a session worker and the UI.
///
/// The worker records the rectangles each framebuffer update touched; the UI consumes them to
/// patch the persistent [`rune::Pixels`] handle in place and upload only what changed. Once the
/// log fills, or a full framebuffer change arrives, it collapses to a single `full` flag so an
/// inactive or lagging window can never accumulate an unbounded list.
#[derive(Debug, Clone, Default)]
pub struct DirtyRects {
    pub rects: Vec<[u32; 4]>,
    pub full: bool,
}

impl DirtyRects {
    const MAX_RECTS: usize = 64;

    pub fn clear(&mut self) {
        self.rects.clear();
        self.full = false;
    }

    pub fn mark_full(&mut self) {
        self.full = true;
        self.rects.clear();
    }

    /// Records `(x, y, w, h)` clipped to a `fbw × fbh` framebuffer.
    pub fn mark(&mut self, x: u16, y: u16, w: u16, h: u16, fbw: u16, fbh: u16) {
        if self.full || fbw == 0 || fbh == 0 {
            return;
        }
        if x >= fbw || y >= fbh || w == 0 || h == 0 {
            return;
        }
        let cw = w.min(fbw - x) as u32;
        let ch = h.min(fbh - y) as u32;
        if x == 0 && y == 0 && cw == fbw as u32 && ch == fbh as u32 {
            self.mark_full();
            return;
        }
        let r = [x as u32, y as u32, cw, ch];
        let contains = |outer: &[u32; 4], inner: &[u32; 4]| {
            inner[0] >= outer[0]
                && inner[1] >= outer[1]
                && inner[0] + inner[2] <= outer[0] + outer[2]
                && inner[1] + inner[3] <= outer[1] + outer[3]
        };
        if self.rects.iter().any(|o| contains(o, &r)) {
            return;
        }
        self.rects.retain(|o| !contains(&r, o));
        if self.rects.len() >= Self::MAX_RECTS {
            self.mark_full();
            return;
        }
        self.rects.push(r);
    }
}

/// The client framebuffer. Pixels are RGBA8 in row-major order; alpha is always 255.
#[derive(Debug, Clone, Default)]
pub struct Framebuffer {
    pub w: u16,
    pub h: u16,
    pub pixels: Vec<u8>,
}

impl Framebuffer {
    pub fn new(w: u16, h: u16) -> Framebuffer {
        let mut fb = Framebuffer {
            w,
            h,
            pixels: vec![0u8; w as usize * h as usize * 4],
        };
        // Opaque black rather than transparent, so the surface never shows through before the
        // first frame.
        for px in fb.pixels.as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
        fb
    }

    /// Resizes the framebuffer, clearing it to opaque black. Keeps the old buffer when a dimension is 0.
    pub fn resize(&mut self, w: u16, h: u16) {
        if w == 0 || h == 0 {
            return;
        }
        if self.w == w && self.h == h {
            return;
        }
        self.w = w;
        self.h = h;
        self.pixels = vec![0u8; w as usize * h as usize * 4];
        for px in self.pixels.as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
    }

    /// Applies one raw-encoded rectangle. Rectangles are clipped to the framebuffer; returns
    /// `false` when `data` is too short or the rectangle lies completely outside.
    pub fn apply_raw(
        &mut self,
        pf: &PixelFormat,
        x: u16,
        y: u16,
        w: u16,
        h: u16,
        data: &[u8],
    ) -> bool {
        if w == 0 || h == 0 {
            return true;
        }
        if !pf.supported() {
            return false;
        }
        let step = pf.bytes_per_pixel() as usize;
        if data.len() < w as usize * h as usize * step {
            return false;
        }
        let fbw = self.w as usize;
        let fbh = self.h as usize;
        let x0 = x as usize;
        let y0 = y as usize;
        if x0 >= fbw || y0 >= fbh {
            return false;
        }
        let cw = (w as usize).min(fbw - x0);
        let ch = (h as usize).min(fbh - y0);
        let fast_bgrx = pf.is_fast_bgrx();
        let fast_rgbx = pf.is_fast_rgbx_be();
        let src_stride = w as usize * step;
        #[cfg(target_arch = "x86_64")]
        if fast_bgrx && cw >= 16 && is_x86_64_ssse3() {
            // SAFETY: detected SSSE3, slices are in bounds from the checks above and the
            // function processes whole 16-byte groups plus a scalar tail per row.
            unsafe {
                convert_bgrx_ssse3(
                    data,
                    src_stride,
                    &mut self.pixels,
                    fbw * 4,
                    y0 * fbw * 4 + x0 * 4,
                    cw,
                    ch,
                    step,
                );
            }
            return true;
        }
        if fast_bgrx || fast_rgbx {
            for row in 0..ch {
                let src_row = &data[row * src_stride..row * src_stride + cw * step];
                let dst_row = ((y0 + row) * fbw + x0) * 4;
                let dst = &mut self.pixels[dst_row..dst_row + cw * 4];
                if fast_bgrx {
                    for (s, d) in src_row
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .zip(dst.as_chunks_mut::<4>().0.iter_mut())
                    {
                        let v = u32::from_le_bytes(*s);
                        *d = [
                            ((v >> 16) & 0xFF) as u8,
                            ((v >> 8) & 0xFF) as u8,
                            (v & 0xFF) as u8,
                            255,
                        ];
                    }
                } else {
                    for (s, d) in src_row
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .zip(dst.as_chunks_mut::<4>().0.iter_mut())
                    {
                        *d = [s[1], s[2], s[3], 255];
                    }
                }
            }
        } else {
            for row in 0..ch {
                let src_row = row * src_stride;
                let dst_row = ((y0 + row) * fbw + x0) * 4;
                for col in 0..cw {
                    let s = src_row + col * step;
                    let px = rgba_at(pf, data, s);
                    let d = dst_row + col * 4;
                    self.pixels[d..d + 4].copy_from_slice(&px);
                }
            }
        }
        true
    }

    /// Applies a CopyRect: copies `w` by `h` pixels from `(sx, sy)` to `(x, y)` inside the
    /// framebuffer. Overlapping regions are handled correctly. Returns `false` when either
    /// rectangle is out of bounds.
    pub fn apply_copy(&mut self, x: u16, y: u16, w: u16, h: u16, sx: u16, sy: u16) -> bool {
        if w == 0 || h == 0 {
            return true;
        }
        let fbw = self.w as usize;
        let fbh = self.h as usize;
        let (x0, y0, s_x, s_y) = (x as usize, y as usize, sx as usize, sy as usize);
        let (cw, ch) = (w as usize, h as usize);
        if x0 + cw > fbw || y0 + ch > fbh || s_x + cw > fbw || s_y + ch > fbh {
            return false;
        }
        if x0 == s_x && y0 == s_y {
            return true;
        }
        let row_bytes = cw * 4;
        // Copy rows in the direction that never overwrites a source row before it is read;
        // `copy_within` handles horizontal overlap within each row with a memmove.
        if y0 <= s_y {
            for row in 0..ch {
                let src = ((s_y + row) * fbw + s_x) * 4;
                let dst = ((y0 + row) * fbw + x0) * 4;
                self.pixels.copy_within(src..src + row_bytes, dst);
            }
        } else {
            for row in (0..ch).rev() {
                let src = ((s_y + row) * fbw + s_x) * 4;
                let dst = ((y0 + row) * fbw + x0) * 4;
                self.pixels.copy_within(src..src + row_bytes, dst);
            }
        }
        true
    }

    /// Reads a pixel as RGBA8 from the client framebuffer.
    pub fn rgba(&self, x: u16, y: u16) -> [u8; 4] {
        let at = (y as usize * self.w as usize + x as usize) * 4;
        [
            self.pixels[at],
            self.pixels[at + 1],
            self.pixels[at + 2],
            self.pixels[at + 3],
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bgrx() -> PixelFormat {
        PixelFormat::default()
    }

    #[test]
    fn framebuffer_decodes_a_32bpp_bgrx_pixel() {
        let pf = bgrx();
        let data: [u8; 8] = [0x33, 0x22, 0x11, 0x00, 0xFF, 0x00, 0x00, 0x00];
        let a = rgba_at(&pf, &data, 0);
        assert_eq!(a, [0x11, 0x22, 0x33, 255]);
        let b = rgba_at(&pf, &data, 4);
        assert_eq!(b, [0x00, 0x00, 0xFF, 255]);
    }

    #[test]
    fn framebuffer_applies_wide_bgrx_rows() {
        let mut fb = Framebuffer::new(64, 3);
        let mut data = vec![0u8; 64 * 3 * 4];
        for y in 0..3 {
            for x in 0..64 {
                let at = (y * 64 + x) * 4;
                data[at] = x as u8; // B
                data[at + 1] = y as u8; // G
                data[at + 2] = 200; // R
                data[at + 3] = 0;
            }
        }
        assert!(fb.apply_raw(&bgrx(), 0, 0, 64, 3, &data));
        for y in 0..3 {
            for x in 0..64 {
                assert_eq!(fb.rgba(x as u16, y as u16), [200, y as u8, x as u8, 255]);
            }
        }
    }

    #[test]
    fn framebuffer_decodes_16bpp_rgb565_little_and_big_endian() {
        let le = PixelFormat {
            bpp: 16,
            depth: 16,
            big_endian: false,
            true_colour: true,
            rmax: 31,
            gmax: 63,
            bmax: 31,
            rshift: 11,
            gshift: 5,
            bshift: 0,
        };
        let d: [u8; 2] = [0x00, 0xF8];
        assert_eq!(rgba_at(&le, &d, 0), [255, 0, 0, 255]);
        let be = PixelFormat {
            big_endian: true,
            ..le
        };
        let e: [u8; 2] = [0xF8, 0x00];
        assert_eq!(rgba_at(&be, &e, 0), [255, 0, 0, 255]);
        let g: [u8; 2] = [0xE0, 0x07];
        assert_eq!(rgba_at(&le, &g, 0), [0, 255, 0, 255]);
        let bl: [u8; 2] = [0x1F, 0x00];
        assert_eq!(rgba_at(&le, &bl, 0), [0, 0, 255, 255]);
    }

    #[test]
    fn framebuffer_decodes_8bpp_true_colour() {
        let pf = PixelFormat {
            bpp: 8,
            depth: 8,
            big_endian: false,
            true_colour: true,
            rmax: 7,
            gmax: 7,
            bmax: 3,
            rshift: 5,
            gshift: 2,
            bshift: 0,
        };
        assert_eq!(rgba_at(&pf, &[0xFF], 0), [255, 255, 255, 255]);
        assert_eq!(rgba_at(&pf, &[0x00], 0), [0, 0, 0, 255]);
    }

    #[test]
    fn framebuffer_decodes_big_endian_32bpp_rgbx() {
        let pf = PixelFormat {
            bpp: 32,
            depth: 24,
            big_endian: true,
            true_colour: true,
            rmax: 255,
            gmax: 255,
            bmax: 255,
            rshift: 24,
            gshift: 16,
            bshift: 8,
        };
        let d: [u8; 4] = [0x00, 0x11, 0x22, 0x33];
        assert_eq!(rgba_at(&pf, &d, 0), [0x11, 0x22, 0x33, 255]);
    }

    #[test]
    fn framebuffer_rejects_formats_it_cannot_decode() {
        assert!(
            !PixelFormat {
                true_colour: false,
                ..Default::default()
            }
            .supported()
        );
        assert!(
            !PixelFormat {
                bpp: 24,
                ..Default::default()
            }
            .supported()
        );
        assert!(
            !PixelFormat {
                rmax: 0,
                ..Default::default()
            }
            .supported()
        );
        assert!(bgrx().supported());
        assert!(bgrx().is_fast_bgrx());
    }

    #[test]
    fn framebuffer_apply_raw_writes_a_clipped_rectangle() {
        let mut fb = Framebuffer::new(4, 3);
        let data: [u8; 16] = [1, 2, 3, 0, 4, 5, 6, 0, 7, 8, 9, 0, 10, 11, 12, 0];
        // 2x2 rect at (3,2) clips to the single bottom-right pixel: RGB (3, 2, 1).
        assert!(fb.apply_raw(&bgrx(), 3, 2, 2, 2, &data));
        assert_eq!(fb.rgba(3, 2), [3, 2, 1, 255]);
        // Untouched pixels stay opaque black.
        assert_eq!(fb.rgba(0, 0), [0, 0, 0, 255]);
        // A rectangle fully outside is reported as not applied.
        assert!(!fb.apply_raw(&bgrx(), 10, 10, 2, 2, &data));
        // A short payload is rejected.
        assert!(!fb.apply_raw(&bgrx(), 0, 0, 4, 4, &data));
    }

    #[test]
    fn framebuffer_apply_copy_handles_overlap() {
        let mut fb = Framebuffer::new(3, 1);
        // Row: red, green, blue.
        let data: [u8; 12] = [0, 0, 255, 0, 0, 255, 0, 0, 255, 0, 0, 0];
        assert!(fb.apply_raw(&bgrx(), 0, 0, 3, 1, &data));
        // Copy pixels 0..2 to start at 1 (overlapping): result red, red, green.
        assert!(fb.apply_copy(1, 0, 2, 1, 0, 0));
        assert_eq!(fb.rgba(1, 0), [255, 0, 0, 255]);
        assert_eq!(fb.rgba(2, 0), [0, 255, 0, 255]);
        // Out-of-bounds copies are rejected.
        assert!(!fb.apply_copy(2, 0, 2, 1, 0, 0));
    }

    #[test]
    fn framebuffer_resize_clears_to_opaque_black() {
        let mut fb = Framebuffer::new(2, 2);
        fb.resize(3, 2);
        assert_eq!((fb.w, fb.h), (3, 2));
        assert_eq!(fb.pixels.len(), 24);
        assert_eq!(fb.rgba(2, 1)[3], 255);
        fb.resize(0, 5);
        assert_eq!(fb.w, 3);
    }
}
