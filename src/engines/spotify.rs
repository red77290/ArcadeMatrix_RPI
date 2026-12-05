use crate::api::spotify::{SpotifyClient, SpotifyNowPlaying};
use crate::core::build_info::VERSION;
use crate::core::engine_contract::{
    Capabilities, ConfigField, ConfigSchema, ConfigType, Engine, EngineConfig, EngineContext,
    EngineDescriptor, EngineError, EngineMetadata, Requirements, ValidationPolicy,
};
use crate::core::matrix::IDrawingSurface;
use crate::core::registry::ENGINES;
use crate::engines::renderers::base_renderer::ArcadeFont;
use crate::engines::renderers::BaseRenderer;
use image::{imageops, Rgb, RgbImage};
use linkme::distributed_slice;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::thread;
use std::time::{Duration, Instant};

pub struct SpotifyEngine {
    base_renderer: BaseRenderer,
    client_id: String,
    client_secret: String,
    refresh_token: String,
    credentials: Arc<RwLock<(String, String, String)>>,
    show_album_art: bool,
    show_progress: bool,
    show_volume: bool,
    show_visualizer: bool,

    // Live state shared with background poll thread
    now_playing: Arc<Mutex<SpotifyNowPlaying>>,
    shared_cover: Arc<Mutex<Option<RgbImage>>>,
    target_art_size: Arc<AtomicU32>,
    worker_stop: Option<Arc<AtomicBool>>,
    cached_cover: Option<RgbImage>,

    // Animation & marquee timers
    anim_frame: u32,
    marquee_offset: i32,
    last_marquee_tick: Instant,
    last_anim_tick: Instant,
}

impl SpotifyEngine {
    pub fn new() -> Self {
        Self {
            base_renderer: BaseRenderer::new(),
            client_id: String::new(),
            client_secret: String::new(),
            refresh_token: String::new(),
            credentials: Arc::new(RwLock::new((String::new(), String::new(), String::new()))),
            show_album_art: true,
            show_progress: true,
            show_volume: true,
            show_visualizer: true,
            now_playing: Arc::new(Mutex::new(SpotifyNowPlaying::default())),
            shared_cover: Arc::new(Mutex::new(None)),
            target_art_size: Arc::new(AtomicU32::new(52)),
            worker_stop: None,
            cached_cover: None,
            anim_frame: 0,
            marquee_offset: 0,
            last_marquee_tick: Instant::now(),
            last_anim_tick: Instant::now(),
        }
    }

    fn apply_config(&mut self, config: &dyn EngineConfig) {
        self.client_id = config.get_string("client_id", "");
        self.client_secret = config.get_string("client_secret", "");
        self.refresh_token = config.get_string("refresh_token", "");
        if let Ok(mut creds) = self.credentials.write() {
            *creds = (
                self.client_id.clone(),
                self.client_secret.clone(),
                self.refresh_token.clone(),
            );
        }
        self.show_album_art = config.get_bool("show_album_art", true);
        self.show_progress = config.get_bool("show_progress", true);
        self.show_volume = config.get_bool("show_volume", true);
        self.show_visualizer = config.get_bool("show_visualizer", true);
    }

    fn stop_background_worker(&mut self) {
        if let Some(stop_token) = self.worker_stop.take() {
            stop_token.store(true, Ordering::SeqCst);
        }
    }

    fn start_background_worker(&mut self) {
        self.stop_background_worker();

        let stop_token = Arc::new(AtomicBool::new(false));
        self.worker_stop = Some(Arc::clone(&stop_token));

        let status_arc = Arc::clone(&self.now_playing);
        let cover_arc = Arc::clone(&self.shared_cover);
        let target_size_arc = Arc::clone(&self.target_art_size);
        let creds_arc = Arc::clone(&self.credentials);
        let cid = self.client_id.clone();
        let sec = self.client_secret.clone();
        let ref_tok = self.refresh_token.clone();

        thread::spawn(move || {
            let mut client = SpotifyClient::new(&cid, &sec, &ref_tok);
            let mut last_attempted_url = String::new();
            let mut last_resized_dim = 0u32;
            let mut raw_cover: Option<RgbImage> = None;
            let http_client = crate::core::memory::fast_http_client();

            while !stop_token.load(Ordering::SeqCst) {
                if let Ok(creds) = creds_arc.read() {
                    client.update_credentials(&creds.0, &creds.1, &creds.2);
                }

                let mut current_img_url = None;
                if let Ok(st) = client.get_currently_playing() {
                    current_img_url = st.image_url.clone();
                    if let Ok(mut guard) = status_arc.lock() {
                        *guard = st;
                    }
                } else if let Ok(guard) = status_arc.lock() {
                    current_img_url = guard.image_url.clone();
                }

                if stop_token.load(Ordering::SeqCst) {
                    break;
                }

                let target_size = target_size_arc.load(Ordering::Relaxed).max(16);
                match current_img_url {
                    Some(ref u) if !u.is_empty() => {
                        if *u != last_attempted_url {
                            last_attempted_url = u.clone();
                            raw_cover = None;
                            if let Ok(resp) = http_client.get(u).send() {
                                if resp.status().is_success() {
                                    if let Ok(bytes) = resp.bytes() {
                                        if let Ok(img) = image::load_from_memory(&bytes) {
                                            raw_cover = Some(img.to_rgb8());
                                        }
                                    }
                                }
                            }
                            if let Some(ref rgb) = raw_cover {
                                let resized = imageops::resize(
                                    rgb,
                                    target_size,
                                    target_size,
                                    imageops::FilterType::Triangle,
                                );
                                last_resized_dim = target_size;
                                if let Ok(mut guard) = cover_arc.lock() {
                                    *guard = Some(resized);
                                }
                            } else if let Ok(mut guard) = cover_arc.lock() {
                                *guard = None;
                            }
                        } else if target_size != last_resized_dim {
                            if let Some(ref rgb) = raw_cover {
                                let resized = imageops::resize(
                                    rgb,
                                    target_size,
                                    target_size,
                                    imageops::FilterType::Triangle,
                                );
                                last_resized_dim = target_size;
                                if let Ok(mut guard) = cover_arc.lock() {
                                    *guard = Some(resized);
                                }
                            }
                        }
                    }
                    _ => {
                        if !last_attempted_url.is_empty() {
                            last_attempted_url.clear();
                            raw_cover = None;
                            if let Ok(mut guard) = cover_arc.lock() {
                                *guard = None;
                            }
                        }
                    }
                }

                for _ in 0..15 {
                    if stop_token.load(Ordering::SeqCst) {
                        break;
                    }
                    thread::sleep(Duration::from_millis(100));
                }
            }
        });
    }
}

impl Engine for SpotifyEngine {
    fn initialize(
        &mut self,
        _ctx: &mut EngineContext,
        config: &dyn EngineConfig,
    ) -> Result<(), EngineError> {
        self.apply_config(config);
        Ok(())
    }

    fn activate(&mut self) {
        self.start_background_worker();
    }

    fn update(&mut self, ctx: &mut EngineContext) {
        let is_playing = if let Ok(guard) = self.now_playing.lock() {
            guard.is_playing
        } else {
            false
        };

        if self.show_album_art {
            let sw = ctx.surface.width();
            let sh = ctx.surface.height();
            let target_size =
                if crate::core::types::DisplayGeometry::is_landscape_4x3_family(sw, sh) {
                    ((sh * 58) / 100).clamp(28, (sw * 44) / 100)
                } else if sh >= 64 {
                    52
                } else {
                    24
                };
            self.target_art_size.store(target_size, Ordering::Relaxed);
            if let Ok(guard) = self.shared_cover.try_lock() {
                self.cached_cover = guard.clone();
            }
        } else {
            self.cached_cover = None;
        }

        // Marquee scrolling tick (~35ms per pixel)
        if self.last_marquee_tick.elapsed() >= Duration::from_millis(35) {
            self.marquee_offset = self.marquee_offset.wrapping_add(1);
            self.last_marquee_tick = Instant::now();
        }

        // Animation visualizer tick (~70ms)
        if is_playing && self.last_anim_tick.elapsed() >= Duration::from_millis(70) {
            self.anim_frame = (self.anim_frame + 1) % 1000;
            self.last_anim_tick = Instant::now();
        }
    }

    fn render(&mut self, ctx: &mut EngineContext) {
        let (status, has_data) = if let Ok(guard) = self.now_playing.lock() {
            (guard.clone(), guard.is_active && !guard.title.is_empty())
        } else {
            (SpotifyNowPlaying::default(), false)
        };

        let sys_lang = ctx.config.get_sys_string("language", "en");
        let w = ctx.surface.width() as i32;
        let h = ctx.surface.height() as i32;

        let font = self.base_renderer.font();

        if !has_data {
            BaseRenderer::draw_text_at(
                ctx.surface,
                "Spotify",
                &font,
                1.0,
                (w / 2) - 20,
                (h / 2) - 8,
                (30, 215, 96),
                (0, 0, 0),
            );
            let no_music_label = crate::core::i18n::t(&sys_lang, "no_music_playing");
            let (_, sub_w, _) = font.get_pixel_map(no_music_label, 1.0);
            BaseRenderer::draw_text_at(
                ctx.surface,
                no_music_label,
                &font,
                1.0,
                ((w - sub_w) / 2).max(1),
                (h / 2) + 2,
                (140, 140, 140),
                (0, 0, 0),
            );
            return;
        }

        let is_vertical = h > w;

        if is_vertical {
            // ==========================================
            // TATE / Portrait Mode (e.g. 32x64, 64x128)
            // ==========================================
            let mut cur_y = 2;

            // 1. Centered Cover Art on top
            if self.show_album_art {
                if let Some(ref cover) = self.cached_cover {
                    let art_size = ((w - 4) as i32).min((h as f32 * 0.35) as i32).max(16);
                    let img_x = (w - art_size) / 2;
                    let img_y = cur_y;

                    for py in 0..cover.height() {
                        for px in 0..cover.width() {
                            let Rgb([r, g, b]) = *cover.get_pixel(px, py);
                            let dx = img_x
                                + ((px as f32 / cover.width() as f32) * art_size as f32) as i32;
                            let dy = img_y
                                + ((py as f32 / cover.height() as f32) * art_size as f32) as i32;
                            if dx < w && dy < h {
                                ctx.surface.set_pixel(dx, dy, r, g, b);
                            }
                        }
                    }
                    cur_y += art_size + 2;
                }
            }

            // 2. Full-width Marquee Title & Artist
            let clip_min_x = 2;
            let clip_max_x = w - 2;
            let avail_w = (clip_max_x - clip_min_x).max(16);

            let render_marquee = |matrix: &mut dyn IDrawingSurface,
                                  text: &str,
                                  font: &ArcadeFont<'_>,
                                  y: i32,
                                  color: (u8, u8, u8),
                                  offset: i32| {
                let (_, text_w, _) = font.get_pixel_map(text, 1.0);
                if text_w <= avail_w {
                    BaseRenderer::draw_text_clipped(
                        matrix,
                        text,
                        font,
                        1.0,
                        clip_min_x,
                        y,
                        clip_min_x,
                        clip_max_x,
                        color,
                        (0, 0, 0),
                    );
                } else {
                    let gap = 16;
                    let total_w = text_w + gap;
                    let dx = offset.rem_euclid(total_w);
                    let draw_x1 = clip_min_x - dx;
                    BaseRenderer::draw_text_clipped(
                        matrix,
                        text,
                        font,
                        1.0,
                        draw_x1,
                        y,
                        clip_min_x,
                        clip_max_x,
                        color,
                        (0, 0, 0),
                    );
                    let draw_x2 = draw_x1 + total_w;
                    if draw_x2 < clip_max_x {
                        BaseRenderer::draw_text_clipped(
                            matrix,
                            text,
                            font,
                            1.0,
                            draw_x2,
                            y,
                            clip_min_x,
                            clip_max_x,
                            color,
                            (0, 0, 0),
                        );
                    }
                }
            };

            render_marquee(
                ctx.surface,
                &status.title,
                &font,
                cur_y,
                (255, 255, 255),
                self.marquee_offset,
            );
            cur_y += 10;

            let artist_display = if !status.artist.is_empty() {
                status.artist.clone()
            } else if !status.album.is_empty() {
                status.album.clone()
            } else {
                "Spotify".to_string()
            };
            render_marquee(
                ctx.surface,
                &artist_display,
                &font,
                cur_y,
                (30, 215, 96),
                self.marquee_offset / 2,
            );

            // 3. Progress Bar & Visualizer at Bottom
            if self.show_progress && status.duration_ms > 0 {
                let progress =
                    (status.progress_ms as f32 / status.duration_ms as f32).clamp(0.0, 1.0);
                let bar_w = ((w - 4) as f32 * progress) as i32;
                let bar_y = h - 10;
                for x in 2..w - 2 {
                    ctx.surface.set_pixel(x, bar_y, 30, 35, 30);
                }
                for x in 2..2 + bar_w {
                    ctx.surface.set_pixel(x, bar_y, 30, 215, 96);
                }
            }

            if self.show_visualizer && status.is_playing {
                let eq_base_y = h - 2;
                let num_bars = (w - 4) / 3;
                for i in 0..num_bars {
                    let bx = 2 + (i * 3);
                    let bh = ((self.anim_frame.wrapping_add((i as u32) * 3)) % 7 + 2) as i32;
                    for by in 0..bh {
                        let py = eq_base_y - by;
                        if py >= 0 {
                            ctx.surface.set_pixel(bx, py, 30, 215, 96);
                            ctx.surface.set_pixel(bx + 1, py, 30, 215, 96);
                        }
                    }
                }
            }
            return;
        }

        let mut text_x = 2;

        // 1. Draw Cover Art if present (Landscape Mode)
        if self.show_album_art {
            if let Some(ref cover) = self.cached_cover {
                let img_w = cover.width() as i32;
                let img_h = cover.height() as i32;
                let img_x = 1;
                let img_y = if h >= 64 {
                    (h - 4 - img_h) / 2
                } else {
                    ((h - 3 - img_h) / 2).max(1)
                };

                // Outer subtle border
                for bx in 0..img_w + 2 {
                    ctx.surface.set_pixel(img_x - 1 + bx, img_y - 1, 40, 40, 50);
                    ctx.surface
                        .set_pixel(img_x - 1 + bx, img_y + img_h, 40, 40, 50);
                }
                for by in 0..img_h + 2 {
                    ctx.surface.set_pixel(img_x - 1, img_y - 1 + by, 40, 40, 50);
                    ctx.surface
                        .set_pixel(img_x + img_w, img_y - 1 + by, 40, 40, 50);
                }

                // Render pixels
                for py in 0..cover.height() {
                    for px in 0..cover.width() {
                        let Rgb([r, g, b]) = *cover.get_pixel(px, py);
                        ctx.surface
                            .set_pixel(img_x + px as i32, img_y + py as i32, r, g, b);
                    }
                }
                text_x = img_x + img_w + 3;
            }
        }

        // 2. Right Reserved Zone (Visualizer / Volume)
        let has_art = self.show_album_art && self.cached_cover.is_some();
        let is_compact_screen = w <= 64;

        let right_reserved = if self.show_visualizer && status.is_playing {
            if is_compact_screen && has_art {
                8 // Compact 3-bar visualizer (width 6px + 2px margin)
            } else {
                15 // Standard 4-bar visualizer (width 12px + 3px margin)
            }
        } else if self.show_volume && status.volume_percent > 0 {
            24
        } else {
            2
        };

        // Strict Viewport for Text
        let clip_min_x = text_x;
        let clip_max_x = w - right_reserved;
        let avail_w = (clip_max_x - clip_min_x).max(16);

        let is_4x3 =
            crate::core::types::DisplayGeometry::is_landscape_4x3_family(w as u32, h as u32);
        let s_4x3 = if is_4x3 { (h / 96).max(1) } else { 1 };
        let text_scale = s_4x3 as f32;

        // 3. Continuous Circular (Seamless Looping) Marquee
        let render_marquee = |matrix: &mut dyn IDrawingSurface,
                              text: &str,
                              font: &ArcadeFont<'_>,
                              y: i32,
                              color: (u8, u8, u8),
                              offset: i32| {
            let (_, text_w, _) = font.get_pixel_map(text, text_scale);
            if text_w <= avail_w {
                BaseRenderer::draw_text_clipped(
                    matrix,
                    text,
                    font,
                    text_scale,
                    clip_min_x,
                    y,
                    clip_min_x,
                    clip_max_x,
                    color,
                    (0, 0, 0),
                );
            } else {
                let gap = 20 * s_4x3;
                let total_w = text_w + gap;
                let dx = offset.rem_euclid(total_w);

                let draw_x1 = clip_min_x - dx;
                BaseRenderer::draw_text_clipped(
                    matrix,
                    text,
                    font,
                    text_scale,
                    draw_x1,
                    y,
                    clip_min_x,
                    clip_max_x,
                    color,
                    (0, 0, 0),
                );

                let draw_x2 = draw_x1 + total_w;
                if draw_x2 < clip_max_x {
                    BaseRenderer::draw_text_clipped(
                        matrix,
                        text,
                        font,
                        text_scale,
                        draw_x2,
                        y,
                        clip_min_x,
                        clip_max_x,
                        color,
                        (0, 0, 0),
                    );
                }
            }
        };

        let y_title = if is_4x3 {
            (h * 18) / 100
        } else if h >= 64 {
            8
        } else {
            3
        };
        let y_artist = if is_4x3 {
            (h * 38) / 100
        } else if h >= 64 {
            22
        } else {
            13
        };

        // Draw Title
        render_marquee(
            ctx.surface,
            &status.title,
            &font,
            y_title,
            (255, 255, 255),
            self.marquee_offset,
        );

        // Draw Artist / Album
        let artist_display = if !status.artist.is_empty() {
            status.artist.clone()
        } else if !status.album.is_empty() {
            status.album.clone()
        } else {
            "Spotify".to_string()
        };

        render_marquee(
            ctx.surface,
            &artist_display,
            &font,
            y_artist,
            (30, 215, 96), // Spotify Green
            self.marquee_offset / 2,
        );

        if is_4x3 && !status.album.is_empty() && !status.artist.is_empty() {
            render_marquee(
                ctx.surface,
                &status.album,
                &font,
                (h * 56) / 100,
                (150, 165, 180),
                self.marquee_offset / 3,
            );
        }

        // 4. Draw Beat Visualizer on the right with dynamic colors
        if self.show_visualizer && status.is_playing {
            let eq_base_y = if is_4x3 {
                (h * 84) / 100
            } else if h >= 64 {
                44
            } else {
                21
            };

            if is_compact_screen && has_art {
                // 3 compact bars (2px wide each, 1px gap)
                let eq_x = w - 7;
                let bar_heights = [
                    ((self.anim_frame.wrapping_mul(4)) % 7 + 2) as i32,
                    ((self.anim_frame.wrapping_mul(6)) % 9 + 3) as i32,
                    ((self.anim_frame.wrapping_mul(3)) % 6 + 2) as i32,
                ];

                for (i, &bh) in bar_heights.iter().enumerate() {
                    let bx = eq_x + (i as i32 * 2);
                    for by in 0..bh {
                        let py = eq_base_y - by;
                        if py >= 0 {
                            let color = if by > 6 {
                                (255, 60, 60)
                            } else if by > 3 {
                                (255, 220, 0)
                            } else {
                                (30, 215, 96)
                            };
                            ctx.surface.set_pixel(bx, py, color.0, color.1, color.2);
                        }
                    }
                }
            } else {
                // 4 wide bars (scaled by s_4x3 on 4:3 multiples)
                let eq_x = w - 13 * s_4x3;
                let bar_heights = [
                    ((self.anim_frame.wrapping_mul(4)) % 8 + 2) as i32 * s_4x3,
                    ((self.anim_frame.wrapping_mul(6)) % 11 + 3) as i32 * s_4x3,
                    ((self.anim_frame.wrapping_mul(3)) % 9 + 2) as i32 * s_4x3,
                    ((self.anim_frame.wrapping_mul(5)) % 7 + 2) as i32 * s_4x3,
                ];

                for (i, &bh) in bar_heights.iter().enumerate() {
                    let bx = eq_x + (i as i32 * 3 * s_4x3);
                    for by in 0..bh {
                        let py = eq_base_y - by;
                        if py >= 0 {
                            let color = if by > 7 * s_4x3 {
                                (255, 60, 60)
                            } else if by > 4 * s_4x3 {
                                (255, 220, 0)
                            } else {
                                (30, 215, 96)
                            };
                            ctx.surface
                                .fill_rect(bx, py, 2 * s_4x3, 1, color.0, color.1, color.2);
                        }
                    }
                }
            }
        } else if self.show_volume && status.volume_percent > 0 {
            // 5. Draw Volume (Top-Right, right-aligned)
            let vol_str = format!("{}%", status.volume_percent);
            let v_x = w - (vol_str.len() as i32 * 6 * s_4x3) - 1;
            BaseRenderer::draw_text_at(
                ctx.surface,
                &vol_str,
                &font,
                text_scale,
                v_x,
                y_title,
                (180, 180, 180),
                (0, 0, 0),
            );
        }

        // 6. Draw Progress Bar (Bottom 2 * s_4x3 pixels)
        if self.show_progress && status.duration_ms > 0 {
            let progress = (status.progress_ms as f32 / status.duration_ms as f32).clamp(0.0, 1.0);
            let bar_w = ((w - 2) as f32 * progress) as i32;
            let p_h = 2 * s_4x3;
            ctx.surface
                .fill_rect(1, h - p_h, w - 2, p_h / 2, 30, 35, 30);
            ctx.surface
                .fill_rect(1, h - p_h / 2, w - 2, p_h / 2, 18, 22, 18);
            if bar_w > 0 {
                ctx.surface
                    .fill_rect(1, h - p_h, bar_w, p_h / 2, 30, 215, 96);
                ctx.surface
                    .fill_rect(1, h - p_h / 2, bar_w, p_h / 2, 20, 160, 70);
            }
        }
    }

    fn deactivate(&mut self) {
        self.stop_background_worker();
        self.cached_cover = None;
        if let Ok(mut guard) = self.shared_cover.lock() {
            *guard = None;
        }
        crate::core::memory::trim_heap();
    }

    fn is_realtime(&self) -> bool {
        if let Ok(status) = self.now_playing.lock() {
            status.is_playing
        } else {
            false
        }
    }

    fn on_config_changed(&mut self, config: &dyn EngineConfig) {
        self.apply_config(config);
    }
}

impl Drop for SpotifyEngine {
    fn drop(&mut self) {
        self.stop_background_worker();
    }
}

#[distributed_slice(ENGINES)]
fn register_spotify_engine() -> EngineDescriptor {
    EngineDescriptor {
        metadata: EngineMetadata {
            id: "spotify",
            name: "Spotify Player",
            category: "media",
            version: VERSION,
        },
        capabilities: Capabilities {
            realtime: true,
            supports_128x32: true,
            supports_256x64: true,
            ..Default::default()
        },
        requirements: Requirements {
            needs_network: true,
            ..Default::default()
        },
        available: true,
        unavailable_reason: None,
        schema: ConfigSchema {
            fields: vec![
                ConfigField {
                    id: "client_id",
                    field_type: ConfigType::String,
                    label: "Spotify Client ID",
                    description: "Your Spotify Developer API Client ID.",
                    default_value: "",
                    required: true,
                    options: None,
                    min_val: None,
                    max_val: None,
                    step: None,
                    visible_when: None,
                    options_endpoint: None,
                    multiple: false,
                    validation_policy: ValidationPolicy::Accept,
                },
                ConfigField {
                    id: "client_secret",
                    field_type: ConfigType::String,
                    label: "Spotify Client Secret",
                    description: "Your Spotify Developer API Client Secret.",
                    default_value: "",
                    required: false,
                    options: None,
                    min_val: None,
                    max_val: None,
                    step: None,
                    visible_when: None,
                    options_endpoint: None,
                    multiple: false,
                    validation_policy: ValidationPolicy::Accept,
                },
                ConfigField {
                    id: "refresh_token",
                    field_type: ConfigType::String,
                    label: "Spotify Refresh Token",
                    description: "Your OAuth2 Refresh Token (allows infinite background updates without re-logging in).",
                    default_value: "",
                    required: true,
                    options: None,
                    min_val: None,
                    max_val: None,
                    step: None,
                    visible_when: None,
                    options_endpoint: None,
                    multiple: false,
                    validation_policy: ValidationPolicy::Accept,
                },
                ConfigField {
                    id: "show_album_art",
                    field_type: ConfigType::Boolean,
                    label: "Show Album Cover",
                    description: "Download and display Spotify album cover art on the matrix.",
                    default_value: "true",
                    required: false,
                    options: None,
                    min_val: None,
                    max_val: None,
                    step: None,
                    visible_when: None,
                    options_endpoint: None,
                    multiple: false,
                    validation_policy: ValidationPolicy::FallbackDefault,
                },
                ConfigField {
                    id: "show_progress",
                    field_type: ConfigType::Boolean,
                    label: "Show Progress Bar",
                    description: "Render track playback elapsed progress bar at the bottom.",
                    default_value: "true",
                    required: false,
                    options: None,
                    min_val: None,
                    max_val: None,
                    step: None,
                    visible_when: None,
                    options_endpoint: None,
                    multiple: false,
                    validation_policy: ValidationPolicy::FallbackDefault,
                },
                ConfigField {
                    id: "show_visualizer",
                    field_type: ConfigType::Boolean,
                    label: "Animated Equalizer",
                    description: "Display dancing equalizer frequency bars while music is playing.",
                    default_value: "true",
                    required: false,
                    options: None,
                    min_val: None,
                    max_val: None,
                    step: None,
                    visible_when: None,
                    options_endpoint: None,
                    multiple: false,
                    validation_policy: ValidationPolicy::FallbackDefault,
                },
                ConfigField {
                    id: "show_volume",
                    field_type: ConfigType::Boolean,
                    label: "Show Volume Indicator",
                    description: "Display Spotify active playback volume percentage.",
                    default_value: "true",
                    required: false,
                    options: None,
                    min_val: None,
                    max_val: None,
                    step: None,
                    visible_when: None,
                    options_endpoint: None,
                    multiple: false,
                    validation_policy: ValidationPolicy::FallbackDefault,
                },
            ],
        },
        factory: || Box::new(SpotifyEngine::new()),
    }
}
