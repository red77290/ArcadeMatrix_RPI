//! Time in words, adapted from the 64x64 "Clockwise" clockface cw-cf-0x02.
//!
//! The hour on one line and the minutes under it, a rule beneath, then the date. Wording and date
//! order come from the localisation layer, so the face follows the language the sign is set to.
//! Laid out for a wide panel; smaller ones get the notice. Matches the ESP32 face.

use crate::core::matrix::IDrawingSurface;
use crate::engines::renderers::base_renderer::ArcadeFont;
use crate::engines::renderers::BaseRenderer;
use chrono::{Datelike, Local};

const ACCENT: (u8, u8, u8) = (72, 176, 200);

pub struct WordsClock;

impl WordsClock {
    pub fn new() -> Self {
        Self
    }

    pub fn render(
        &mut self,
        matrix: &mut dyn IDrawingSurface,
        hours: u32,
        minutes: u32,
        font: &ArcadeFont<'_>,
        scale: u32,
        lang: &str,
    ) {
        let w = matrix.width() as i32;
        let h = matrix.height() as i32;
        let is_4x3 =
            crate::core::types::DisplayGeometry::is_landscape_4x3_family(w as u32, h as u32)
                && w >= 96
                && h >= 72;
        if (w < 192 || h < 32) && !is_4x3 {
            super::wide_only_notice(matrix, font, scale);
            return;
        }
        matrix.clear();

        let (hour_words, minute_words) = spoken_time(hours, minutes, lang);
        let now = Local::now();
        let date = date_line(
            now.weekday().num_days_from_sunday() as usize,
            now.month0() as usize,
            now.day() as i32,
            lang,
        );

        if h < 64 {
            let full_words = if minute_words.is_empty() {
                hour_words
            } else {
                format!("{} {}", hour_words, minute_words)
            };
            centre(
                matrix,
                &full_words,
                font,
                1.0,
                h * 26 / 100,
                (255, 255, 255),
                w,
                false,
            );
            let rule_w = w * 3 / 4;
            let rule_y = h / 2;
            for x in ((w - rule_w) / 2)..((w - rule_w) / 2 + rule_w) {
                matrix.set_pixel(x, rule_y, ACCENT.0, ACCENT.1, ACCENT.2);
            }
            centre(matrix, &date, font, 1.0, h * 77 / 100, ACCENT, w, false);
            return;
        }

        let s = if is_4x3 {
            (scale.max(1) * (h as u32 / 96).max(1)) as f32
        } else {
            scale.max(1) as f32
        };

        centre(
            matrix,
            &hour_words,
            font,
            s,
            h * 22 / 100,
            ACCENT,
            w,
            is_4x3,
        );
        centre(
            matrix,
            &minute_words,
            font,
            s,
            h * 45 / 100,
            (255, 255, 255),
            w,
            is_4x3,
        );

        let rule_w = w * 3 / 4;
        let rule_y = h * 63 / 100;
        for x in ((w - rule_w) / 2)..((w - rule_w) / 2 + rule_w) {
            matrix.set_pixel(x, rule_y, 255, 255, 255);
        }

        centre(matrix, &date, font, s, h * 80 / 100, ACCENT, w, is_4x3);
    }
}

#[allow(clippy::too_many_arguments)]
fn centre(
    matrix: &mut dyn IDrawingSurface,
    text: &str,
    font: &ArcadeFont<'_>,
    mut scale: f32,
    centre_y: i32,
    color: (u8, u8, u8),
    panel_w: i32,
    autofit: bool,
) {
    if text.is_empty() {
        return;
    }
    let (_, mut tw, mut th) = font.get_pixel_map(text, scale);
    while autofit && scale > 1.0 && tw > panel_w - 4 {
        scale -= 1.0;
        let (_, nw, nh) = font.get_pixel_map(text, scale);
        tw = nw;
        th = nh;
    }
    BaseRenderer::draw_text_at(
        matrix,
        text,
        font,
        scale,
        (panel_w - tw) / 2,
        centre_y - th / 2,
        color,
        (0, 0, 0),
    );
}

pub use crate::core::i18n::{date_line, spoken_time};

impl Default for WordsClock {
    fn default() -> Self {
        Self::new()
    }
}
