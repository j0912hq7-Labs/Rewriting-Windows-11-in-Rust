//! Pure-Rust 32-bit top-down BGRA DIB sub-pixel Signed Distance Field (SDF) renderer,
//! analytical `24x24` `stroke-width="1.875"` Lucide vector icon rasterizer,
//! anti-aliased `1.5px` Argus sparkline waveform plotter, and deterministic PNG encoder.

use std::ffi::c_void;
use std::f32::consts::TAU;
use std::io::Write;
use std::ptr::null_mut;

use flate2::Compression;
use flate2::write::ZlibEncoder;

use crate::s2c_shell::ffi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleDC, CreateDIBSection,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, HANDLE, HBITMAP, HDC, RECT, SRCCOPY, SelectObject,
    SetBkMode, TRANSPARENT,
};

/// Argus product icon stroke width on the 24x24 Lucide grid (`assets.rs`: `1.875`).
pub const LUCIDE_STROKE_WIDTH: f32 = 1.875;

/// Exact Lucide vector icons used across the 1:1 Argus Start Menu, Power Flyout, and Shell UI.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ArgusIcon {
    /// `user.svg`
    User,
    /// `users.svg`
    Users,
    /// `monitor.svg`
    Monitor,
    /// `network.svg`
    Network,
    /// `settings.svg`
    Settings,
    /// `sliders-horizontal.svg`
    Sliders,
    /// `puzzle.svg`
    Puzzle,
    /// `database.svg`
    Database,
    /// `bluetooth.svg`
    Bluetooth,
    /// `microchip.svg`
    Microchip,
    /// `blocks.svg`
    Blocks,
    /// `terminal.svg`
    Terminal,
    /// `square-terminal.svg`
    SquareTerminal,
    /// `power.svg`
    Power,
    /// `lock.svg`
    Lock,
    /// `log-out.svg`
    LogOut,
    /// `moon.svg`
    Moon,
    /// `rotate-cw.svg`
    RotateCw,
    /// `search.svg`
    Search,
    /// `menu.svg`
    Menu,
    /// `arrow-left.svg`
    ArrowLeft,
    /// `chevron-right.svg`
    ChevronRight,
    /// `chevron-up.svg`
    ChevronUp,
    /// `app-window.svg`
    AppWindow,
}

/// 32-bit top-down BGRA Win32 DIB backbuffer allowing zero-copy sub-pixel SDF drawing,
/// ClearType GDI `DrawTextW`, `DrawIconEx` real `HICON` compositing, and deterministic PNG export.
pub struct DibCanvas {
    pub width: i32,
    pub height: i32,
    pub hdc: HDC,
    hbmp: HBITMAP,
    old_bmp: HANDLE,
    bits: *mut u8,
}

impl DibCanvas {
    /// Allocates a new top-down 32-bit BGRA `DIBSection` and selects it into a memory `HDC`.
    pub fn new(width: i32, height: i32) -> Option<Self> {
        if width <= 0 || height <= 0 {
            return None;
        }
        let bmi = BITMAPINFO {
            bmi_header: BITMAPINFOHEADER {
                bi_size: size_of::<BITMAPINFOHEADER>() as u32,
                bi_width: width,
                bi_height: -height, // negative = top-down row order
                bi_planes: 1,
                bi_bit_count: 32,
                bi_compression: BI_RGB,
                bi_size_image: (width * height * 4) as u32,
                bi_x_pels_per_meter: 0,
                bi_y_pels_per_meter: 0,
                bi_clr_used: 0,
                bi_clr_important: 0,
            },
            bmi_colors: [0],
        };
        let hdc = unsafe { CreateCompatibleDC(null_mut()) };
        if hdc.is_null() {
            return None;
        }
        let mut raw_bits: *mut c_void = null_mut();
        let hbmp = unsafe {
            CreateDIBSection(hdc, &bmi, DIB_RGB_COLORS, &mut raw_bits, null_mut(), 0)
        };
        if hbmp.is_null() || raw_bits.is_null() {
            unsafe {
                let _ = DeleteDC(hdc);
            }
            return None;
        }
        let old_bmp = unsafe { SelectObject(hdc, hbmp) };
        unsafe {
            let _ = SetBkMode(hdc, TRANSPARENT);
        }
        let mut canvas = Self {
            width,
            height,
            hdc,
            hbmp,
            old_bmp,
            bits: raw_bits.cast::<u8>(),
        };
        canvas.clear(0x000000, 0);
        Some(canvas)
    }

    /// Mutable access to raw `[B, G, R, A]` pixel bytes (`width * height * 4`).
    pub fn pixels_mut(&mut self) -> &mut [u8] {
        let len = (self.width as usize) * (self.height as usize) * 4;
        unsafe { std::slice::from_raw_parts_mut(self.bits, len) }
    }

    /// Read-only access to raw `[B, G, R, A]` pixel bytes (`width * height * 4`).
    pub fn pixels(&self) -> &[u8] {
        let len = (self.width as usize) * (self.height as usize) * 4;
        unsafe { std::slice::from_raw_parts(self.bits, len) }
    }

    /// Clears the entire canvas to `rgb` (`0xRRGGBB`) and `alpha`.
    pub fn clear(&mut self, rgb: u32, alpha: u8) {
        let (r, g, b) = unpack_rgb(rgb);
        let px = [b, g, r, alpha];
        for dst in self.pixels_mut().chunks_exact_mut(4) {
            dst.copy_from_slice(&px);
        }
    }

    /// Blits the finished backbuffer onto a target window/screen `HDC`.
    pub fn present(&self, target_hdc: HDC, dst_x: i32, dst_y: i32) {
        if target_hdc.is_null() {
            return;
        }
        unsafe {
            let _ = BitBlt(
                target_hdc,
                dst_x,
                dst_y,
                self.width,
                self.height,
                self.hdc,
                0,
                0,
                SRCCOPY,
            );
        }
    }

    /// Composites `child` onto `self` at `(dst_x, dst_y)`, respecting `child`'s rounded mask
    /// `corner_radius_px` so popup flyout previews blend cleanly over a parent surface.
    pub fn composite_rounded_surface(
        &mut self,
        child: &Self,
        dst_x: i32,
        dst_y: i32,
        corner_radius_px: f32,
    ) {
        let cw = child.width as f32;
        let ch = child.height as f32;
        let src_buf = child.pixels();
        let sw = self.width;
        let sh = self.height;
        let dst_buf = self.pixels_mut();

        for cy in 0..child.height {
            let ty = dst_y + cy;
            if ty < 0 || ty >= sh {
                continue;
            }
            for cx in 0..child.width {
                let tx = dst_x + cx;
                if tx < 0 || tx >= sw {
                    continue;
                }
                let sd = sd_round_box(cx as f32 + 0.5, cy as f32 + 0.5, 0.0, 0.0, cw, ch, corner_radius_px);
                let cov = (0.5 - sd).clamp(0.0, 1.0);
                if cov <= 0.0 {
                    continue;
                }
                let s_idx = ((cy * child.width + cx) * 4) as usize;
                let d_idx = ((ty * sw + tx) * 4) as usize;
                let sb = src_buf[s_idx];
                let sg = src_buf[s_idx + 1];
                let sr = src_buf[s_idx + 2];
                blend_pixel(&mut dst_buf[d_idx..d_idx + 4], sr, sg, sb, cov);
            }
        }
    }

    /// Drop shadow halo under an elevated flyout (`dst_rc`) before compositing the flyout.
    pub fn draw_soft_shadow(&mut self, rc: RECT, radius_px: f32, spread_px: f32, max_alpha: f32) {
        let pad = (spread_px.ceil() as i32) + 2;
        let x0 = (rc.left - pad).max(0);
        let y0 = (rc.top - pad).max(0);
        let x1 = (rc.right + pad).min(self.width);
        let y1 = (rc.bottom + pad + 4).min(self.height);
        let bx0 = rc.left as f32;
        let by0 = (rc.top + 2) as f32;
        let bx1 = rc.right as f32;
        let by1 = (rc.bottom + 2) as f32;
        let w = self.width;
        let buf = self.pixels_mut();
        let inv_spread = 1.0 / spread_px.max(1.0);

        for py in y0..y1 {
            for px in x0..x1 {
                let sd = sd_round_box(px as f32 + 0.5, py as f32 + 0.5, bx0, by0, bx1, by1, radius_px);
                if sd <= -1.0 {
                    continue;
                }
                let t = (1.0 - (sd.max(0.0) * inv_spread)).clamp(0.0, 1.0);
                let a = max_alpha * t * t;
                if a > 0.002 {
                    let idx = ((py * w + px) * 4) as usize;
                    blend_pixel(&mut buf[idx..idx + 4], 0, 0, 0, a);
                }
            }
        }
    }

    /// Fills an axis-aligned solid rectangle with opaque `rgb`.
    pub fn fill_rect_opaque(&mut self, rc: RECT, rgb: u32) {
        let x0 = rc.left.clamp(0, self.width);
        let y0 = rc.top.clamp(0, self.height);
        let x1 = rc.right.clamp(0, self.width);
        let y1 = rc.bottom.clamp(0, self.height);
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let (r, g, b) = unpack_rgb(rgb);
        let px = [b, g, r, 255];
        let stride = (self.width as usize) * 4;
        let buf = self.pixels_mut();
        for y in y0..y1 {
            let row_start = (y as usize) * stride + (x0 as usize) * 4;
            let row_end = (y as usize) * stride + (x1 as usize) * 4;
            for dst in buf[row_start..row_end].chunks_exact_mut(4) {
                dst.copy_from_slice(&px);
            }
        }
    }

    /// Draws a sub-pixel anti-aliased SDF rounded rectangle with optional `1px` hairline border
    /// and optional tactile Fluent bottom border accent.
    #[allow(clippy::too_many_arguments)]
    pub fn fill_round_rect_sdf(
        &mut self,
        rc: RECT,
        radius_px: f32,
        fill_rgb: u32,
        fill_alpha: f32,
        border: Option<(u32, f32)>,
        tactile_bottom_rgb: Option<u32>,
    ) {
        if rc.right <= rc.left || rc.bottom <= rc.top {
            return;
        }
        let x0 = (rc.left - 1).max(0);
        let y0 = (rc.top - 1).max(0);
        let x1 = (rc.right + 1).min(self.width);
        let y1 = (rc.bottom + 1).min(self.height);
        let fx0 = rc.left as f32;
        let fy0 = rc.top as f32;
        let fx1 = rc.right as f32;
        let fy1 = rc.bottom as f32;

        let (fr, fg, fb) = unpack_rgb(fill_rgb);
        let fa = fill_alpha.clamp(0.0, 1.0);
        let w = self.width;
        let buf = self.pixels_mut();

        for py in y0..y1 {
            let cy = py as f32 + 0.5;
            for px in x0..x1 {
                let cx = px as f32 + 0.5;
                let sd = sd_round_box(cx, cy, fx0, fy0, fx1, fy1, radius_px);
                let outer_cov = (0.5 - sd).clamp(0.0, 1.0);
                if outer_cov <= 0.0 {
                    continue;
                }
                let idx = ((py * w + px) * 4) as usize;
                if let Some((b_rgb, b_width)) = border {
                    let inner_cov = (0.5 - (sd + b_width)).clamp(0.0, 1.0);
                    let ring_cov = (outer_cov - inner_cov).max(0.0);
                    if inner_cov > 0.0 && fa > 0.0 {
                        blend_pixel(&mut buf[idx..idx + 4], fr, fg, fb, inner_cov * fa);
                    }
                    if ring_cov > 0.0 {
                        let actual_b_rgb = if let Some(bot_rgb) = tactile_bottom_rgb {
                            let bot_t = ((cy - (fy1 - radius_px.max(2.0) * 0.65))
                                / (radius_px.max(2.0) * 0.65))
                                .clamp(0.0, 1.0);
                            lerp_rgb(b_rgb, bot_rgb, bot_t)
                        } else {
                            b_rgb
                        };
                        let (br, bg, bb) = unpack_rgb(actual_b_rgb);
                        blend_pixel(&mut buf[idx..idx + 4], br, bg, bb, ring_cov);
                    }
                } else if fa > 0.0 {
                    blend_pixel(&mut buf[idx..idx + 4], fr, fg, fb, outer_cov * fa);
                }
            }
        }
    }

    /// Draws ONLY the outer `border_width` anti-aliased SDF rounded frame border over existing
    /// interior content (ideal for framing dual-column surfaces without overwriting their fill).
    /// Also masks exterior corner pixels (`sd > 0`) against `backdrop_rgb` when provided.
    pub fn stroke_outer_round_frame(
        &mut self,
        rc: RECT,
        radius_px: f32,
        border_width: f32,
        border_rgb: u32,
        backdrop_rgb: Option<u32>,
    ) {
        let x0 = rc.left.max(0);
        let y0 = rc.top.max(0);
        let x1 = rc.right.min(self.width);
        let y1 = rc.bottom.min(self.height);
        let fx0 = rc.left as f32;
        let fy0 = rc.top as f32;
        let fx1 = rc.right as f32;
        let fy1 = rc.bottom as f32;
        let (br, bg, bb) = unpack_rgb(border_rgb);
        let w = self.width;
        let buf = self.pixels_mut();

        for py in y0..y1 {
            let cy = py as f32 + 0.5;
            // Optimization: skip interior rows away from top/bottom border and corners
            let in_y_mid = cy > fy0 + radius_px + border_width + 1.5
                && cy < fy1 - radius_px - border_width - 1.5;
            for px in x0..x1 {
                let cx = px as f32 + 0.5;
                if in_y_mid
                    && cx > fx0 + border_width + 1.5
                    && cx < fx1 - border_width - 1.5
                {
                    continue;
                }
                let sd = sd_round_box(cx, cy, fx0, fy0, fx1, fy1, radius_px);
                let outer_cov = (0.5 - sd).clamp(0.0, 1.0);
                let inner_cov = (0.5 - (sd + border_width)).clamp(0.0, 1.0);
                let idx = ((py * w + px) * 4) as usize;

                if let Some(bg_out) = backdrop_rgb
                    && outer_cov < 1.0
                {
                    let (or, og, ob) = unpack_rgb(bg_out);
                    blend_pixel(&mut buf[idx..idx + 4], or, og, ob, 1.0 - outer_cov);
                }
                let ring_cov = (outer_cov - inner_cov).max(0.0);
                if ring_cov > 0.0 {
                    blend_pixel(&mut buf[idx..idx + 4], br, bg, bb, ring_cov);
                }
            }
        }
    }

    /// Draws a sub-pixel anti-aliased filled circle (`dot` or avatar badge).
    pub fn fill_circle_sdf(
        &mut self,
        cx: f32,
        cy: f32,
        radius_px: f32,
        fill_rgb: u32,
        fill_alpha: f32,
        border: Option<(u32, f32)>,
    ) {
        let pad = (radius_px.ceil() as i32) + 2;
        let x0 = ((cx as i32) - pad).max(0);
        let y0 = ((cy as i32) - pad).max(0);
        let x1 = ((cx as i32) + pad + 1).min(self.width);
        let y1 = ((cy as i32) + pad + 1).min(self.height);
        let (fr, fg, fb) = unpack_rgb(fill_rgb);
        let fa = fill_alpha.clamp(0.0, 1.0);
        let w = self.width;
        let buf = self.pixels_mut();

        for py in y0..y1 {
            for px in x0..x1 {
                let d = (px as f32 + 0.5 - cx).hypot(py as f32 + 0.5 - cy) - radius_px;
                let outer = (0.5 - d).clamp(0.0, 1.0);
                if outer <= 0.0 {
                    continue;
                }
                let idx = ((py * w + px) * 4) as usize;
                if let Some((b_rgb, bw)) = border {
                    let inner = (0.5 - (d + bw)).clamp(0.0, 1.0);
                    let ring = (outer - inner).max(0.0);
                    if inner > 0.0 && fa > 0.0 {
                        blend_pixel(&mut buf[idx..idx + 4], fr, fg, fb, inner * fa);
                    }
                    if ring > 0.0 {
                        let (br, bg, bb) = unpack_rgb(b_rgb);
                        blend_pixel(&mut buf[idx..idx + 4], br, bg, bb, ring);
                    }
                } else if fa > 0.0 {
                    blend_pixel(&mut buf[idx..idx + 4], fr, fg, fb, outer * fa);
                }
            }
        }
    }

    /// Draws a crisp `1px` horizontal hairline.
    pub fn draw_hline(&mut self, x0: i32, x1: i32, y: i32, rgb: u32, alpha: f32) {
        if y < 0 || y >= self.height {
            return;
        }
        let sx0 = x0.clamp(0, self.width);
        let sx1 = x1.clamp(0, self.width);
        if sx1 <= sx0 {
            return;
        }
        let (r, g, b) = unpack_rgb(rgb);
        let a = alpha.clamp(0.0, 1.0);
        let w = self.width;
        let buf = self.pixels_mut();
        for x in sx0..sx1 {
            let idx = ((y * w + x) * 4) as usize;
            blend_pixel(&mut buf[idx..idx + 4], r, g, b, a);
        }
    }

    /// Draws a crisp `1px` vertical hairline.
    pub fn draw_vline(&mut self, x: i32, y0: i32, y1: i32, rgb: u32, alpha: f32) {
        if x < 0 || x >= self.width {
            return;
        }
        let sy0 = y0.clamp(0, self.height);
        let sy1 = y1.clamp(0, self.height);
        if sy1 <= sy0 {
            return;
        }
        let (r, g, b) = unpack_rgb(rgb);
        let a = alpha.clamp(0.0, 1.0);
        let w = self.width;
        let buf = self.pixels_mut();
        for y in sy0..sy1 {
            let idx = ((y * w + x) * 4) as usize;
            blend_pixel(&mut buf[idx..idx + 4], r, g, b, a);
        }
    }

    /// Renders an analytical `24x24` `stroke-width="1.875"` rounded-cap/rounded-join Lucide
    /// vector icon into `[x, y, x + size_px, y + size_px]` using 2x2 sub-pixel SDF supersampling.
    pub fn draw_lucide_icon(
        &mut self,
        icon: ArgusIcon,
        x: f32,
        y: f32,
        size_px: f32,
        rgb: u32,
        alpha: f32,
    ) {
        if size_px <= 1.0 {
            return;
        }
        let geom = icon_geometry(icon);
        let scale = size_px / 24.0;
        let half_stroke_vb = 0.5 * LUCIDE_STROKE_WIDTH;
        let (r, g, b) = unpack_rgb(rgb);
        let base_a = alpha.clamp(0.0, 1.0);

        let x0 = (x.floor() as i32 - 1).max(0);
        let y0 = (y.floor() as i32 - 1).max(0);
        let x1 = ((x + size_px).ceil() as i32 + 1).min(self.width);
        let y1 = ((y + size_px).ceil() as i32 + 1).min(self.height);
        let w = self.width;
        let buf = self.pixels_mut();

        const SUB: [f32; 2] = [0.25, 0.75];
        for py in y0..y1 {
            for px in x0..x1 {
                let mut acc = 0.0f32;
                for &sy in &SUB {
                    let vy = (py as f32 + sy - y) / scale;
                    for &sx in &SUB {
                        let vx = (px as f32 + sx - x) / scale;
                        let d_vb = geom.distance(vx, vy);
                        let sd_px = (d_vb - half_stroke_vb) * scale;
                        acc += (0.5 - sd_px).clamp(0.0, 1.0);
                    }
                }
                let cov = (acc * 0.25) * base_a;
                if cov > 0.003 {
                    let idx = ((py * w + px) * 4) as usize;
                    blend_pixel(&mut buf[idx..idx + 4], r, g, b, cov);
                }
            }
        }
    }

    /// Renders an Argus 1:1 anti-aliased `1.5 DIP` sparkline waveform with `20%` vertical gradient
    /// area fill and smooth left-side fade-in (`vitals.rs` `FILL = 0.20`, `CURVE_FADE`).
    /// `samples` holds normalized values in `0.0..=1.0`, oldest first.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_sparkline(
        &mut self,
        plot_rc: RECT,
        clip_card_rc: RECT,
        clip_card_radius_px: f32,
        samples: &[f32],
        color_rgb: u32,
        stroke_px: f32,
        fade_range: (f32, f32),
    ) {
        if samples.len() < 2 || plot_rc.width() <= 2 || plot_rc.height() <= 2 {
            return;
        }
        let pw = plot_rc.width() as f32;
        let ph = plot_rc.height() as f32;
        let px0 = plot_rc.left as f32;
        let py0 = plot_rc.top as f32;
        let py1 = plot_rc.bottom as f32;

        // Build device-space polyline points `(x_i, y_i)` across `[px0..px0+pw]`
        let n = samples.len();
        let mut pts: Vec<(f32, f32)> = Vec::with_capacity(n);
        for (i, &val) in samples.iter().enumerate() {
            let tx = (i as f32) / ((n - 1) as f32);
            let x = px0 + tx * pw;
            let clamped = val.clamp(0.0, 1.0);
            // Leave half-stroke headroom at top and bottom so peaks are never shaved
            let usable_h = (ph - stroke_px - 1.0).max(2.0);
            let y = (py1 - 0.5 * stroke_px - 0.5) - clamped * usable_h;
            pts.push((x, y));
        }

        let (cr, cg, cb) = unpack_rgb(color_rgb);
        let half_s = 0.5 * stroke_px.max(1.0);
        let x0 = plot_rc.left.max(0);
        let x1 = plot_rc.right.min(self.width);
        let y0 = (plot_rc.top - 2).max(0);
        let y1 = (plot_rc.bottom + 2).min(self.height);

        let cx0 = clip_card_rc.left as f32;
        let cy0 = clip_card_rc.top as f32;
        let cx1 = clip_card_rc.right as f32;
        let cy1 = clip_card_rc.bottom as f32;
        let w = self.width;
        let buf = self.pixels_mut();

        // Precompute interpolated curve Y at each pixel column X for fast area-fill evaluation
        let mut curve_y_at_x = vec![py1; (x1 - x0) as usize];
        let mut seg_idx = 0usize;
        for (col, slot) in curve_y_at_x.iter_mut().enumerate() {
            let cx = (x0 + col as i32) as f32 + 0.5;
            while seg_idx + 2 < pts.len() && pts[seg_idx + 1].0 < cx {
                seg_idx += 1;
            }
            let (ax, ay) = pts[seg_idx];
            let (bx, by) = pts[seg_idx + 1];
            let t = if (bx - ax).abs() > 1e-5 {
                ((cx - ax) / (bx - ax)).clamp(0.0, 1.0)
            } else {
                0.0
            };
            *slot = ay + (by - ay) * t;
        }

        for py in y0..y1 {
            let cy = py as f32 + 0.5;
            // Vertical gradient factor: 1.0 at plot top -> 0.0 at plot bottom (`vitals.rs` `FILL = 0.20`)
            let v_grad = (1.0 - ((cy - py0) / ph).clamp(0.0, 1.0)).clamp(0.0, 1.0);
            for px in x0..x1 {
                let cx = px as f32 + 0.5;
                // Clip smoothly to parent rounded card interior
                let card_sd = sd_round_box(cx, cy, cx0, cy0, cx1, cy1, clip_card_radius_px);
                let card_clip = (0.5 - (card_sd + 1.0)).clamp(0.0, 1.0);
                if card_clip <= 0.0 {
                    continue;
                }

                // Horizontal fade-in from left (`CURVE_FADE`)
                let tx = ((cx - px0) / pw).clamp(0.0, 1.0);
                let fade_x = smoothstep(fade_range.0, fade_range.1, tx);
                if fade_x <= 0.002 {
                    continue;
                }

                // Distance to nearby polyline segments (check local window around `cx`)
                let approx_seg = ((tx * ((n - 1) as f32)) as usize).min(n - 2);
                let s_lo = approx_seg.saturating_sub(3);
                let s_hi = (approx_seg + 4).min(n - 1);
                let mut min_d = f32::MAX;
                for s in s_lo..s_hi {
                    let d = dist_to_segment(cx, cy, pts[s].0, pts[s].1, pts[s + 1].0, pts[s + 1].1);
                    if d < min_d {
                        min_d = d;
                    }
                }
                let line_cov = (0.5 - (min_d - half_s)).clamp(0.0, 1.0);

                // Area fill below interpolated curve
                let y_curve = curve_y_at_x[(px - x0) as usize];
                let fill_cov = (cy - y_curve + 0.5).clamp(0.0, 1.0)
                    * ((py1 - cy + 0.5).clamp(0.0, 1.0));
                let fill_a = 0.20 * v_grad * fill_cov;
                let line_a = 0.96 * line_cov;
                let combined_a = (line_a + fill_a * (1.0 - line_a)) * fade_x * card_clip;

                if combined_a > 0.003 {
                    let idx = ((py * w + px) * 4) as usize;
                    blend_pixel(&mut buf[idx..idx + 4], cr, cg, cb, combined_a);
                }
            }
        }
    }

    /// Encodes the canvas as a deterministic 8-bit RGBA PNG byte vector using `flate2`.
    /// Restores `A = 255` across interior pixels (since GDI ClearType `DrawTextW` writes `A = 0`),
    /// while optionally preserving anti-aliased rounded outer corners when `transparent_corners_radius`
    /// is specified without an opaque backdrop.
    pub fn encode_png(&self, corner_mask_radius_px: Option<f32>) -> Vec<u8> {
        let w = self.width as usize;
        let h = self.height as usize;
        let src = self.pixels();
        let mut raw_scanlines = Vec::with_capacity(h * (1 + w * 4));
        let fw = self.width as f32;
        let fh = self.height as f32;

        for y in 0..h {
            raw_scanlines.push(0u8); // Filter type 0 (None) for 100% deterministic output
            for x in 0..w {
                let idx = (y * w + x) * 4;
                let b = src[idx];
                let g = src[idx + 1];
                let r = src[idx + 2];
                let a = if let Some(rad) = corner_mask_radius_px {
                    let sd = sd_round_box(x as f32 + 0.5, y as f32 + 0.5, 0.0, 0.0, fw, fh, rad);
                    ((0.5 - sd).clamp(0.0, 1.0) * 255.0).round() as u8
                } else {
                    255u8
                };
                raw_scanlines.extend_from_slice(&[r, g, b, a]);
            }
        }

        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        let _ = encoder.write_all(&raw_scanlines);
        let compressed = encoder.finish().unwrap_or_default();

        let mut out = Vec::with_capacity(64 + compressed.len());
        out.extend_from_slice(b"\x89PNG\r\n\x1a\n");

        let mut ihdr = [0u8; 13];
        ihdr[0..4].copy_from_slice(&(self.width as u32).to_be_bytes());
        ihdr[4..8].copy_from_slice(&(self.height as u32).to_be_bytes());
        ihdr[8] = 8; // bit depth 8
        ihdr[9] = 6; // color type 6 = RGBA
        ihdr[10] = 0;
        ihdr[11] = 0;
        ihdr[12] = 0;
        write_png_chunk(&mut out, *b"IHDR", &ihdr);
        write_png_chunk(&mut out, *b"IDAT", &compressed);
        write_png_chunk(&mut out, *b"IEND", &[]);
        out
    }
}

impl Drop for DibCanvas {
    fn drop(&mut self) {
        unsafe {
            if !self.hdc.is_null() {
                if !self.old_bmp.is_null() {
                    let _ = SelectObject(self.hdc, self.old_bmp);
                }
                let _ = DeleteDC(self.hdc);
            }
            if !self.hbmp.is_null() {
                let _ = DeleteObject(self.hbmp);
            }
        }
    }
}

#[inline]
pub const fn unpack_rgb(rgb: u32) -> (u8, u8, u8) {
    (
        ((rgb >> 16) & 0xFF) as u8,
        ((rgb >> 8) & 0xFF) as u8,
        (rgb & 0xFF) as u8,
    )
}

#[inline]
pub fn lerp_rgb(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let (ar, ag, ab) = unpack_rgb(a);
    let (br, bg, bb) = unpack_rgb(b);
    let r = (ar as f32 + (br as f32 - ar as f32) * t).round() as u32;
    let g = (ag as f32 + (bg as f32 - ag as f32) * t).round() as u32;
    let bl = (ab as f32 + (bb as f32 - ab as f32) * t).round() as u32;
    (r << 16) | (g << 8) | bl
}

#[inline]
fn blend_pixel(dst_bgra: &mut [u8], sr: u8, sg: u8, sb: u8, alpha: f32) {
    let a = alpha.clamp(0.0, 1.0);
    let inv = 1.0 - a;
    dst_bgra[0] = (dst_bgra[0] as f32 * inv + sb as f32 * a).round() as u8;
    dst_bgra[1] = (dst_bgra[1] as f32 * inv + sg as f32 * a).round() as u8;
    dst_bgra[2] = (dst_bgra[2] as f32 * inv + sr as f32 * a).round() as u8;
    dst_bgra[3] = 255;
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    if edge1 <= edge0 {
        return if x >= edge0 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Exact 2D Signed Distance Field to a rounded box `[x0, y0, x1, y1]` with corner radius `r`.
#[inline]
pub fn sd_round_box(px: f32, py: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> f32 {
    let cx = 0.5 * (x0 + x1);
    let cy = 0.5 * (y0 + y1);
    let hx = 0.5 * (x1 - x0);
    let hy = 0.5 * (y1 - y0);
    let rc = r.clamp(0.0, hx.min(hy));
    let qx = (px - cx).abs() - (hx - rc);
    let qy = (py - cy).abs() - (hy - rc);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - rc
}

/// Exact Euclidean distance from `(px, py)` to line segment `(ax, ay) -> (bx, by)`.
#[inline]
pub fn dist_to_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let vx = bx - ax;
    let vy = by - ay;
    let wx = px - ax;
    let wy = py - ay;
    let len2 = vx * vx + vy * vy;
    let t = if len2 > 1e-7 {
        ((wx * vx + wy * vy) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (px - (ax + t * vx)).hypot(py - (ay + t * vy))
}

fn write_png_chunk(out: &mut Vec<u8>, tag: [u8; 4], payload: &[u8]) {
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    let crc_start = out.len();
    out.extend_from_slice(&tag);
    out.extend_from_slice(payload);
    let crc = crc32_ieee(&out[crc_start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

fn crc32_ieee(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

// ============================================================================
// Exact 24x24 Lucide Vector Primitives & W3C SVG Path Parser
// ============================================================================

enum Shape24 {
    Segment(f32, f32, f32, f32),
    Circle(f32, f32, f32),
    RoundRect(f32, f32, f32, f32, f32),
}

struct IconGeom {
    shapes: Vec<Shape24>,
}

impl IconGeom {
    fn distance(&self, vx: f32, vy: f32) -> f32 {
        let mut best = f32::MAX;
        for s in &self.shapes {
            let d = match *s {
                Shape24::Segment(ax, ay, bx, by) => dist_to_segment(vx, vy, ax, ay, bx, by),
                Shape24::Circle(cx, cy, r) => ((vx - cx).hypot(vy - cy) - r).abs(),
                Shape24::RoundRect(x0, y0, x1, y1, r) => {
                    sd_round_box(vx, vy, x0, y0, x1, y1, r).abs()
                }
            };
            if d < best {
                best = d;
            }
        }
        best
    }

    fn path(&mut self, d: &str) {
        append_svg_path(&mut self.shapes, d);
    }

    fn circle(&mut self, cx: f32, cy: f32, r: f32) {
        self.shapes.push(Shape24::Circle(cx, cy, r));
    }

    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, rx: f32) {
        self.shapes
            .push(Shape24::RoundRect(x, y, x + w, y + h, rx));
    }

    fn line(&mut self, x1: f32, y1: f32, x2: f32, y2: f32) {
        self.shapes.push(Shape24::Segment(x1, y1, x2, y2));
    }
}

/// Builds the exact `gpui-kit-assets-0.12.0` Lucide 24x24 vector geometry for `icon`.
fn icon_geometry(icon: ArgusIcon) -> IconGeom {
    let mut g = IconGeom {
        shapes: Vec::with_capacity(24),
    };
    match icon {
        ArgusIcon::User => {
            g.path("M19 21v-2a4 4 0 0 0-4-4H9a4 4 0 0 0-4 4v2");
            g.circle(12.0, 7.0, 4.0);
        }
        ArgusIcon::Users => {
            g.path("M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2");
            g.path("M16 3.128a4 4 0 0 1 0 7.744");
            g.path("M22 21v-2a4 4 0 0 0-3-3.87");
            g.circle(9.0, 7.0, 4.0);
        }
        ArgusIcon::Monitor => {
            g.rect(2.0, 3.0, 20.0, 14.0, 2.0);
            g.line(8.0, 21.0, 16.0, 21.0);
            g.line(12.0, 17.0, 12.0, 21.0);
        }
        ArgusIcon::Network => {
            g.rect(16.0, 16.0, 6.0, 6.0, 1.0);
            g.rect(2.0, 16.0, 6.0, 6.0, 1.0);
            g.rect(9.0, 2.0, 6.0, 6.0, 1.0);
            g.path("M5 16v-3a1 1 0 0 1 1-1h12a1 1 0 0 1 1 1v3");
            g.path("M12 12V8");
        }
        ArgusIcon::Settings => {
            g.path("M9.671 4.136a2.34 2.34 0 0 1 4.659 0 2.34 2.34 0 0 0 3.319 1.915 2.34 2.34 0 0 1 2.33 4.033 2.34 2.34 0 0 0 0 3.831 2.34 2.34 0 0 1-2.33 4.033 2.34 2.34 0 0 0-3.319 1.915 2.34 2.34 0 0 1-4.659 0 2.34 2.34 0 0 0-3.32-1.915 2.34 2.34 0 0 1-2.33-4.033 2.34 2.34 0 0 0 0-3.831A2.34 2.34 0 0 1 6.35 6.051a2.34 2.34 0 0 0 3.319-1.915");
            g.circle(12.0, 12.0, 3.0);
        }
        ArgusIcon::Sliders => {
            g.path("M10 5H3");
            g.path("M12 19H3");
            g.path("M14 3v4");
            g.path("M16 17v4");
            g.path("M21 12h-9");
            g.path("M21 19h-5");
            g.path("M21 5h-7");
            g.path("M8 10v4");
            g.path("M8 12H3");
        }
        ArgusIcon::Puzzle => {
            g.path("M15.39 4.39a1 1 0 0 0 1.68-.474 2.5 2.5 0 1 1 3.014 3.015 1 1 0 0 0-.474 1.68l1.683 1.682a2.414 2.414 0 0 1 0 3.414L19.61 15.39a1 1 0 0 1-1.68-.474 2.5 2.5 0 1 0-3.014 3.015 1 1 0 0 1 .474 1.68l-1.683 1.682a2.414 2.414 0 0 1-3.414 0L8.61 19.61a1 1 0 0 0-1.68.474 2.5 2.5 0 1 1-3.014-3.015 1 1 0 0 0 .474-1.68l-1.683-1.682a2.414 2.414 0 0 1 0-3.414L4.39 8.61a1 1 0 0 1 1.68.474 2.5 2.5 0 1 0 3.014-3.015 1 1 0 0 1-.474-1.68l1.683-1.682a2.414 2.414 0 0 1 3.414 0z");
        }
        ArgusIcon::Database => {
            g.path("M3 5A9 3 0 1 0 21 5A9 3 0 1 0 3 5");
            g.path("M3 5V19A9 3 0 0 0 21 19V5");
            g.path("M3 12A9 3 0 0 0 21 12");
        }
        ArgusIcon::Bluetooth => {
            g.path("m7 7 10 10-5 5V2l5 5L7 17");
        }
        ArgusIcon::Microchip => {
            g.path("M10 12h4");
            g.path("M10 17h4");
            g.path("M10 7h4");
            g.path("M18 12h2");
            g.path("M18 18h2");
            g.path("M18 6h2");
            g.path("M4 12h2");
            g.path("M4 18h2");
            g.path("M4 6h2");
            g.rect(6.0, 2.0, 12.0, 20.0, 2.0);
        }
        ArgusIcon::Blocks => {
            g.path("M10 22V7a1 1 0 0 0-1-1H4a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-5a1 1 0 0 0-1-1H2");
            g.rect(14.0, 2.0, 8.0, 8.0, 1.0);
        }
        ArgusIcon::Terminal => {
            g.path("M12 19h8");
            g.path("m4 17 6-6-6-6");
        }
        ArgusIcon::SquareTerminal => {
            g.path("m7 11 2-2-2-2");
            g.path("M11 13h4");
            g.rect(3.0, 3.0, 18.0, 18.0, 2.0);
        }
        ArgusIcon::Power => {
            g.path("M12 2v10");
            g.path("M18.4 6.6a9 9 0 1 1-12.77.04");
        }
        ArgusIcon::Lock => {
            g.rect(3.0, 11.0, 18.0, 11.0, 2.0);
            g.path("M7 11V7a5 5 0 0 1 10 0v4");
        }
        ArgusIcon::LogOut => {
            g.path("m16 17 5-5-5-5");
            g.path("M21 12H9");
            g.path("M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4");
        }
        ArgusIcon::Moon => {
            g.path("M20.985 12.486a9 9 0 1 1-9.473-9.472c.405-.022.617.46.402.803a6 6 0 0 0 8.268 8.268c.344-.215.825-.004.803.401");
        }
        ArgusIcon::RotateCw => {
            g.path("M21 12a9 9 0 1 1-9-9c2.52 0 4.93 1 6.74 2.74L21 8");
            g.path("M21 3v5h-5");
        }
        ArgusIcon::Search => {
            g.path("m21 21-4.34-4.34");
            g.circle(11.0, 11.0, 8.0);
        }
        ArgusIcon::Menu => {
            g.path("M4 5h16");
            g.path("M4 12h16");
            g.path("M4 19h16");
        }
        ArgusIcon::ArrowLeft => {
            g.path("m12 19-7-7 7-7");
            g.path("M19 12H5");
        }
        ArgusIcon::ChevronRight => {
            g.path("m9 18 6-6-6-6");
        }
        ArgusIcon::ChevronUp => {
            g.path("m18 15-6-6-6 6");
        }
        ArgusIcon::AppWindow => {
            g.rect(2.0, 4.0, 20.0, 16.0, 2.0);
            g.path("M10 4v4");
            g.path("M2 8h20");
            g.path("M6 4v4");
        }
    }
    g
}

#[derive(Clone, Copy)]
enum SvgTok {
    Cmd(char),
    Num(f32),
}

fn tokenize_svg_path(d: &str) -> Vec<SvgTok> {
    let bytes = d.as_bytes();
    let mut out = Vec::with_capacity(32);
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() || b == b',' {
            i += 1;
            continue;
        }
        if b.is_ascii_alphabetic() {
            out.push(SvgTok::Cmd(b as char));
            i += 1;
            continue;
        }
        // Parse SVG number (`[+-]?(\d+\.?\d*|\.\d+)([eE][+-]?\d+)?`)
        let start = i;
        if b == b'+' || b == b'-' {
            i += 1;
        }
        let mut saw_dot = false;
        while i < bytes.len() {
            let c = bytes[i];
            if c.is_ascii_digit() {
                i += 1;
            } else if c == b'.' && !saw_dot {
                saw_dot = true;
                i += 1;
            } else {
                break;
            }
        }
        if i < bytes.len() && (bytes[i] == b'e' || bytes[i] == b'E') {
            i += 1;
            if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
                i += 1;
            }
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
        }
        if i > start
            && let Ok(v) = d[start..i].parse::<f32>()
        {
            out.push(SvgTok::Num(v));
        } else {
            i += 1;
        }
    }
    out
}

fn append_svg_path(out: &mut Vec<Shape24>, d: &str) {
    let toks = tokenize_svg_path(d);
    let mut idx = 0usize;
    let mut cmd = 'M';
    let mut cx = 0.0f32;
    let mut cy = 0.0f32;
    let mut sx = 0.0f32;
    let mut sy = 0.0f32;

    let next_num = |idx: &mut usize| -> Option<f32> {
        match toks.get(*idx).copied() {
            Some(SvgTok::Num(v)) => {
                *idx += 1;
                Some(v)
            }
            _ => None,
        }
    };

    while idx < toks.len() {
        if let SvgTok::Cmd(c) = toks[idx] {
            cmd = c;
            idx += 1;
        }
        match cmd {
            'M' | 'm' => {
                let (Some(x), Some(y)) = (next_num(&mut idx), next_num(&mut idx)) else {
                    break;
                };
                if cmd == 'm' {
                    cx += x;
                    cy += y;
                } else {
                    cx = x;
                    cy = y;
                }
                sx = cx;
                sy = cy;
                // Subsequent coordinate pairs after M/m are implicit L/l
                cmd = if cmd == 'm' { 'l' } else { 'L' };
            }
            'L' | 'l' => {
                let (Some(x), Some(y)) = (next_num(&mut idx), next_num(&mut idx)) else {
                    break;
                };
                let (nx, ny) = if cmd == 'l' { (cx + x, cy + y) } else { (x, y) };
                out.push(Shape24::Segment(cx, cy, nx, ny));
                cx = nx;
                cy = ny;
            }
            'H' | 'h' => {
                let Some(x) = next_num(&mut idx) else { break };
                let nx = if cmd == 'h' { cx + x } else { x };
                out.push(Shape24::Segment(cx, cy, nx, cy));
                cx = nx;
            }
            'V' | 'v' => {
                let Some(y) = next_num(&mut idx) else { break };
                let ny = if cmd == 'v' { cy + y } else { y };
                out.push(Shape24::Segment(cx, cy, cx, ny));
                cy = ny;
            }
            'C' | 'c' => {
                let (Some(x1), Some(y1), Some(x2), Some(y2), Some(x), Some(y)) = (
                    next_num(&mut idx),
                    next_num(&mut idx),
                    next_num(&mut idx),
                    next_num(&mut idx),
                    next_num(&mut idx),
                    next_num(&mut idx),
                ) else {
                    break;
                };
                let (c1x, c1y, c2x, c2y, nx, ny) = if cmd == 'c' {
                    (cx + x1, cy + y1, cx + x2, cy + y2, cx + x, cy + y)
                } else {
                    (x1, y1, x2, y2, x, y)
                };
                let steps = 12usize;
                let mut px = cx;
                let mut py = cy;
                for k in 1..=steps {
                    let t = k as f32 / steps as f32;
                    let mt = 1.0 - t;
                    let qx = mt * mt * mt * cx
                        + 3.0 * mt * mt * t * c1x
                        + 3.0 * mt * t * t * c2x
                        + t * t * t * nx;
                    let qy = mt * mt * mt * cy
                        + 3.0 * mt * mt * t * c1y
                        + 3.0 * mt * t * t * c2y
                        + t * t * t * ny;
                    out.push(Shape24::Segment(px, py, qx, qy));
                    px = qx;
                    py = qy;
                }
                cx = nx;
                cy = ny;
            }
            'A' | 'a' => {
                // Note: in SVG compact arc syntax (`a2.5 2.5 0 1 1 3.014 3.015`), flag tokens can
                // occasionally be glued (`01` or `11`), though Lucide spaces all flags (`0 1 1`).
                let (Some(rx), Some(ry), Some(rot), Some(fa), Some(fs), Some(x), Some(y)) = (
                    next_num(&mut idx),
                    next_num(&mut idx),
                    next_num(&mut idx),
                    next_num(&mut idx),
                    next_num(&mut idx),
                    next_num(&mut idx),
                    next_num(&mut idx),
                ) else {
                    break;
                };
                let (nx, ny) = if cmd == 'a' { (cx + x, cy + y) } else { (x, y) };
                emit_svg_arc(out, cx, cy, rx, ry, rot, fa > 0.5, fs > 0.5, nx, ny);
                cx = nx;
                cy = ny;
            }
            'Z' | 'z' => {
                if (cx - sx).hypot(cy - sy) > 1e-4 {
                    out.push(Shape24::Segment(cx, cy, sx, sy));
                }
                cx = sx;
                cy = sy;
            }
            _ => break,
        }
    }
}

/// W3C SVG 1.1 Appendix F.6.5 endpoint-to-center elliptical arc conversion.
#[allow(clippy::too_many_arguments)]
fn emit_svg_arc(
    out: &mut Vec<Shape24>,
    x1: f32,
    y1: f32,
    mut rx: f32,
    mut ry: f32,
    x_axis_rotation_deg: f32,
    large_arc: bool,
    sweep: bool,
    x2: f32,
    y2: f32,
) {
    if (x1 - x2).abs() < 1e-5 && (y1 - y2).abs() < 1e-5 {
        return;
    }
    rx = rx.abs();
    ry = ry.abs();
    if rx < 1e-5 || ry < 1e-5 {
        out.push(Shape24::Segment(x1, y1, x2, y2));
        return;
    }

    let phi = x_axis_rotation_deg.to_radians();
    let (sin_phi, cos_phi) = phi.sin_cos();
    let dx2 = 0.5 * (x1 - x2);
    let dy2 = 0.5 * (y1 - y2);
    let x1p = cos_phi * dx2 + sin_phi * dy2;
    let y1p = -sin_phi * dx2 + cos_phi * dy2;

    let lam = (x1p * x1p) / (rx * rx) + (y1p * y1p) / (ry * ry);
    if lam > 1.0 {
        let s = lam.sqrt();
        rx *= s;
        ry *= s;
    }

    let rx2 = rx * rx;
    let ry2 = ry * ry;
    let x1p2 = x1p * x1p;
    let y1p2 = y1p * y1p;
    let num = (rx2 * ry2 - rx2 * y1p2 - ry2 * x1p2).max(0.0);
    let den = (rx2 * y1p2 + ry2 * x1p2).max(1e-9);
    let sign = if large_arc == sweep { -1.0 } else { 1.0 };
    let coef = sign * (num / den).sqrt();
    let cxp = coef * (rx * y1p / ry);
    let cyp = coef * (-ry * x1p / rx);

    let center_x = cos_phi * cxp - sin_phi * cyp + 0.5 * (x1 + x2);
    let center_y = sin_phi * cxp + cos_phi * cyp + 0.5 * (y1 + y2);

    let vec_angle = |ux: f32, uy: f32, vx: f32, vy: f32| -> f32 {
        (ux * vy - uy * vx).atan2(ux * vx + uy * vy)
    };
    let ux = (x1p - cxp) / rx;
    let uy = (y1p - cyp) / ry;
    let vx = (-x1p - cxp) / rx;
    let vy = (-y1p - cyp) / ry;

    let theta1 = vec_angle(1.0, 0.0, ux, uy);
    let mut dtheta = vec_angle(ux, uy, vx, vy);
    if !sweep && dtheta > 0.0 {
        dtheta -= TAU;
    } else if sweep && dtheta < 0.0 {
        dtheta += TAU;
    }

    let steps = ((dtheta.abs() * rx.max(ry) * 3.0).ceil() as usize).clamp(10, 64);
    let mut px = x1;
    let mut py = y1;
    for k in 1..=steps {
        let t = theta1 + dtheta * (k as f32 / steps as f32);
        let (st, ct) = t.sin_cos();
        let qx = center_x + cos_phi * rx * ct - sin_phi * ry * st;
        let qy = center_y + sin_phi * rx * ct + cos_phi * ry * st;
        out.push(Shape24::Segment(px, py, qx, qy));
        px = qx;
        py = qy;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_lucide_icon_rasterizes_non_empty_anti_aliased_stroke() {
        let icons = [
            ArgusIcon::User,
            ArgusIcon::Users,
            ArgusIcon::Monitor,
            ArgusIcon::Network,
            ArgusIcon::Settings,
            ArgusIcon::Sliders,
            ArgusIcon::Puzzle,
            ArgusIcon::Database,
            ArgusIcon::Bluetooth,
            ArgusIcon::Microchip,
            ArgusIcon::Blocks,
            ArgusIcon::Terminal,
            ArgusIcon::SquareTerminal,
            ArgusIcon::Power,
            ArgusIcon::Lock,
            ArgusIcon::LogOut,
            ArgusIcon::Moon,
            ArgusIcon::RotateCw,
            ArgusIcon::Search,
            ArgusIcon::Menu,
            ArgusIcon::ArrowLeft,
            ArgusIcon::ChevronRight,
            ArgusIcon::ChevronUp,
            ArgusIcon::AppWindow,
        ];
        for icon in icons {
            let mut canvas = DibCanvas::new(28, 28).expect("28x28 dib");
            canvas.clear(0x202020, 255);
            canvas.draw_lucide_icon(icon, 2.0, 2.0, 24.0, 0xF1F2F6, 1.0);
            let lit = canvas
                .pixels()
                .chunks_exact(4)
                .filter(|px| px[0] > 0x40 || px[1] > 0x40 || px[2] > 0x40)
                .count();
            assert!(lit >= 30, "icon {icon:?} produced too few lit pixels ({lit})");
        }
    }

    #[test]
    fn png_encoder_emits_valid_deterministic_rgba_png() {
        let mut c = DibCanvas::new(32, 24).expect("32x24 dib");
        c.clear(0x202020, 255);
        c.fill_round_rect_sdf(
            RECT {
                left: 2,
                top: 2,
                right: 30,
                bottom: 22,
            },
            6.0,
            0x282930,
            1.0,
            Some((0x3C3D42, 1.0)),
            None,
        );
        let png1 = c.encode_png(None);
        let png2 = c.encode_png(None);
        assert_eq!(png1, png2, "PNG export must be 100% deterministic");
        assert!(png1.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(png1.len() > 64);
    }
}
