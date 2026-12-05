//! World clock face, adapted from the 64x64 "Clockwise" clockface cw-cf-0x03.
//!
//! The marker stands for the timezone the sign is set to, with the map anchored to put that
//! longitude under it, and the night side dimmed from where the sun actually is. The original could
//! only show 64 px of a 120 px map; on a wide panel it continues and wraps. Matches the ESP32 face.

use crate::core::matrix::IDrawingSurface;
use crate::engines::clocks::cwassets::worldmap::WORLD_MAP;
use crate::engines::clocks::cwscene;
use crate::engines::renderers::base_renderer::ArcadeFont;
use crate::engines::renderers::BaseRenderer;
use chrono::{Local, Timelike, Utc};

const MAP_W: i32 = 120;
const MAP_H: i32 = 56;
const TZ_SIZE: i32 = 5; // pixels per hour of longitude, as in the original
const HOME_COLUMN: i32 = 32; // the marker's column inside the 64 px scene
const REFERENCE_OFFSET: f32 = -3.0; // the source face pinned this longitude under the marker
const MAP_MASK: u16 = 0xF81F;
const MARKER: u16 = 0xF000;

pub struct WorldMapClock;

impl WorldMapClock {
    pub fn new() -> Self {
        Self
    }

    fn column_for_offset(offset_hours: f32) -> i32 {
        let c = HOME_COLUMN + ((offset_hours - REFERENCE_OFFSET) * TZ_SIZE as f32).round() as i32;
        c.rem_euclid(MAP_W)
    }

    pub fn render(
        &mut self,
        matrix: &mut dyn IDrawingSurface,
        hours: u32,
        minutes: u32,
        font: &ArcadeFont<'_>,
        scale: u32,
    ) {
        let w = matrix.width() as i32;
        let h = matrix.height() as i32;
        let is_4x3 =
            crate::core::types::DisplayGeometry::is_landscape_4x3_family(w as u32, h as u32);

        // Offset of the configured timezone, taken from the running clock.
        let local = Local::now();
        let utc_offset = local.offset().local_minus_utc() as f32 / 3600.0;
        let offset = (Self::column_for_offset(utc_offset) - HOME_COLUMN).rem_euclid(MAP_W);

        // Where the sun is: the longitude whose local time is noon.
        let utc = Utc::now();
        let utc_hours = utc.hour() as f32 + utc.minute() as f32 / 60.0;
        let sun_col = Self::column_for_offset(12.0 - utc_hours);

        if is_4x3 && h >= 72 {
            let up = (h / 88).max(1);
            let map_draw_h = MAP_H * up;
            let hdr_h = ((h - map_draw_h) * 32 / 100).max(6);
            let map_top = hdr_h;
            let ox = (w - 64 * up) / 2;

            // Subtle deep-ocean header & footer telemetry bands
            matrix.fill_rect(0, 0, w, h, 4, 12, 28);
            matrix.fill_rect(0, hdr_h - 1, w, 1, 28, 70, 110);
            if map_top + map_draw_h < h {
                matrix.fill_rect(0, map_top + map_draw_h, w, 1, 28, 70, 110);
            }

            for py in 0..map_draw_h {
                let draw_y = map_top + py;
                if draw_y >= h {
                    break;
                }
                let sy = (py / up).clamp(0, MAP_H - 1);
                for px in 0..w {
                    let scene_x = (px - ox).div_euclid(up);
                    let col = (offset + scene_x).rem_euclid(MAP_W);
                    let mut c = WORLD_MAP[(sy * MAP_W + col) as usize];
                    if c == MAP_MASK {
                        continue;
                    }
                    let mut away = (col - sun_col).abs();
                    if away > MAP_W / 2 {
                        away = MAP_W - away;
                    }
                    if away > 6 * TZ_SIZE {
                        let r = (c >> 11) & 0x1F;
                        let g = (c >> 5) & 0x3F;
                        let b = c & 0x1F;
                        c = ((r / 3) << 11) | ((g / 3) << 5) | (b / 3);
                    }
                    cwscene::put(matrix, px, draw_y, c);
                }
            }

            let marker_x = ox + HOME_COLUMN * up;
            for mw_dx in 0..up {
                for y in map_top..(map_top + map_draw_h).min(h) {
                    cwscene::put(matrix, marker_x + mw_dx, y, MARKER);
                }
            }

            let text = format!("{:02}:{:02}", hours, minutes);
            let ftr_top = (map_top + map_draw_h + 1).min(h - 8);
            let ftr_h = (h - ftr_top).max(8);
            let mut t_scale = (scale.max(1) * up as u32) as f32;
            let (_, mut tw, mut th) = font.get_pixel_map(&text, t_scale);
            while t_scale > 1.0 && (tw > w - 6 || th > ftr_h - 2) {
                t_scale -= 1.0;
                let (_, nw, nh) = font.get_pixel_map(&text, t_scale);
                tw = nw;
                th = nh;
            }
            BaseRenderer::draw_text_at(
                matrix,
                &text,
                font,
                t_scale,
                ((w - tw) / 2).max(1),
                ftr_top + ((ftr_h - th) / 2).max(0),
                (255, 255, 255),
                (0, 0, 0),
            );
            return;
        }

        let d = cwscene::divisor(h);
        let ox = cwscene::origin_x(w, h);
        let oy = cwscene::origin_y(h);

        for py in 0..(MAP_H / d) {
            let sy = py * d;
            for px in 0..w {
                let scene_x = (px - ox) * d;
                let col = (offset + scene_x).rem_euclid(MAP_W);
                let mut c = WORLD_MAP[(sy * MAP_W + col) as usize];
                if c == MAP_MASK {
                    continue;
                }
                let mut away = (col - sun_col).abs();
                if away > MAP_W / 2 {
                    away = MAP_W - away;
                }
                if away > 6 * TZ_SIZE {
                    // night side: the same picture, dimmed
                    let r = (c >> 11) & 0x1F;
                    let g = (c >> 5) & 0x3F;
                    let b = c & 0x1F;
                    c = ((r / 3) << 11) | ((g / 3) << 5) | (b / 3);
                }
                cwscene::put(matrix, px, oy + py, c);
            }
        }

        let marker_x = cwscene::map_x(HOME_COLUMN, w, h);
        for y in 0..(64 / d) {
            cwscene::put(matrix, marker_x, oy + y, MARKER);
        }

        let text = format!("{}:{:02}", hours, minutes);
        let (tx, ty) = if h < 64 {
            let (_, _, th) = font.get_pixel_map(&text, 1.0);
            (4, (h - th - 1).max(0))
        } else {
            (cwscene::map_x(1, w, h), cwscene::map_y(58, h))
        };
        let eff_scale = if h < 64 { 1.0 } else { scale.max(1) as f32 };
        BaseRenderer::draw_text_at(
            matrix,
            &text,
            font,
            eff_scale,
            tx,
            ty,
            (255, 255, 255),
            (0, 0, 0),
        );
    }
}

impl Default for WorldMapClock {
    fn default() -> Self {
        Self::new()
    }
}
