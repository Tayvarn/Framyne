//! Tiled [`rune::Pixels`] presentation of a remote framebuffer.
//!
//! Rune's CPU painter hashes each image instance's whole sampled crop to decide which screen
//! tiles changed, so a single full-desktop image marks the entire window dirty on every small
//! `Pixels::update_rects` patch. Splitting the framebuffer into fixed square tiles gives each
//! tile its own streaming handle: a small remote update then only touches one or two tile
//! handles and only repaints those screen regions, while a full-frame update still patches every
//! tile in place.

use crate::framebuffer::DirtyRects;
use rune::Pixels;

/// Edge length of one framebuffer tile in remote pixels.
pub const TILE_SIZE: u16 = 64;

/// A framebuffer split into a grid of independently patched [`Pixels`] handles.
#[derive(Clone, Debug)]
pub struct ScreenImage {
    pub width: u16,
    pub height: u16,
    pub cols: u16,
    pub rows: u16,
    tiles: Vec<Pixels>,
}

impl ScreenImage {
    /// Splits tightly packed RGBA8 bytes (`width * height * 4`) into tiles.
    pub fn from_rgba(width: u16, height: u16, rgba: &[u8]) -> ScreenImage {
        let cols = width.div_ceil(TILE_SIZE);
        let rows = height.div_ceil(TILE_SIZE);
        let mut tiles = Vec::with_capacity(cols as usize * rows as usize);
        let stride = width as usize * 4;
        for ty in 0..rows {
            for tx in 0..cols {
                let (ax, ay, tw, th) = tile_rect(width, height, tx, ty);
                let row_bytes = tw as usize * 4;
                let mut buf = vec![0u8; row_bytes * th as usize];
                for row in 0..th as usize {
                    let src = (ay as usize + row) * stride + ax as usize * 4;
                    let dst = row * row_bytes;
                    buf[dst..dst + row_bytes].copy_from_slice(&rgba[src..src + row_bytes]);
                }
                tiles.push(Pixels::from_rgba(tw as u32, th as u32, buf));
            }
        }
        ScreenImage {
            width,
            height,
            cols,
            rows,
            tiles,
        }
    }

    /// Pixel dimensions of tile `(tx, ty)`, whose origin is `(ax, ay)` in framebuffer pixels.
    pub fn tile_rect(&self, tx: u16, ty: u16) -> (u16, u16, u16, u16) {
        tile_rect(self.width, self.height, tx, ty)
    }

    /// The streaming handle for tile `(tx, ty)`.
    pub fn tile(&self, tx: u16, ty: u16) -> &Pixels {
        &self.tiles[ty as usize * self.cols as usize + tx as usize]
    }

    /// Patches the existing tile handles in place from the latest framebuffer bytes and dirty
    /// regions. Full updates recycle one scratch buffer through `Pixels::replace` so each full
    /// frame costs one copy; partial updates gather one touched tile and use `update_rects` so the
    /// tile's dirty history only mentions the changed sub-rectangles. `scratch` is reused across
    /// tiles and frames.
    pub fn patch(&self, fb_pixels: &[u8], dirty: &DirtyRects, scratch: &mut Vec<u8>) {
        let fb_stride = self.width as usize * 4;
        let mut locals: Vec<[u32; 4]> = Vec::new();
        for ty in 0..self.rows {
            for tx in 0..self.cols {
                let (ax, ay, tw, th) = self.tile_rect(tx, ty);
                locals.clear();
                if dirty.full {
                    locals.push([0, 0, tw as u32, th as u32]);
                } else {
                    for &[rx, ry, rw, rh] in &dirty.rects {
                        let x0 = rx.max(ax as u32);
                        let y0 = ry.max(ay as u32);
                        let x1 = (rx + rw).min((ax + tw) as u32);
                        let y1 = (ry + rh).min((ay + th) as u32);
                        if x0 < x1 && y0 < y1 {
                            locals.push([x0 - ax as u32, y0 - ay as u32, x1 - x0, y1 - y0]);
                        }
                    }
                }
                if locals.is_empty() {
                    continue;
                }
                let px = self.tile(tx, ty);
                if dirty.full {
                    // Gather the tile into a scratch Vec and hand ownership to Pixels::replace,
                    // recycling the previous buffer when the renderer is not reading it.
                    gather_tile(fb_pixels, fb_stride, ax, ay, tw, th, scratch);
                    let next = std::mem::take(scratch);
                    let old = px.replace(tw as u32, th as u32, next);
                    *scratch = old;
                } else if locals.len() == 1 && locals[0] == [0, 0, tw as u32, th as u32] {
                    gather_tile(fb_pixels, fb_stride, ax, ay, tw, th, scratch);
                    let next = std::mem::take(scratch);
                    let old = px.replace(tw as u32, th as u32, next);
                    *scratch = old;
                } else {
                    gather_tile(fb_pixels, fb_stride, ax, ay, tw, th, scratch);
                    px.update_rects(tw as u32, th as u32, scratch, &locals);
                }
            }
        }
    }
}

fn tile_rect(width: u16, height: u16, tx: u16, ty: u16) -> (u16, u16, u16, u16) {
    let ax = tx.saturating_mul(TILE_SIZE).min(width);
    let ay = ty.saturating_mul(TILE_SIZE).min(height);
    let tw = (width - ax).min(TILE_SIZE);
    let th = (height - ay).min(TILE_SIZE);
    (ax, ay, tw, th)
}

fn gather_tile(
    fb_pixels: &[u8],
    fb_stride: usize,
    ax: u16,
    ay: u16,
    tw: u16,
    th: u16,
    out: &mut Vec<u8>,
) {
    let row_bytes = tw as usize * 4;
    let len = row_bytes * th as usize;
    out.clear();
    out.reserve(len);
    for row in 0..th as usize {
        let src = (ay as usize + row) * fb_stride + ax as usize * 4;
        out.extend_from_slice(&fb_pixels[src..src + row_bytes]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screen_image_tiles_cover_the_framebuffer_and_patch_dirty_regions() {
        let (w, h) = (600u16, 330u16);
        let mut rgba = vec![0u8; w as usize * h as usize * 4];
        for px in rgba.as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
        let screen = ScreenImage::from_rgba(w, h, &rgba);
        assert_eq!(
            (screen.cols, screen.rows),
            (w.div_ceil(TILE_SIZE), h.div_ceil(TILE_SIZE))
        );
        assert_eq!(screen.tile_rect(0, 0), (0, 0, TILE_SIZE, TILE_SIZE));
        assert_eq!(
            screen.tile_rect(1, 1),
            (TILE_SIZE, TILE_SIZE, TILE_SIZE, TILE_SIZE)
        );
        let last_x = screen.cols - 1;
        let last_y = screen.rows - 1;
        let (_, _, lw, lh) = screen.tile_rect(last_x, last_y);
        assert_eq!(screen.tile(last_x, last_y).size(), (lw as u32, lh as u32));

        // Paint a red 16×16 patch crossing the tile boundaries at the first tile corner.
        let b = TILE_SIZE - 4;
        for y in b..b + 16 {
            for x in b..b + 16 {
                let at = (y as usize * w as usize + x as usize) * 4;
                rgba[at] = 255;
                rgba[at + 1] = 0;
                rgba[at + 2] = 0;
                rgba[at + 3] = 255;
            }
        }
        let mut dirty = DirtyRects::default();
        dirty.mark(b, b, 16, 16, w, h);
        let mut scratch = Vec::new();
        screen.patch(&rgba, &dirty, &mut scratch);
        assert_eq!(screen.tile(0, 0).to_rgba().unwrap().0, TILE_SIZE as u32);
        let tl = screen.tile(1, 1).to_rgba().unwrap().2;
        let at = (5 * TILE_SIZE as usize + 5) * 4;
        assert_eq!(&tl[at..at + 4], &[255, 0, 0, 255]);
        let top = screen.tile(1, 0).to_rgba().unwrap().2;
        let at = ((TILE_SIZE as usize - 2) * TILE_SIZE as usize + 5) * 4;
        assert_eq!(&top[at..at + 4], &[255, 0, 0, 255]);

        // A full patch replaces every tile's pixels.
        rgba[..4].copy_from_slice(&[0, 255, 0, 255]);
        let mut full = DirtyRects::default();
        full.mark_full();
        screen.patch(&rgba, &full, &mut scratch);
        let tl = screen.tile(0, 0).to_rgba().unwrap().2;
        assert_eq!(&tl[..4], &[0, 255, 0, 255]);
    }
}
