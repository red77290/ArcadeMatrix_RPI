use crate::api::cast::{discover_cast_device, CastMediaStatus, GoogleCastClient};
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
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

pub struct GoogleCastEngine {
    base_renderer: BaseRenderer,
    config_ip: Arc<Mutex<String>>,
    config_name: Arc<Mutex<String>>,
    show_album_art: bool,
    show_progress: bool,
    show_volume: bool,
    show_visualizer: bool,

    // Live state shared with background poll thread
    media_status: Arc<Mutex<CastMediaStatus>>,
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

impl GoogleCastEngine {
    pub fn new() -> Self {
        Self {
            base_renderer: BaseRenderer::new(),
            config_ip: Arc::new(Mutex::new(String::new())),
            config_name: Arc::new(Mutex::new(String::new())),
            show_album_art: true,
            show_progress: true,
            show_volume: true,
            show_visualizer: true,
            media_status: Arc::new(Mutex::new(CastMediaStatus::default())),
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
        let ip = config.get_string("device_ip", "");
        let name = config.get_string("device_name", "");
        if let Ok(mut g) = self.config_ip.lock() {
            *g = ip;
        }
        if let Ok(mut g) = self.config_name.lock() {
            *g = name;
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

        let status_arc = Arc::clone(&self.media_status);
        let cover_arc = Arc::clone(&self.shared_cover);
        let target_size_arc = Arc::clone(&self.target_art_size);
        let ip_arc = Arc::clone(&self.config_ip);
        let name_arc = Arc::clone(&self.config_name);

        thread::spawn(move || {
            let mut resolved_ip = String::new();
            let mut last_configured_ip = String::new();
            let mut last_configured_name = String::new();
            let mut client: Option<GoogleCastClient> = None;
            let mut last_attempted_url = String::new();
            let mut last_resized_dim = 0u32;
            let mut raw_cover: Option<RgbImage> = None;
            let http_client = crate::core::memory::fast_http_client();

            while !stop_token.load(Ordering::SeqCst) {
                let (ip_configured, name_filter) = {
                    let ip = ip_arc.lock().map(|g| g.clone()).unwrap_or_default();
                    let name = name_arc.lock().map(|g| g.clone()).unwrap_or_default();
                    (ip, name)
                };

                // If configuration changed dynamically, reset client
                if ip_configured != last_configured_ip || name_filter != last_configured_name {
                    last_configured_ip = ip_configured.clone();
                    last_configured_name = name_filter.clone();
                    resolved_ip = ip_configured.clone();
                    client = None;
                }

                // If IP is not configured or connection lost, discover via mDNS
                if resolved_ip.is_empty() {
                    let filter = if name_filter.is_empty() {
                        None
                    } else {
                        Some(name_filter.as_str())
                    };
                    if let Some((ip, port)) =
                        discover_cast_device(filter, Duration::from_millis(1500))
                    {
                        resolved_ip = ip.clone();
                        client = Some(GoogleCastClient::new(&ip, port));
                    }
                } else if client.is_none() {
                    client = Some(GoogleCastClient::new(&resolved_ip, 8009));
                }

                if stop_token.load(Ordering::SeqCst) {
                    break;
                }

                let mut current_img_url = None;
                if let Some(ref mut c) = client {
                    match c.poll_status() {
                        Ok(st) => {
                            current_img_url = st.image_url.clone();
                            if let Ok(mut guard) = status_arc.lock() {
                                *guard = st;
                            }
                        }
                        Err(_) => {
                            // If user didn't hardcode an IP, reset resolved_ip to re-discover next round
                            if ip_configured.is_empty() {
                                resolved_ip.clear();
                                client = None;
                            }
                        }
                    }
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

                for _ in 0..10 {
                    if stop_token.load(Ordering::SeqCst) {
                        break;
                    }
                    thread::sleep(Duration::from_millis(100));
                }
            }
        });
    }
}

impl Engine for GoogleCastEngine {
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
        let is_playing = if let Ok(guard) = self.media_status.lock() {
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
        let (status, has_data) = if let Ok(guard) = self.media_status.lock() {
            (guard.clone(), guard.is_active && !guard.title.is_empty())
        } else {
            (CastMediaStatus::default(), false)
        };

        let sys_lang = ctx.config.get_sys_string("language", "en");
        let w = ctx.surface.width() as i32;
        let h = ctx.surface.height() as i32;

        let font = self.base_renderer.font();

        if !has_data {
            // Idle screen when no media is casting
            let title = "Google Cast";
            let name_guard = self
                .config_name
                .lock()
                .map(|g| g.clone())
                .unwrap_or_default();
            let ready_label = crate::core::i18n::t(&sys_lang, "ready_to_stream");
            let subtitle = if !name_guard.is_empty() {
                format!("{} • {}", ready_label, name_guard)
            } else {
                ready_label.to_string()
            };

            let (_, title_w, _) = font.get_pixel_map(title, 1.0);
            let y_idle_title = if h >= 64 { (h / 2) - 10 } else { 4 };
            let y_idle_sub = if h >= 64 { (h / 2) + 4 } else { 16 };

            // Title: Center if fits, else marquee
            if title_w <= w - 4 {
                let x_title = (w - title_w) / 2;
                BaseRenderer::draw_text_clipped(
                    ctx.surface,
                    title,
                    &font,
                    1.0,
                    x_title,
                    y_idle_title,
                    2,
                    w - 2,
                    (66, 133, 244),
                    (0, 0, 0),
                );
            } else {
                let gap = 20;
                let total_w = title_w + gap;
                let dx = self.marquee_offset.rem_euclid(total_w);
                let draw_x1 = 2 - dx;
                BaseRenderer::draw_text_clipped(
                    ctx.surface,
                    title,
                    &font,
                    1.0,
                    draw_x1,
                    y_idle_title,
                    2,
                    w - 2,
                    (66, 133, 244),
                    (0, 0, 0),
                );
                let draw_x2 = draw_x1 + total_w;
                if draw_x2 < w - 2 {
                    BaseRenderer::draw_text_clipped(
                        ctx.surface,
                        title,
                        &font,
                        1.0,
                        draw_x2,
                        y_idle_title,
                        2,
                        w - 2,
                        (66, 133, 244),
                        (0, 0, 0),
                    );
                }
            }

            // Subtitle: Circular marquee scroll or center if fits
            let (_, sub_w, _) = font.get_pixel_map(&subtitle, 1.0);
            let clip_min_x = 2;
            let clip_max_x = w - 2;
            let avail_w = clip_max_x - clip_min_x;

            if sub_w <= avail_w {
                let sub_draw_x = (w - sub_w) / 2;
                BaseRenderer::draw_text_clipped(
                    ctx.surface,
                    &subtitle,
                    &font,
                    1.0,
                    sub_draw_x,
                    y_idle_sub,
                    clip_min_x,
                    clip_max_x,
                    (160, 170, 185),
                    (0, 0, 0),
                );
            } else {
                let gap = 20;
                let total_w = sub_w + gap;
                let dx = self.marquee_offset.rem_euclid(total_w);

                let draw_x1 = clip_min_x - dx;
                BaseRenderer::draw_text_clipped(
                    ctx.surface,
                    &subtitle,
                    &font,
                    1.0,
                    draw_x1,
                    y_idle_sub,
                    clip_min_x,
                    clip_max_x,
                    (160, 170, 185),
                    (0, 0, 0),
                );

                let draw_x2 = draw_x1 + total_w;
                if draw_x2 < clip_max_x {
                    BaseRenderer::draw_text_clipped(
                        ctx.surface,
                        &subtitle,
                        &font,
                        1.0,
                        draw_x2,
                        y_idle_sub,
                        clip_min_x,
                        clip_max_x,
                        (160, 170, 185),
                        (0, 0, 0),
                    );
                }
            }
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
            } else if !status.app_name.is_empty() {
                status.app_name.clone()
            } else {
                "Google Nest".to_string()
            };
            render_marquee(
                ctx.surface,
                &artist_display,
                &font,
                cur_y,
                (66, 180, 255),
                self.marquee_offset / 2,
            );

            // 3. Progress Bar & Visualizer at Bottom
            if self.show_progress && status.duration_sec > 0.0 {
                let progress =
                    (status.current_time_sec / status.duration_sec).clamp(0.0, 1.0) as f32;
                let bar_w = ((w - 4) as f32 * progress) as i32;
                let bar_y = h - 10;
                for x in 2..w - 2 {
                    ctx.surface.set_pixel(x, bar_y, 30, 35, 45);
                }
                for x in 2..2 + bar_w {
                    ctx.surface.set_pixel(x, bar_y, 66, 133, 244);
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
                            ctx.surface.set_pixel(bx, py, 66, 180, 255);
                            ctx.surface.set_pixel(bx + 1, py, 66, 180, 255);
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
                let img_x = 2;
                let img_y = if h >= 64 { (h - img_h) / 2 } else { 4 };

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
        } else if self.show_volume {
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

        // Draw Artist / Subtitle
        let artist_display = if !status.artist.is_empty() {
            status.artist.clone()
        } else if !status.app_name.is_empty() {
            status.app_name.clone()
        } else {
            "Google Nest".to_string()
        };

        render_marquee(
            ctx.surface,
            &artist_display,
            &font,
            y_artist,
            (66, 180, 255), // Google Blue / Cyan tint
            self.marquee_offset / 2,
        );

        if is_4x3 && !status.app_name.is_empty() && !status.artist.is_empty() {
            render_marquee(
                ctx.surface,
                &status.app_name,
                &font,
                (h * 56) / 100,
                (150, 165, 185),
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
                // 3 ultra-crisp compact bars (2px wide each, 1px gap)
                let eq_x = w - 7;
                let bar_heights = [
                    ((self.anim_frame.wrapping_mul(3)) % 7 + 2) as i32,
                    ((self.anim_frame.wrapping_mul(5)) % 9 + 3) as i32,
                    ((self.anim_frame.wrapping_mul(2)) % 6 + 2) as i32,
                ];

                for (i, &bh) in bar_heights.iter().enumerate() {
                    let bx = eq_x + (i as i32 * 2);
                    for by in 0..bh {
                        let py = eq_base_y - by;
                        if py >= 0 {
                            let color = if by > 6 {
                                (255, 60, 60)
                            } else if by > 3 {
                                (255, 200, 0)
                            } else {
                                (0, 255, 120)
                            };
                            ctx.surface.set_pixel(bx, py, color.0, color.1, color.2);
                        }
                    }
                }
            } else {
                // 4 wide bars (scaled by s_4x3 on 4:3 multiples)
                let eq_x = w - 13 * s_4x3;
                let bar_heights = [
                    ((self.anim_frame.wrapping_mul(3)) % 8 + 2) as i32 * s_4x3,
                    ((self.anim_frame.wrapping_mul(5)) % 11 + 3) as i32 * s_4x3,
                    ((self.anim_frame.wrapping_mul(2)) % 9 + 2) as i32 * s_4x3,
                    ((self.anim_frame.wrapping_mul(7)) % 7 + 2) as i32 * s_4x3,
                ];

                for (i, &bh) in bar_heights.iter().enumerate() {
                    let bx = eq_x + (i as i32 * 3 * s_4x3);
                    for by in 0..bh {
                        let py = eq_base_y - by;
                        if py >= 0 {
                            let color = if by > 7 * s_4x3 {
                                (255, 50, 50)
                            } else if by > 4 * s_4x3 {
                                (255, 190, 0)
                            } else {
                                (0, 240, 110)
                            };
                            ctx.surface
                                .fill_rect(bx, py, 2 * s_4x3, 1, color.0, color.1, color.2);
                        }
                    }
                }
            }
        } else if self.show_volume {
            let vol_pct = (status.volume_level * 100.0) as u32;
            let vol_str = format!("{}%", vol_pct);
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

        // 5. Draw Progress Bar (Bottom 2 * s_4x3 pixels)
        if self.show_progress && status.duration_sec > 0.0 {
            let progress = (status.current_time_sec / status.duration_sec).clamp(0.0, 1.0);
            let bar_w = ((w - 2) as f32 * progress) as i32;
            let p_h = 2 * s_4x3;
            ctx.surface
                .fill_rect(1, h - p_h, w - 2, p_h / 2, 35, 35, 40);
            ctx.surface
                .fill_rect(1, h - p_h / 2, w - 2, p_h / 2, 20, 20, 25);
            if bar_w > 0 {
                ctx.surface
                    .fill_rect(1, h - p_h, bar_w, p_h / 2, 66, 133, 244);
                ctx.surface
                    .fill_rect(1, h - p_h / 2, bar_w, p_h / 2, 33, 90, 180);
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
        if let Ok(status) = self.media_status.lock() {
            status.is_playing
        } else {
            false
        }
    }

    fn on_config_changed(&mut self, config: &dyn EngineConfig) {
        self.apply_config(config);
    }
}

impl Drop for GoogleCastEngine {
    fn drop(&mut self) {
        self.stop_background_worker();
    }
}

#[distributed_slice(ENGINES)]
fn register_google_cast_engine() -> EngineDescriptor {
    EngineDescriptor {
        metadata: EngineMetadata {
            id: "google_cast",
            name: "Google Cast (Nest Audio)",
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
                    id: "device_ip",
                    field_type: ConfigType::String,
                    label: "Device IP (Optional)",
                    description: "Static IP of your Google Home / Nest Audio. Leave empty for automatic mDNS LAN discovery.",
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
                    id: "device_name",
                    field_type: ConfigType::String,
                    label: "Device Name Filter",
                    description: "Filter by friendly name (e.g. 'Living Room Speaker') when auto-discovering on LAN.",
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
                    id: "show_album_art",
                    field_type: ConfigType::Boolean,
                    label: "Show Album Cover",
                    description: "Download and display album art cover on the left of the LED matrix.",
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
                    description: "Render track playback elapsed time bar at the bottom.",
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
                    description: "Display Google Nest current volume percentage.",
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
        factory: || Box::new(GoogleCastEngine::new()),
    }
}
