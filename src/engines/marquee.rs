use crate::core::engine_contract::{
    Capabilities, ConfigField, ConfigSchema, ConfigType, Engine, EngineConfig, EngineContext,
    EngineDescriptor, EngineError, EngineMetadata, Requirements, ValidationPolicy,
};
use crate::core::matrix::IDrawingSurface;
use image::codecs::gif::GifDecoder;
use image::{AnimationDecoder, RgbImage};
use linkme::distributed_slice;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

const MAX_ANIMATED_MARQUEE_FRAMES: usize = 2048;

pub struct MarqueeEngine {
    pub file_path: String,
    pub speed_multiplier: f32,
    pub fit_mode: String,
    pub frames: Vec<(RgbImage, Duration)>,
    pub frame_index: usize,
    pub frame_elapsed: Duration,
    pub last_update: Option<Instant>,
    pub last_drawn_frame: Option<usize>,
    pub sync_frames: Option<Arc<Vec<(RgbImage, Duration)>>>,
    pub sync_frame_index: usize,
    pub sync_frame_elapsed: Duration,
    pub sync_last_update: Option<Instant>,
    pub sync_last_drawn_frame: Option<usize>,
    pub observed_image_gen: u64,
    pub last_drawn_image_gen: Option<u64>,
}

pub fn rgba_to_rgb_on_black(rgba: &image::RgbaImage) -> RgbImage {
    let (w, h) = rgba.dimensions();
    let mut out = RgbImage::new(w, h);
    for (src, dst) in rgba.pixels().zip(out.pixels_mut()) {
        let a = src[3] as u16;
        if a == 255 {
            *dst = image::Rgb([src[0], src[1], src[2]]);
        } else if a == 0 {
            *dst = image::Rgb([0, 0, 0]);
        } else {
            *dst = image::Rgb([
                ((src[0] as u16 * a + 127) / 255) as u8,
                ((src[1] as u16 * a + 127) / 255) as u8,
                ((src[2] as u16 * a + 127) / 255) as u8,
            ]);
        }
    }
    out
}

pub fn dynamic_image_to_rgb_on_black(img: image::DynamicImage) -> RgbImage {
    match img {
        image::DynamicImage::ImageRgb8(rgb) => rgb,
        other => {
            let rgba = other.into_rgba8();
            rgba_to_rgb_on_black(&rgba)
        }
    }
}

/// Decodes a static PNG/JPEG/BMP or multi-frame animated/scrolling GIF marquee onto pure black RGB.
pub fn decode_marquee_frames<P: AsRef<Path>>(path: P) -> Option<Vec<(RgbImage, Duration)>> {
    let p = path.as_ref();
    if !p.exists() {
        return None;
    }
    let ext = p
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();

    let is_gif_magic = File::open(p)
        .ok()
        .and_then(|mut f| {
            let mut hdr = [0u8; 6];
            use std::io::Read;
            f.read_exact(&mut hdr)
                .ok()
                .map(|_| &hdr == b"GIF87a" || &hdr == b"GIF89a")
        })
        .unwrap_or(false);

    if ext == "gif" || is_gif_magic {
        if let Ok(file) = File::open(p) {
            let reader = std::io::BufReader::new(file);
            if let Ok(decoder) = GifDecoder::new(reader) {
                let mut frames = Vec::new();
                for frame_res in decoder.into_frames().take(MAX_ANIMATED_MARQUEE_FRAMES) {
                    if let Ok(frame) = frame_res {
                        let raw_delay = Duration::from(frame.delay());
                        let delay = if raw_delay < Duration::from_millis(20) {
                            Duration::from_millis(50)
                        } else {
                            raw_delay
                        };
                        let rgba_img = frame.into_buffer();
                        frames.push((rgba_to_rgb_on_black(&rgba_img), delay));
                    }
                }
                if !frames.is_empty() {
                    return Some(frames);
                }
            }
        }
    }

    image::ImageReader::open(p)
        .ok()
        .and_then(|r| r.with_guessed_format().ok())
        .and_then(|r| r.decode().ok())
        .map(|img| {
            vec![(
                dynamic_image_to_rgb_on_black(img),
                Duration::from_secs(3600),
            )]
        })
}

impl MarqueeEngine {
    pub fn new() -> Self {
        Self {
            file_path: "data/marquees/marquee.gif".to_string(),
            speed_multiplier: 1.0,
            fit_mode: "fit".to_string(),
            frames: Vec::new(),
            frame_index: 0,
            frame_elapsed: Duration::ZERO,
            last_update: None,
            last_drawn_frame: None,
            sync_frames: None,
            sync_frame_index: 0,
            sync_frame_elapsed: Duration::ZERO,
            sync_last_update: None,
            sync_last_drawn_frame: None,
            observed_image_gen: 0,
            last_drawn_image_gen: None,
        }
    }

    pub fn load_file<P: AsRef<Path>>(&mut self, path: P) -> bool {
        if let Some(frames) = decode_marquee_frames(path) {
            self.frames = frames;
            self.frame_index = 0;
            self.frame_elapsed = Duration::ZERO;
            self.last_update = Some(Instant::now());
            self.last_drawn_frame = None;
            return true;
        }
        false
    }

    pub fn resolve_file(&self) -> Option<PathBuf> {
        if !self.file_path.is_empty() {
            let p = PathBuf::from(&self.file_path);
            if p.exists() {
                return Some(p);
            }
        }
        let candidates = [
            "data/marquees/marquee.gif",
            "data/marquees/marquee.png",
            "data/marquees/marquee.jpg",
            "data/marquees/custom_marquee.gif",
            "data/marquees/custom_marquee.png",
            "data/marquees/custom_marquee.jpg",
        ];
        for c in &candidates {
            let p = PathBuf::from(c);
            if p.exists() {
                return Some(p);
            }
        }
        None
    }

    pub fn render_image(&self, matrix: &mut dyn IDrawingSurface, image: &RgbImage) {
        let mw = matrix.native_width();
        let mh = matrix.native_height();
        let target = matrix.unscaled();
        let iw = image.width();
        let ih = image.height();

        if iw == 0 || ih == 0 || mw == 0 || mh == 0 {
            return;
        }

        match self.fit_mode.to_lowercase().as_str() {
            "stretch" => {
                if iw == mw && ih == mh {
                    target.draw_image(image, 0, 0);
                } else {
                    let scaled = image::imageops::resize(
                        image,
                        mw,
                        mh,
                        image::imageops::FilterType::Nearest,
                    );
                    target.draw_image(&scaled, 0, 0);
                }
            }
            "center" => {
                let offset_x = (mw as i32 - iw as i32) / 2;
                let offset_y = (mh as i32 - ih as i32) / 2;
                target.draw_image(image, offset_x, offset_y);
            }
            _ => {
                // "fit" (default): scale to fit within native (mw, mh) preserving aspect ratio
                let ratio_w = mw as f32 / iw as f32;
                let ratio_h = mh as f32 / ih as f32;
                let ratio = ratio_w.min(ratio_h);
                let new_w = ((iw as f32 * ratio).round() as u32).clamp(1, mw);
                let new_h = ((ih as f32 * ratio).round() as u32).clamp(1, mh);
                let offset_x = (mw as i32 - new_w as i32) / 2;
                let offset_y = (mh as i32 - new_h as i32) / 2;
                if new_w == iw && new_h == ih {
                    target.draw_image(image, offset_x, offset_y);
                } else {
                    let scaled = image::imageops::resize(
                        image,
                        new_w,
                        new_h,
                        image::imageops::FilterType::Nearest,
                    );
                    target.draw_image(&scaled, offset_x, offset_y);
                }
            }
        }
    }
}

impl Engine for MarqueeEngine {
    fn initialize(
        &mut self,
        _context: &mut EngineContext,
        config: &dyn EngineConfig,
    ) -> Result<(), EngineError> {
        self.file_path = config.get_string("file_path", "data/marquees/custom_marquee.gif");
        self.speed_multiplier = config
            .get_string("speed_multiplier", "1.0")
            .parse::<f32>()
            .unwrap_or(1.0)
            .clamp(0.25, 3.0);
        self.fit_mode = config.get_string("fit_mode", "fit");
        Ok(())
    }

    fn activate(&mut self) {
        if let Some(path) = self.resolve_file() {
            self.load_file(path);
        }
        self.last_update = Some(Instant::now());
        self.last_drawn_frame = None;
        self.sync_frames = None;
        self.sync_frame_index = 0;
        self.sync_frame_elapsed = Duration::ZERO;
        self.sync_last_update = None;
        self.sync_last_drawn_frame = None;
        self.observed_image_gen = u64::MAX;
        self.last_drawn_image_gen = None;
    }

    fn update(&mut self, context: &mut EngineContext) {
        let gen = context
            .config
            .image_generation
            .load(std::sync::atomic::Ordering::Acquire);
        if gen != self.observed_image_gen {
            self.observed_image_gen = gen;
            self.sync_frames = context.config.load_marquee_frames();
            self.sync_frame_index = 0;
            self.sync_frame_elapsed = Duration::ZERO;
            self.sync_last_update = Some(Instant::now());
            self.sync_last_drawn_frame = None;
        }

        if let Some(ref frames) = self.sync_frames {
            if frames.len() <= 1 {
                return;
            }
            let now = Instant::now();
            let last = self.sync_last_update.unwrap_or(now);
            let dt = now.duration_since(last);
            self.sync_last_update = Some(now);
            self.sync_frame_elapsed += dt;
            let current_delay = frames[self.sync_frame_index].1;
            if self.sync_frame_elapsed >= current_delay {
                self.sync_frame_elapsed = self.sync_frame_elapsed.saturating_sub(current_delay);
                self.sync_frame_index = (self.sync_frame_index + 1) % frames.len();
            }
            return;
        }

        if self.frames.len() <= 1 {
            return;
        }
        let now = Instant::now();
        let last = self.last_update.unwrap_or(now);
        let dt = now.duration_since(last);
        self.last_update = Some(now);

        let speed = if self.speed_multiplier > 0.0 {
            self.speed_multiplier
        } else {
            1.0
        };
        self.frame_elapsed += dt.mul_f32(speed);

        let current_delay = self.frames[self.frame_index].1;
        if self.frame_elapsed >= current_delay {
            self.frame_elapsed = Duration::ZERO;
            self.frame_index = (self.frame_index + 1) % self.frames.len();
        }
    }

    fn deactivate(&mut self) {
        self.frames = Vec::new();
        self.frame_index = 0;
        self.last_drawn_frame = None;
        self.sync_frames = None;
        self.sync_frame_index = 0;
        self.sync_frame_elapsed = Duration::ZERO;
        self.sync_last_update = None;
        self.sync_last_drawn_frame = None;
        self.last_drawn_image_gen = None;
        crate::core::memory::trim_heap();
    }

    fn wants_clear(&self) -> bool {
        self.fit_mode != "fill"
    }

    fn is_realtime(&self) -> bool {
        if let Some(ref frames) = self.sync_frames {
            frames.len() > 1
        } else {
            self.frames.len() > 1
        }
    }

    fn has_new_frame(&self) -> bool {
        if self.last_drawn_image_gen != Some(self.observed_image_gen) {
            return true;
        }
        if let Some(ref frames) = self.sync_frames {
            if frames.len() > 1 {
                self.sync_last_drawn_frame != Some(self.sync_frame_index)
            } else {
                self.sync_last_drawn_frame.is_none()
            }
        } else if self.frames.len() > 1 {
            self.last_drawn_frame != Some(self.frame_index)
        } else {
            self.last_drawn_frame.is_none()
        }
    }

    fn render(&mut self, context: &mut EngineContext) {
        let gen = context
            .config
            .image_generation
            .load(std::sync::atomic::Ordering::Acquire);
        if gen != self.observed_image_gen {
            self.observed_image_gen = gen;
            self.sync_frames = context.config.load_marquee_frames();
            self.sync_frame_index = 0;
            self.sync_frame_elapsed = Duration::ZERO;
            self.sync_last_update = Some(Instant::now());
            self.sync_last_drawn_frame = None;
        }
        if let Some(ref frames) = self.sync_frames {
            if !frames.is_empty() {
                let idx = self.sync_frame_index.min(frames.len() - 1);
                self.render_image(&mut *context.surface, &frames[idx].0);
                self.sync_last_drawn_frame = Some(idx);
                self.last_drawn_image_gen = Some(gen);
                return;
            }
        }
        if !self.frames.is_empty() {
            let img = &self.frames[self.frame_index].0;
            self.render_image(&mut *context.surface, img);
            self.last_drawn_frame = Some(self.frame_index);
            self.last_drawn_image_gen = Some(gen);
        }
    }

    fn on_config_changed(&mut self, config: &dyn EngineConfig) {
        self.file_path = config.get_string("file_path", "data/marquees/custom_marquee.gif");
        self.speed_multiplier = config
            .get_string("speed_multiplier", "1.0")
            .parse::<f32>()
            .unwrap_or(1.0)
            .clamp(0.25, 3.0);
        self.fit_mode = config.get_string("fit_mode", "fit");
        if let Some(path) = self.resolve_file() {
            self.load_file(path);
        }
    }

    fn allows_overlay(&self) -> bool {
        false
    }

    fn allow_rotation(&self) -> bool {
        true
    }

    fn self_paced(&self) -> bool {
        false
    }
}

#[distributed_slice(crate::core::registry::ENGINES)]
fn register_marquee_engine() -> EngineDescriptor {
    EngineDescriptor {
        metadata: EngineMetadata {
            id: "marquee",
            name: "Gameroom Marquee",
            category: "arcade",
            version: crate::core::build_info::VERSION,
        },
        capabilities: Capabilities {
            allow_rotation: true,
            allows_overlay: false,
            realtime: true,
            supports_128x32: true,
            supports_256x64: true,
            interruptible: true,
        },
        requirements: Requirements::default(),
        available: true,
        unavailable_reason: None,
        schema: ConfigSchema {
            fields: vec![
                ConfigField {
                    id: "file_path",
                    field_type: ConfigType::FileAsset,
                    label: "Marquee File",
                    description: "Path to marquee GIF or image file",
                    default_value: "data/marquees/marquee.gif",
                    options: Some(vec![crate::core::engine_contract::ConfigOption {
                        label: "Allowed Extensions",
                        value: ".gif,.png,.jpg,.jpeg",
                    }]),
                    options_endpoint: Some("/api/upload?target=marquee"),
                    validation_policy: ValidationPolicy::Accept,
                    ..Default::default()
                },
                ConfigField {
                    id: "speed_multiplier",
                    field_type: ConfigType::Float,
                    label: "Speed Multiplier",
                    description: "Animation playback speed factor",
                    default_value: "1.0",
                    min_val: Some("0.25"),
                    max_val: Some("3.0"),
                    step: Some("0.25"),
                    validation_policy: ValidationPolicy::Clamp,
                    ..Default::default()
                },
                ConfigField {
                    id: "fit_mode",
                    field_type: ConfigType::Options,
                    label: "Fit Mode",
                    description: "Display scaling mode (fit, center, stretch)",
                    default_value: "fit",
                    options: Some(vec![
                        crate::core::engine_contract::ConfigOption {
                            label: "Fit Screen",
                            value: "fit",
                        },
                        crate::core::engine_contract::ConfigOption {
                            label: "Center (1:1)",
                            value: "center",
                        },
                        crate::core::engine_contract::ConfigOption {
                            label: "Stretch",
                            value: "stretch",
                        },
                    ]),
                    validation_policy: ValidationPolicy::FallbackDefault,
                    ..Default::default()
                },
            ],
        },
        factory: || -> Box<dyn crate::core::engine_contract::Engine> {
            Box::new(MarqueeEngine::new())
        },
    }
}
