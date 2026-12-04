use crate::core::matrix::IDrawingSurface;
use crate::engines::renderers::base_renderer::ArcadeFont;

pub struct BinaryClock;

impl BinaryClock {
    pub fn new() -> Self {
        Self
    }

    pub fn render(
        &self,
        matrix: &mut dyn IDrawingSurface,
        hours: u32,
        minutes: u32,
        seconds: u32,
        _font: &ArcadeFont<'_>,
        _scale: u32,
    ) {
        let w = matrix.width() as i32;
        let h = matrix.height() as i32;

        // 6 columns: H1 H2 M1 M2 S1 S2
        let digits = [
            hours / 10,
            hours % 10,
            minutes / 10,
            minutes % 10,
            seconds / 10,
            seconds % 10,
        ];
        // Max representable bits per column (BCD: tens are 0-2, units are 0-9)
        let max_bits: [u32; 6] = [2, 4, 3, 4, 3, 4];

        // Colors per group: Hours = color1 (cyan), Minutes = color2 (magenta), Seconds = white
        let colors: [(u8, u8, u8); 3] = [(0, 220, 255), (255, 0, 180), (200, 200, 200)];
        let dim_color: (u8, u8, u8) = (25, 25, 25);

        let is_base_4x1 = (w == 128 && h == 32) || (w == 256 && h == 64);

        if is_base_4x1 {
            let dot_r = ((w / 20).max(2)).min(h / 12) as i32;
            let spacing_x = w / 8;
            let spacing_y = h / 6;

            let mut start_x = (w - 5 * spacing_x) / 2;
            let start_y = h - h / 6;

            for (col, &val) in digits.iter().enumerate() {
                if col == 2 || col == 4 {
                    start_x += spacing_x / 2;
                }
                let x = start_x + col as i32 * spacing_x;
                let color_idx = col / 2; // 0=H, 1=M, 2=S
                let fg = colors[color_idx];

                for bit in 0..max_bits[col] {
                    let y = start_y - bit as i32 * spacing_y;
                    let is_on = (val >> bit) & 1 == 1;

                    if is_on {
                        for dy in -dot_r..=dot_r {
                            for dx in -dot_r..=dot_r {
                                if dx * dx + dy * dy <= dot_r * dot_r {
                                    matrix.set_pixel(x + dx, y + dy, fg.0, fg.1, fg.2);
                                }
                            }
                        }
                    } else {
                        for dy in -dot_r..=dot_r {
                            for dx in -dot_r..=dot_r {
                                let dist_sq = dx * dx + dy * dy;
                                if dist_sq <= dot_r * dot_r && dist_sq >= (dot_r - 1) * (dot_r - 1)
                                {
                                    matrix.set_pixel(
                                        x + dx,
                                        y + dy,
                                        dim_color.0,
                                        dim_color.1,
                                        dim_color.2,
                                    );
                                }
                            }
                        }
                    }
                }
            }
            return;
        }

        // Custom aspect ratios (e.g. 192x32, 256x32, 192x64, 384x64, 64x32, 128x64, TATE):
        // Bound horizontal column pitch proportionally to height so ultra-wide ribbons stay cohesive,
        // and account for both inter-pair gaps (`2 * pair_gap`) when centering on `w`.
        let dot_r = ((w / 24).max(2)).min((h / 11).max(1));
        let spacing_x = (w / 8).min((h * 5) / 8).max(dot_r * 2 + 2);
        let pair_gap = (spacing_x / 2).max(2);
        let spacing_y = (h / 5).min(dot_r * 3 + 2).max(dot_r * 2 + 1);

        let total_span_x = 5 * spacing_x + 2 * pair_gap;
        let base_x = (w - total_span_x) / 2;
        let total_span_y = 3 * spacing_y;
        let start_y = (h + total_span_y) / 2 - if w >= 160 && h >= 28 { 1 } else { 0 };

        let mut col_xs = [0i32; 6];
        let mut extra_x = 0;
        for (col, slot) in col_xs.iter_mut().enumerate() {
            if col == 2 || col == 4 {
                extra_x += pair_gap;
            }
            *slot = base_x + col as i32 * spacing_x + extra_x;
        }

        for (col, &val) in digits.iter().enumerate() {
            let x = col_xs[col];
            let color_idx = col / 2;
            let fg = colors[color_idx];

            for bit in 0..max_bits[col] {
                let y = start_y - bit as i32 * spacing_y;
                let is_on = (val >> bit) & 1 == 1;

                if is_on {
                    for dy in -dot_r..=dot_r {
                        for dx in -dot_r..=dot_r {
                            if dx * dx + dy * dy <= dot_r * dot_r {
                                matrix.set_pixel(x + dx, y + dy, fg.0, fg.1, fg.2);
                            }
                        }
                    }
                } else {
                    for dy in -dot_r..=dot_r {
                        for dx in -dot_r..=dot_r {
                            let dist_sq = dx * dx + dy * dy;
                            if dist_sq <= dot_r * dot_r && dist_sq >= (dot_r - 1) * (dot_r - 1) {
                                matrix.set_pixel(
                                    x + dx,
                                    y + dy,
                                    dim_color.0,
                                    dim_color.1,
                                    dim_color.2,
                                );
                            }
                        }
                    }
                }
            }
        }

        // On ultra-wide custom ribbons (e.g. 192x32, 256x32, 192x64+), frame HH : MM : SS groups
        // with subtle pair underline bars and blinking colon separators.
        if w >= 160 && h >= 28 {
            let bar_y = (start_y + dot_r + 3).min(h - 2);
            for grp in 0..3 {
                let c = colors[grp];
                let x0 = col_xs[grp * 2] - dot_r;
                let x1 = col_xs[grp * 2 + 1] + dot_r;
                for px in x0..=x1 {
                    matrix.set_pixel(px, bar_y, c.0 / 3, c.1 / 3, c.2 / 3);
                }
            }
            if seconds % 2 == 0 {
                let sep_y1 = start_y - spacing_y;
                let sep_y2 = start_y - 2 * spacing_y;
                for &sep_x in &[(col_xs[1] + col_xs[2]) / 2, (col_xs[3] + col_xs[4]) / 2] {
                    matrix.set_pixel(sep_x, sep_y1, 90, 90, 110);
                    matrix.set_pixel(sep_x, sep_y2, 90, 90, 110);
                }
            }
        }
    }
}
