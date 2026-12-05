//! Handheld-index face, adapted from the 64x64 "Clockwise" clockface cw-cf-0x06.
//!
//! The device sits in the middle of the panel with its edge columns carried to the sides. Inside
//! that square it behaves as the original: the time, a weekday marker, the seconds bar filling
//! across the minute, the blinking lamp and a creature that changes every minute.
//!
//! Laid out for a wide panel; on a small one it says so rather than overlapping itself, which is
//! what the ESP32 face does too.

use crate::core::matrix::IDrawingSurface;
use crate::engines::clocks::cwassets::pokedex::{
    POKEDEX_BG, POKEMON1, POKEMON2, POKEMON3, POKEMON4, POKEMON5, POKEMON6, POKEMON7,
};
use crate::engines::clocks::cwscene;
use crate::engines::renderers::base_renderer::ArcadeFont;
use crate::engines::renderers::BaseRenderer;
use chrono::{Datelike, Local};

const LIGHT_GREEN: u16 = 0x754d;
const DARK_GREEN: u16 = 0x0264;
const DARK_BLUE: u16 = 0x016D;
const LIGHT_BLUE: u16 = 0x24fe;

pub struct PokedexClock {
    sprite: usize,
    last_minute: u32,
}

impl PokedexClock {
    pub fn new() -> Self {
        Self {
            sprite: 0,
            last_minute: 99,
        }
    }

    pub fn render(
        &mut self,
        matrix: &mut dyn IDrawingSurface,
        hours: u32,
        minutes: u32,
        seconds: u32,
        font: &ArcadeFont<'_>,
        scale: u32,
    ) {
        let w = matrix.width() as i32;
        let h = matrix.height() as i32;
        let is_4x3 =
            crate::core::types::DisplayGeometry::is_landscape_4x3_family(w as u32, h as u32);
        let valid_tall = w >= 64 && h >= 64 && (h > w || w >= 192 || is_4x3);
        let valid_ribbon = w >= 192 && h >= 32 && h < 64;
        if !valid_tall && !valid_ribbon {
            super::wide_only_notice(matrix, font, scale);
            return;
        }

        if minutes != self.last_minute {
            self.last_minute = minutes;
            self.sprite = (self.sprite + 1) % 7;
        }

        let creatures: [&[u16]; 7] = [
            &POKEMON1, &POKEMON2, &POKEMON3, &POKEMON4, &POKEMON5, &POKEMON6, &POKEMON7,
        ];

        if valid_ribbon {
            // Widescreen Pokédex ribbon (e.g. 192x32): crimson chassis, blinking sensor lens,
            // un-shrunk 16x16 creature screen, central HH:MM digital readout, and weekday/seconds telemetry.
            matrix.fill_rect(0, 0, w, h, 180, 24, 36);
            matrix.fill_rect(0, 0, w, 2, 225, 60, 72);
            matrix.fill_rect(0, h - 2, w, 2, 110, 10, 18);

            // Blinking blue sensor lens + R/Y/G indicator LEDs on left
            let lamp_on = seconds % 2 == 0;
            let (lr, lg, lb) = if lamp_on {
                (40, 235, 255)
            } else {
                (16, 110, 180)
            };
            matrix.fill_rect(6, 5, 8, 8, 230, 235, 245);
            matrix.fill_rect(7, 6, 6, 6, lr, lg, lb);
            matrix.set_pixel(8, 7, 255, 255, 255);
            matrix.fill_rect(6, 17, 2, 2, 255, 60, 60);
            matrix.fill_rect(10, 17, 2, 2, 255, 215, 0);
            matrix.fill_rect(14, 17, 2, 2, 50, 220, 90);

            // Native 16x16 Pokémon display bezel
            let scr_x = 22;
            let scr_y = (h - 22) / 2;
            matrix.fill_rect(scr_x, scr_y, 24, 22, 210, 215, 220);
            matrix.fill_rect(scr_x + 2, scr_y + 2, 20, 18, 18, 38, 32);
            let spr = creatures[self.sprite];
            for row in 0..16i32 {
                for col in 0..16i32 {
                    let c = spr[(row * 16 + col) as usize];
                    if c != 0x0000 {
                        cwscene::put(matrix, scr_x + 4 + col, scr_y + 3 + row, c);
                    }
                }
            }

            // Central dark telemetry screen for HH:MM
            let mid_x = 52;
            let mid_w = w - 52 - 48;
            matrix.fill_rect(mid_x, 4, mid_w, h - 8, 14, 26, 36);
            matrix.draw_rect(mid_x, 4, mid_w, h - 8, 70, 140, 165);
            let time_txt = format!("{:02}:{:02}", hours, minutes);
            let mut t_scale = 2.0f32;
            let (_, mut tw, mut th) = font.get_pixel_map(&time_txt, t_scale);
            if tw > mid_w - 6 || th > h - 10 {
                t_scale = 1.0;
                let (_, w1, h1) = font.get_pixel_map(&time_txt, t_scale);
                tw = w1;
                th = h1;
            }
            BaseRenderer::draw_text_at(
                matrix,
                &time_txt,
                font,
                t_scale,
                mid_x + (mid_w - tw) / 2,
                (h - th) / 2,
                (150, 255, 210),
                (0, 0, 0),
            );

            // Right telemetry module: 7-day grid + animated seconds bar
            let rx = w - 42;
            matrix.fill_rect(rx, 4, 36, 12, 12, 28, 48);
            let wd = Local::now().weekday().num_days_from_sunday() as i32;
            for d_idx in 0..7i32 {
                let col_x = rx + 2 + (d_idx % 4) * 8;
                let row_y = 6 + (d_idx / 4) * 5;
                let c = if d_idx == wd { 0x07FF } else { DARK_BLUE };
                fill(matrix, col_x, row_y, 6, 3, c);
            }

            matrix.fill_rect(rx, 19, 36, 8, 10, 32, 22);
            let bar_len = if seconds == 0 {
                32
            } else {
                ((32 * seconds as i32) / 59).clamp(1, 32)
            };
            fill(
                matrix,
                rx + 2,
                21,
                bar_len,
                4,
                if seconds == 0 {
                    LIGHT_GREEN
                } else {
                    DARK_GREEN
                },
            );
            return;
        }

        let d = cwscene::divisor(h);
        cwscene::draw_background(matrix, &POKEDEX_BG, w, h);
        if (w > 64 || h > 64) && !(w == 256 && h == 64) {
            let ox = cwscene::origin_x(w, h);
            let oy = cwscene::origin_y(h);
            let scene_w = cwscene::scaled_size(h);
            if oy > 1 && is_4x3 {
                matrix.fill_rect(0, 0, w, oy, 180, 24, 36);
                matrix.fill_rect(0, 0, w, 2, 225, 60, 72);
                matrix.fill_rect(0, oy - 1, w, 1, 110, 10, 18);
                let by = oy + scene_w;
                let bh = h - by;
                if bh > 0 {
                    matrix.fill_rect(0, by, w, bh, 180, 24, 36);
                    matrix.fill_rect(0, by, w, 1, 225, 60, 72);
                    matrix.fill_rect(0, h - 2, w, 2, 110, 10, 18);
                }
            }
            for &(wx, ww) in &[(0, ox), (ox + scene_w, w - (ox + scene_w))] {
                if ww <= 2 {
                    continue;
                }
                matrix.fill_rect(wx, 0, ww, h, 180, 24, 36);
                matrix.fill_rect(wx, 0, ww, 2, 225, 60, 72);
                matrix.fill_rect(wx, h - 2, w.min(ww), 2, 110, 10, 18);
                matrix.fill_rect(wx, 2, 1, h - 4, 120, 14, 22);
                matrix.fill_rect(wx + ww - 1, 2, 1, h - 4, 120, 14, 22);
                if ww >= 20 && h >= 24 {
                    let cx = wx + ww / 2;
                    let cy = h / 2;
                    let r = (7 * (h / 96).max(1)).min(ww / 2 - 2);
                    for dy in -r..=r {
                        for dx in -r..=r {
                            let d2 = dx * dx + dy * dy;
                            if d2 <= r * r {
                                let (pr, pg, pb) = if d2 >= (r - 1) * (r - 1) {
                                    (25, 25, 32)
                                } else if d2 <= 4 {
                                    (245, 250, 255)
                                } else if d2 <= 9 || dy.abs() <= 1 {
                                    (30, 30, 38)
                                } else if dy < 0 {
                                    (240, 42, 48)
                                } else {
                                    (235, 240, 248)
                                };
                                matrix.set_pixel(cx + dx, cy + dy, pr, pg, pb);
                            }
                        }
                    }
                }
            }
        }
        cwscene::draw_sprite(matrix, creatures[self.sprite], 16, 16, 8, 21, w, h, 0x0000);

        BaseRenderer::draw_text_at(
            matrix,
            &format!("{}", hours),
            font,
            scale.max(1) as f32,
            cwscene::map_x(35, w, h),
            cwscene::map_y(18, h),
            (255, 255, 255),
            (0, 0, 0),
        );
        BaseRenderer::draw_text_at(
            matrix,
            &format!("{:02}", minutes),
            font,
            scale.max(1) as f32,
            cwscene::map_x(46, w, h),
            cwscene::map_y(26, h),
            (255, 255, 255),
            (0, 0, 0),
        );

        // Weekday marker, two rows of four as in the original.
        let wd = Local::now().weekday().num_days_from_sunday() as i32;
        let x = 36 + (if wd > 3 { wd - 4 } else { wd }) * 6;
        let y = 35 + if wd > 3 { 5 } else { 0 };
        fill(
            matrix,
            cwscene::map_x(x, w, h),
            cwscene::map_y(y, h),
            5 / d.max(1),
            4 / d.max(1),
            DARK_BLUE,
        );

        // Seconds bar across the minute.
        if seconds == 0 {
            fill(
                matrix,
                cwscene::map_x(9, w, h),
                cwscene::map_y(53, h),
                11 / d,
                (5 / d).max(1),
                LIGHT_GREEN,
            );
        } else {
            let len = ((10 * seconds as i32) / 59) + 1;
            fill(
                matrix,
                cwscene::map_x(9, w, h),
                cwscene::map_y(53, h),
                (len / d).max(1),
                (5 / d).max(1),
                DARK_GREEN,
            );
        }

        // Blinking lamp.
        let lamp = if seconds % 2 == 0 { 0x07FF } else { LIGHT_BLUE };
        fill(
            matrix,
            cwscene::map_x(5, w, h),
            cwscene::map_y(4, h),
            2,
            (4 / d).max(1),
            lamp,
        );
        fill(
            matrix,
            cwscene::map_x(4, w, h),
            cwscene::map_y(5, h),
            (4 / d).max(1),
            2,
            lamp,
        );
    }
}

fn fill(matrix: &mut dyn IDrawingSurface, x: i32, y: i32, w: i32, h: i32, c: u16) {
    for yy in y..(y + h) {
        for xx in x..(x + w) {
            cwscene::put(matrix, xx, yy, c);
        }
    }
}

impl Default for PokedexClock {
    fn default() -> Self {
        Self::new()
    }
}
