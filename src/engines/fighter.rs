use crate::core::matrix::IDrawingSurface;
use crate::engines::renderers::BaseRenderer;
use byteorder::{LittleEndian, ReadBytesExt};
use image::{Rgb, RgbImage};
use rand::Rng;
use serde::Deserialize;
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;
use std::sync::mpsc::{channel, Receiver};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

fn get_available_memory_bytes() -> u64 {
    #[cfg(target_os = "linux")]
    {
        if let Ok(content) = std::fs::read_to_string("/proc/meminfo") {
            for line in content.lines() {
                if line.starts_with("MemAvailable:") {
                    let parts: Vec<&str> = line.split_whitespace().collect();
                    if parts.len() >= 2 {
                        if let Ok(kb) = parts[1].parse::<u64>() {
                            return kb * 1024;
                        }
                    }
                }
            }
        }
    }
    // Fallback default: 256 MB
    256 * 1024 * 1024
}

#[derive(Clone)]
pub struct FighterSprite {
    pub width: u32,
    pub height: u32,
    pub frames: Vec<RgbImage>,
    pub delays: Vec<u16>,
}

impl FighterSprite {
    pub fn load_fgt<P: AsRef<Path>>(path: P, max_frames: usize) -> Option<Self> {
        let file = File::open(path.as_ref()).ok()?;
        let is_gz = path.as_ref().extension().and_then(|e| e.to_str()) == Some("gz");

        let reader: Box<dyn std::io::Read> = if is_gz {
            Box::new(flate2::read::GzDecoder::new(file))
        } else {
            Box::new(file)
        };
        let mut reader = BufReader::new(reader);

        let mut magic = [0u8; 4];
        reader.read_exact(&mut magic).ok()?;
        if magic != *b"FGT\x01" {
            tracing::warn!("FGT bad magic: {:?}", magic);
            return None;
        }

        let width = reader.read_u16::<LittleEndian>().ok()? as u32;
        let height = reader.read_u16::<LittleEndian>().ok()? as u32;
        let frame_count = reader.read_u16::<LittleEndian>().ok()? as usize;
        let _trans = reader.read_u16::<LittleEndian>().ok()?; // Transparent color (unused in this loop)

        // 1. Sanity check against corrupted file headers
        if width == 0 || height == 0 || frame_count == 0 || width > 1024 || height > 1024 {
            tracing::warn!(
                "FGT invalid frame dimensions: {}x{} (frames: {}) in {}",
                width,
                height,
                frame_count,
                path.as_ref().display()
            );
            return None;
        }

        let frames_to_load = frame_count.min(max_frames);
        let pixel_count = (width * height) as usize;
        let frame_size = pixel_count * 3; // 3 bytes per pixel in RgbImage
        let total_projected_bytes = (frames_to_load * frame_size) as u64;

        // 2. RAM guard (proportional to available system RAM, similar to ESP32 PSRAM headroom)
        let avail_mem = get_available_memory_bytes();
        let safety_headroom = 64 * 1024 * 1024; // 64 MB OS/Display safety reserve
        let max_anim_bytes = 20 * 1024 * 1024; // 20 MB max per single animation file

        if total_projected_bytes > max_anim_bytes
            || avail_mem <= safety_headroom
            || total_projected_bytes > (avail_mem - safety_headroom)
        {
            tracing::warn!(
                "FGT animation too large ({} bytes, available RAM: {} bytes, headroom: {} bytes) for {}. Skipping.",
                total_projected_bytes,
                avail_mem,
                safety_headroom,
                path.as_ref().display()
            );
            return None;
        }

        // 1. Read all frame delays (frame_count * 2 bytes)
        let mut delays = Vec::with_capacity(frames_to_load);
        for i in 0..frame_count {
            let delay = reader.read_u16::<LittleEndian>().ok()?;
            if i < frames_to_load {
                delays.push(delay);
            }
        }

        // 2. Read frame pixel buffers
        let mut frames = Vec::with_capacity(frames_to_load);
        for i in 0..frame_count {
            if i < frames_to_load {
                let mut img = RgbImage::new(width, height);
                for p in 0..pixel_count {
                    let bgr565 = reader.read_u16::<LittleEndian>().ok()?;
                    let r = (((bgr565 >> 11) & 0x1F) as u32 * 255 / 31) as u8;
                    let g = (((bgr565 >> 5) & 0x3F) as u32 * 255 / 63) as u8;
                    let b = ((bgr565 & 0x1F) as u32 * 255 / 31) as u8;
                    let x = (p as u32) % width;
                    let y = (p as u32) / width;
                    img.put_pixel(x, y, Rgb([r, g, b]));
                }
                frames.push(img);
            } else {
                // Discard frames beyond frames_to_load without allocating memory
                let skip_bytes = (pixel_count * 2) as u64;
                let mut skipped = 0u64;
                while skipped < skip_bytes {
                    let chunk = (skip_bytes - skipped).min(65536);
                    let mut buf = [0u8; 65536];
                    let r = reader.read(&mut buf[..chunk as usize]).ok()?;
                    if r == 0 {
                        break;
                    }
                    skipped += r as u64;
                }
            }
        }

        if frames.is_empty() || delays.is_empty() {
            return None;
        }

        Some(Self {
            width,
            height,
            frames,
            delays,
        })
    }
}

#[derive(Deserialize, Clone, Debug)]
pub struct FighterIndexMeta {
    pub height: i32,
    pub ground_y: i32,
    #[serde(default)]
    pub head_y: i32,
    #[serde(default)]
    pub origin_x: i32,
    pub width: i32,
    #[serde(default)]
    pub has_special: bool,
    #[serde(default)]
    pub has_super: bool,
}

#[derive(Clone)]
pub struct FighterChar {
    pub name: String,
    pub meta: FighterIndexMeta,
    pub anims: HashMap<String, FighterSprite>,
    pub is_32px: bool,
}

impl FighterChar {
    pub fn load_char<P: AsRef<Path>>(dir: P, meta: FighterIndexMeta) -> Option<Self> {
        let dir = dir.as_ref();
        let name = dir.file_name()?.to_str()?.to_string();
        let is_32px = dir
            .parent()
            .map(|p| p.to_string_lossy().contains("32"))
            .unwrap_or(false);
        let max_frames = 40;

        let mut anims = HashMap::new();

        let mut try_load = |state: &str, files: &[&str]| {
            for f in files {
                let path = dir.join(f);
                if let Some(sprite) = FighterSprite::load_fgt(&path, max_frames) {
                    tracing::debug!(
                        "FGT loaded {}: {}x{}, {} frames",
                        path.display(),
                        sprite.width,
                        sprite.height,
                        sprite.frames.len()
                    );
                    anims.insert(state.to_string(), sprite);
                    return true;
                }

                let gz_path = dir.join(format!("{}.gz", f));
                if let Some(sprite) = FighterSprite::load_fgt(&gz_path, max_frames) {
                    tracing::debug!(
                        "FGT loaded {}: {}x{}, {} frames",
                        gz_path.display(),
                        sprite.width,
                        sprite.height,
                        sprite.frames.len()
                    );
                    anims.insert(state.to_string(), sprite);
                    return true;
                }
            }
            false
        };

        // Mandatory states with robust fallbacks
        for action in &["walk", "stand", "attack", "hit", "win"] {
            if !try_load(action, &[&format!("{}.fgt", action)]) {
                // Fallbacks
                match *action {
                    "walk" => {
                        if !try_load("walk", &["stand.fgt"]) {
                            tracing::warn!("Failed to load walk.fgt or stand.fgt for {}", name);
                            return None;
                        }
                    }
                    "stand" => {
                        if !try_load("stand", &["walk.fgt"]) {
                            tracing::warn!("Failed to load stand.fgt or walk.fgt for {}", name);
                            return None;
                        }
                    }
                    "attack" => {
                        if !try_load(
                            "attack",
                            &[
                                "special1.fgt",
                                "super1.fgt",
                                "special2.fgt",
                                "super2.fgt",
                                "stand.fgt",
                                "walk.fgt",
                            ],
                        ) {
                            tracing::warn!("Failed to load attack fallback for {}", name);
                            return None;
                        }
                    }
                    "hit" => {
                        if !try_load("hit", &["fall.fgt", "dead.fgt", "stand.fgt", "walk.fgt"]) {
                            tracing::warn!("Failed to load hit fallback for {}", name);
                            return None;
                        }
                    }
                    "win" => {
                        if !try_load("win", &["stand.fgt", "walk.fgt"]) {
                            tracing::warn!("Failed to load win fallback for {}", name);
                            return None;
                        }
                    }
                    _ => {}
                }
            }
        }

        // Optional states
        for action in &[
            "special1", "special2", "special3", "super1", "super2", "super3", "fall", "dead",
        ] {
            try_load(action, &[&format!("{}.fgt", action)]);
        }

        Some(Self {
            name,
            meta,
            anims,
            is_32px,
        })
    }

    pub fn compute_stand_bounds(&self) -> (i32, i32) {
        if let Some(sprite) = self.anims.get("stand").or_else(|| self.anims.get("walk")) {
            if let Some(frame) = sprite.frames.first() {
                let w = frame.width();
                let h = frame.height();
                let mut min_x = w as i32;
                let mut max_x = -1;
                for y in 0..h {
                    for x in 0..w {
                        let px = frame.get_pixel(x, y);
                        if px[0] > 0 || px[1] > 0 || px[2] > 0 {
                            min_x = min_x.min(x as i32);
                            max_x = max_x.max(x as i32);
                        }
                    }
                }
                if max_x >= min_x {
                    let origin_x = self.meta.origin_x as i32;
                    let front = (max_x - origin_x).max(4);
                    let back = (origin_x - min_x).max(4);
                    return (front, back);
                }
            }
        }
        let h = self.meta.height as i32;
        let front = (h * 35 / 100).max(6);
        let back = (h * 25 / 100).max(6);
        (front, back)
    }

    pub fn get_sprite(&self, state: &str) -> Option<&FighterSprite> {
        self.anims.get(state).or_else(|| self.anims.get("walk"))
    }
}

struct Player {
    character: FighterChar,
    x: f32,
    y: i32,
    state: String,
    frame_idx: usize,
    last_f: u128,
    dead: bool,
    dir: f32, // 1.0 (right) or -1.0 (left)
    scale: i32,
    front_extent: i32,
    back_extent: i32,
}

pub struct FighterEngine {
    base_renderer: BaseRenderer,
    matrix_width: u32,
    matrix_height: u32,
    p1: Option<Player>,
    p2: Option<Player>,
    active: bool,
    sprite_dir: String,
    last_move: u128,
    fight_end: u128,
    next_fight_time: u128,
    faceoff_start: u128,
    interval_sec: u32,
    speed_percent: u32,
    loading: bool,
    rx: Option<Receiver<(Player, Player)>>,
}

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis()
}

impl FighterEngine {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            base_renderer: BaseRenderer::new(),
            matrix_width: width,
            matrix_height: height,
            p1: None,
            p2: None,
            active: false,
            sprite_dir: String::new(),
            last_move: 0,
            fight_end: 0,
            next_fight_time: 0,
            faceoff_start: 0,
            interval_sec: 10,
            speed_percent: 100,
            loading: false,
            rx: None,
        }
    }

    pub fn set_interval(&mut self, interval_sec: u32) {
        self.interval_sec = interval_sec.max(1);
    }

    pub fn set_speed(&mut self, speed_percent: u32) {
        self.speed_percent = speed_percent.clamp(25, 200);
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn stop(&mut self) {
        let had_fighters = self.p1.is_some() || self.p2.is_some();
        self.active = false;
        self.p1 = None;
        self.p2 = None;
        self.rx = None;
        self.loading = false;
        if had_fighters {
            crate::core::memory::trim_heap();
        }
    }

    /// Computes `(scale, y1, y2)` for a fighter pair on `(matrix_width, matrix_height)`.
    ///
    /// - On `4:3` CRT panels (`is_landscape_4x3_family`), both fighters share a single ground
    ///   line `ground_y_screen = (matrix_height as i32 - 1).max((2 + tallest) * scale)`:
    ///   - When the tallest standing sprite (`ground_y - head_y`) fits vertically inside the
    ///     panel, `ground_y_screen = matrix_height - 1` so both fighters stand firmly on the
    ///     bottom edge instead of floating in mid-air.
    ///   - When a tall sprite exceeds the panel's vertical resolution (e.g. Gouki `108px` on
    ///     `128x96`, or `fighters_64` on `96x72`), `ground_y_screen` drops below the bottom
    ///     edge (`(2 + tallest) * scale > matrix_height - 1`) so the tallest head stays pinned
    ///     at `y = 2 * scale` (`2px` below top at `1x`, preserving walk-bob headroom) and both
    ///     fighters share that imaginary off-screen ground line with overflow cropped at the legs.
    /// - All non-`4:3` layouts (`128x32`, `256x64`, `192x32`, TATE, etc.) retain their exact
    ///   existing placement untouched.
    pub(crate) fn compute_pair_placement(
        matrix_width: u32,
        matrix_height: u32,
        is_32px: bool,
        c1_meta: &FighterIndexMeta,
        c2_meta: &FighterIndexMeta,
    ) -> (i32, i32, i32) {
        let is_tate = matrix_width < 48 || matrix_height > (matrix_width * 3) / 2;
        let is_4x3 = crate::core::types::DisplayGeometry::is_landscape_4x3_family(
            matrix_width,
            matrix_height,
        );
        let scale = if is_tate {
            if matrix_width >= 96 && is_32px {
                (matrix_width / 64) as i32
            } else {
                1
            }
        } else if is_4x3 {
            if is_32px {
                (matrix_height / 32).min(matrix_width / 64) as i32
            } else {
                (matrix_height / 64).min(matrix_width / 128) as i32
            }
        } else if matrix_height >= 64 && is_32px {
            (matrix_height / 32) as i32
        } else {
            1
        }
        .max(1);

        let (y1, y2) = if is_tate {
            let ground_y_screen = matrix_height as i32 - 1;
            (
                ground_y_screen - (c1_meta.ground_y * scale),
                ground_y_screen - (c2_meta.ground_y * scale),
            )
        } else if is_4x3 {
            let h1 = (c1_meta.ground_y - c1_meta.head_y).max(0);
            let h2 = (c2_meta.ground_y - c2_meta.head_y).max(0);
            let tallest = h1.max(h2);
            let head_safe_ground_y = (2 + tallest) * scale;
            let ground_y_screen = (matrix_height as i32 - 1).max(head_safe_ground_y);
            (
                ground_y_screen - (c1_meta.ground_y * scale),
                ground_y_screen - (c2_meta.ground_y * scale),
            )
        } else {
            let y1 = (1 - c1_meta.head_y) * scale;
            let ground_y_screen = (1 - c1_meta.head_y) + (c1_meta.ground_y * scale);
            let y2 = ground_y_screen - (c2_meta.ground_y * scale);
            (y1, y2)
        };

        (scale, y1, y2)
    }

    pub fn on_display_geometry_changed(&mut self, geometry: &crate::core::types::DisplayGeometry) {
        self.matrix_width = geometry.logical_width;
        self.matrix_height = geometry.logical_height;
        if self.active {
            if let (Some(ref mut p1), Some(ref mut p2)) = (&mut self.p1, &mut self.p2) {
                let (scale, y1, y2) = Self::compute_pair_placement(
                    self.matrix_width,
                    self.matrix_height,
                    p1.character.is_32px,
                    &p1.character.meta,
                    &p2.character.meta,
                );
                p1.scale = scale;
                p1.y = y1;
                p2.scale = scale;
                p2.y = y2;
            }
        }
    }

    fn find_fighters_dir(name: &str) -> Option<std::path::PathBuf> {
        let candidates = [
            std::path::PathBuf::from(name),
            std::path::PathBuf::from(format!("/opt/arcadematrix/{}", name)),
            std::path::PathBuf::from(format!("/home/pi/ArcadeMatrix/{}", name)),
            std::path::PathBuf::from(format!("/home/pi/ArcadeMatrix_RPi/{}", name)),
            std::path::PathBuf::from(format!("data/{}", name)),
            std::path::PathBuf::from(format!("release/sdCard/{}", name)),
            std::path::PathBuf::from(format!("../{}", name)),
            std::path::PathBuf::from(format!("../ArcadeMatrix/release/sdCard/{}", name)),
        ];
        for c in &candidates {
            if c.join("index.json").exists() {
                return Some(c.clone());
            }
        }
        None
    }

    fn load_index(dir: &Path) -> HashMap<String, FighterIndexMeta> {
        let index_path = dir.join("index.json");
        match std::fs::read_to_string(&index_path) {
            Ok(content) => {
                match serde_json::from_str::<HashMap<String, FighterIndexMeta>>(&content) {
                    Ok(index) => return index,
                    Err(e) => tracing::error!("Failed to parse {}: {}", index_path.display(), e),
                }
            }
            Err(e) => tracing::error!("Failed to read {}: {}", index_path.display(), e),
        }
        HashMap::new()
    }

    pub fn init_fight(&mut self, matrix_height: u32, interval_sec: u32) {
        if self.loading {
            return;
        }
        self.loading = true;
        self.matrix_height = matrix_height;
        self.set_interval(interval_sec);

        let (tx, rx) = channel();
        self.rx = Some(rx);
        let matrix_width = self.matrix_width;
        let matrix_height = self.matrix_height;

        thread::spawn(move || {
            let dir64 = Self::find_fighters_dir("fighters_64");
            let dir32 = Self::find_fighters_dir("fighters_32");

            let is_tate = matrix_width < 48 || matrix_height > (matrix_width * 3) / 2;
            // In TATE mode (vertical, e.g. 32x128, 64x128), two fighters side-by-side need 32px sprites
            // unless the panel is exceptionally wide (>= 128).
            let target_dim = if is_tate {
                if matrix_width >= 128 {
                    64
                } else {
                    32
                }
            } else {
                matrix_height
            };
            let (preferred, fallback) = if target_dim >= 64 {
                (dir64, dir32)
            } else {
                (dir32, dir64)
            };

            let chosen_dir = preferred.or(fallback);
            if chosen_dir.is_none() {
                tracing::warn!(
                    "FighterEngine: No valid index.json found (looked in candidates for {}px panel). Are the fighter sprite assets deployed?",
                    target_dim
                );
                return;
            }

            let dir_path = chosen_dir.unwrap();
            let index = Self::load_index(&dir_path);

            if index.is_empty() {
                tracing::warn!("FighterEngine: Empty index.json in {}", dir_path.display());
                return;
            }

            let fighters: Vec<(String, FighterIndexMeta)> = index.into_iter().collect();
            if fighters.len() < 2 {
                tracing::warn!("FighterEngine: Not enough characters in index.json");
                return;
            }

            let mut rng = rand::thread_rng();

            let idx1 = rng.gen_range(0..fighters.len());
            let (name1, meta1) = fighters[idx1].clone();

            let h1 = if meta1.height > 0 {
                meta1.height as f32
            } else if (meta1.ground_y - meta1.head_y) > 5 {
                (meta1.ground_y - meta1.head_y) as f32
            } else {
                32.0
            };

            let valid_opponents: Vec<&(String, FighterIndexMeta)> = fighters
                .iter()
                .filter(|(name, meta)| {
                    if name == &name1 {
                        return false;
                    }
                    let h2 = if meta.height > 0 {
                        meta.height as f32
                    } else if (meta.ground_y - meta.head_y) > 5 {
                        (meta.ground_y - meta.head_y) as f32
                    } else {
                        32.0
                    };
                    // P2 must be same height or up to 20% smaller (never taller than P1)
                    h2 <= h1 && (h2 / h1) >= 0.80
                })
                .collect();

            let (name2, meta2) = if !valid_opponents.is_empty() {
                let idx2 = rng.gen_range(0..valid_opponents.len());
                (*valid_opponents[idx2]).clone()
            } else {
                // Find opponent smaller than or closest to P1
                let mut candidates: Vec<&(String, FighterIndexMeta)> =
                    fighters.iter().filter(|(name, _)| name != &name1).collect();
                candidates.sort_by(|(_, m_a), (_, m_b)| {
                    let h_a = if m_a.height > 0 {
                        m_a.height as f32
                    } else {
                        32.0
                    };
                    let h_b = if m_b.height > 0 {
                        m_b.height as f32
                    } else {
                        32.0
                    };
                    // Prioritize candidates <= h1, closest to h1
                    let score_a = if h_a <= h1 {
                        h1 - h_a
                    } else {
                        (h_a - h1) + 1000.0
                    };
                    let score_b = if h_b <= h1 {
                        h1 - h_b
                    } else {
                        (h_b - h1) + 1000.0
                    };
                    score_a
                        .partial_cmp(&score_b)
                        .unwrap_or(std::cmp::Ordering::Equal)
                });
                if !candidates.is_empty() {
                    (*candidates[0]).clone()
                } else {
                    fighters[0].clone()
                }
            };

            tracing::info!(
                "🥊 FighterEngine: Match -> [P1: {}] (H:{}) vs [P2: {}] (H:{}) from {}",
                name1,
                meta1.height,
                name2,
                meta2.height,
                dir_path.display()
            );

            let char1_dir = dir_path.join(&name1);
            let char2_dir = dir_path.join(&name2);

            let c1 = FighterChar::load_char(&char1_dir, meta1.clone());
            let c2 = FighterChar::load_char(&char2_dir, meta2.clone());
            if let (Some(c1), Some(c2)) = (c1, c2) {
                let is_32px = dir_path.to_string_lossy().contains("32");
                let (scale, y1, y2) = Self::compute_pair_placement(
                    matrix_width,
                    matrix_height,
                    is_32px,
                    &c1.meta,
                    &c2.meta,
                );

                let mut mirrored_c2 = c2.clone();
                for anim in mirrored_c2.anims.values_mut() {
                    for frame in &mut anim.frames {
                        let w = frame.width();
                        let h = frame.height();
                        let mut flipped = RgbImage::new(w, h);
                        for y in 0..h {
                            for x in 0..w {
                                flipped.put_pixel(w - 1 - x, y, *frame.get_pixel(x, y));
                            }
                        }
                        *frame = flipped;
                    }
                }

                let (p1_front, p1_back) = c1.compute_stand_bounds();
                let (p2_front, p2_back) = c2.compute_stand_bounds();

                let p1 = Player {
                    character: c1,
                    x: -(meta1.width as f32 * scale as f32),
                    y: y1,
                    state: "walk".to_string(),
                    frame_idx: 0,
                    last_f: now_ms(),
                    dead: false,
                    dir: 1.0,
                    scale,
                    front_extent: p1_front,
                    back_extent: p1_back,
                };

                let p2 = Player {
                    character: mirrored_c2,
                    x: matrix_width as f32,
                    y: y2,
                    state: "walk".to_string(),
                    frame_idx: 0,
                    last_f: now_ms(),
                    dead: false,
                    dir: -1.0,
                    scale,
                    front_extent: p2_front,
                    back_extent: p2_back,
                };

                let _ = tx.send((p1, p2));
            } else {
                tracing::warn!(
                    "FighterEngine: Skipping fight between {} and {} (failed safety limits or missing sprites)",
                    name1,
                    name2
                );
            }
        });
    }

    pub fn is_loading(&self) -> bool {
        self.loading
    }

    /// Advances the fight scheduler and polls the background sprite loader channel.
    /// Must be called every frame when the fighter overlay is enabled for the active slot,
    /// BEFORE checking `is_active()` to decide whether to render/composite.
    pub fn update(&mut self, mat_w: u32, mat_h: u32) {
        let now = now_ms();

        // Dynamically track display dimensions and handle dynamic rotation
        if mat_w != self.matrix_width || mat_h != self.matrix_height {
            self.matrix_width = mat_w;
            self.matrix_height = mat_h;
            if self.active {
                // Adjust ground Y for active fighters when geometry rotates dynamically
                if let (Some(ref mut p1), Some(ref mut p2)) = (&mut self.p1, &mut self.p2) {
                    let is_tate =
                        self.matrix_width < 48 || self.matrix_height > (self.matrix_width * 3) / 2;
                    let scale = p1.scale.max(1);
                    if is_tate {
                        let ground_y_screen = self.matrix_height as i32 - 1;
                        p1.y = ground_y_screen - (p1.character.meta.ground_y as i32 * scale);
                        p2.y = ground_y_screen - (p2.character.meta.ground_y as i32 * scale);
                    } else {
                        let y1 = (1 - p1.character.meta.head_y as i32) * scale;
                        let ground_y_screen = (1 - p1.character.meta.head_y as i32)
                            + (p1.character.meta.ground_y as i32 * scale);
                        p1.y = y1;
                        p2.y = ground_y_screen - (p2.character.meta.ground_y as i32 * scale);
                    }
                }
            }
        }

        if let Some(rx) = &self.rx {
            match rx.try_recv() {
                Ok((p1, p2)) => {
                    self.p1 = Some(p1);
                    self.p2 = Some(p2);
                    self.active = true;
                    self.loading = false;
                    self.rx = None;
                    self.last_move = now;
                    self.fight_end = 0;
                    self.faceoff_start = 0;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    tracing::error!(
                        "FighterEngine: background thread died or failed to load fighters"
                    );
                    self.loading = false;
                    self.active = false;
                    self.rx = None;
                    // Wait at least 10s before trying again to avoid spamming thread spawn
                    self.next_fight_time = now + (self.interval_sec as u128 * 1000).max(10000);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {} // Still loading
            }
        }

        // Trigger combat start
        if !self.active && !self.loading && now >= self.next_fight_time {
            self.init_fight(self.matrix_height, self.interval_sec);
        }
    }

    pub fn composite(&mut self, matrix: &mut dyn IDrawingSurface) {
        self.update(matrix.width(), matrix.height());
        if !self.active {
            return;
        }
        let now = now_ms();

        // Update animation frames
        let speed = self.speed_percent;
        if let Some(ref mut p1) = self.p1 {
            Self::update_anim(p1, now, speed);
        }
        if let Some(ref mut p2) = self.p2 {
            Self::update_anim(p2, now, speed);
        }

        // Movement & Instant Engagement Logic (Natural Arcade Momentum)
        if let (Some(ref mut p1), Some(ref mut p2)) = (&mut self.p1, &mut self.p2) {
            let is_tate =
                self.matrix_width < 48 || self.matrix_height > (self.matrix_width * 3) / 2;
            let scale = p1.scale.max(1) as f32;
            let gap = if is_tate {
                (2.0 * scale).max(1.0)
            } else if self.matrix_width >= 128 {
                4.0 * scale
            } else {
                3.0 * scale
            };
            let engage_dist = (p1.front_extent as f32 + p2.front_extent as f32) * scale + gap;
            let center_x = self.matrix_width as f32 / 2.0;

            let p1_target_x =
                center_x - (engage_dist / 2.0) - (p1.character.meta.origin_x as f32 * scale);
            let p2_target_x = center_x + (engage_dist / 2.0)
                - ((p2.character.meta.width as f32 - 1.0 - p2.character.meta.origin_x as f32)
                    * scale);

            if (p1.state == "walk" || p1.state == "stand")
                && (p2.state == "walk" || p2.state == "stand")
                && !p1.dead
                && !p2.dead
            {
                let step_interval = (30 * 100 / speed.clamp(25, 200)) as u128;
                let elapsed = now.saturating_sub(self.last_move);
                if elapsed >= step_interval {
                    let steps = (elapsed / step_interval) as f32;
                    self.last_move += (steps as u128) * step_interval;

                    let step = (1.0 * scale).max(1.0);
                    if p1.x < p1_target_x {
                        p1.x = (p1.x + steps * step).min(p1_target_x);
                    }
                    if p2.x > p2_target_x {
                        p2.x = (p2.x - steps * step).max(p2_target_x);
                    }
                }

                // Switch to standing idle stance when reached center target (waiting for opponent)
                if p1.x >= p1_target_x && p1.state == "walk" {
                    p1.state = "stand".to_string();
                    p1.frame_idx = 0;
                    p1.last_f = now;
                }
                if p2.x <= p2_target_x && p2.state == "walk" {
                    p2.state = "stand".to_string();
                    p2.frame_idx = 0;
                    p2.last_f = now;
                }

                // Check if both combatants reached their center target and are facing each other
                let p1_ready = p1.x >= p1_target_x;
                let p2_ready = p2.x <= p2_target_x;

                if p1_ready && p2_ready {
                    if self.faceoff_start == 0 {
                        self.faceoff_start = now;
                    }

                    let faceoff_duration = (350 * 100 / speed.clamp(25, 200)) as u128;
                    if now.saturating_sub(self.faceoff_start) >= faceoff_duration {
                        // Strike triggers after both fighters have met and stood face-to-face!
                        let mut rng = rand::thread_rng();
                        let p1_attacks = rng.gen_bool(0.5);

                        let (attacker, target) = if p1_attacks {
                            (&mut *p1, &mut *p2)
                        } else {
                            (&mut *p2, &mut *p1)
                        };

                        let mut atk_state = "attack".to_string();
                        let mut tgt_state = "hit".to_string();

                        let r: f32 = rng.gen();
                        if attacker.character.meta.has_super && r < 0.50 {
                            let supers: Vec<String> = attacker
                                .character
                                .anims
                                .keys()
                                .filter(|k| k.starts_with("super"))
                                .cloned()
                                .collect();
                            if !supers.is_empty() {
                                atk_state = supers[rng.gen_range(0..supers.len())].clone();
                                tgt_state = if target.character.anims.contains_key("fall") {
                                    "fall".to_string()
                                } else {
                                    "hit".to_string()
                                };
                            }
                        } else if attacker.character.meta.has_special && r < 0.80 {
                            let specials: Vec<String> = attacker
                                .character
                                .anims
                                .keys()
                                .filter(|k| k.starts_with("special"))
                                .cloned()
                                .collect();
                            if !specials.is_empty() {
                                atk_state = specials[rng.gen_range(0..specials.len())].clone();
                                tgt_state = if target.character.anims.contains_key("fall") {
                                    "fall".to_string()
                                } else {
                                    "hit".to_string()
                                };
                            }
                        }

                        attacker.state = atk_state;
                        target.state = tgt_state;

                        attacker.frame_idx = 0;
                        target.frame_idx = 0;
                        attacker.last_f = now;
                        target.last_f = now;
                    }
                }
            }

            let move_amt = 2.0 * scale;
            if p1.state == "fall" {
                p1.x += p1.dir * -move_amt;
            }
            if p2.state == "fall" {
                p2.x += p2.dir * -move_amt;
            }

            if self.fight_end == 0 && (p1.dead || p2.dead) {
                self.fight_end = now;
            }

            if self.fight_end > 0 && now.saturating_sub(self.fight_end) > 3000 {
                self.active = false;
                self.p1 = None;
                self.p2 = None;
                self.faceoff_start = 0;
                self.next_fight_time = now + (self.interval_sec as u128 * 1000);
                crate::core::memory::trim_heap();
            }
        }

        // Draw players (loser behind, winner in front)
        if let (Some(p1), Some(p2)) = (&self.p1, &self.p2) {
            if p1.dead || p1.state == "hit" || p1.state == "fall" {
                Self::draw_player(matrix, p1);
                Self::draw_player(matrix, p2);
            } else {
                Self::draw_player(matrix, p2);
                Self::draw_player(matrix, p1);
            }
        }

        // Draw Health Bars & VS HUD
        let screen_w = matrix.width() as i32;
        let screen_h = matrix.height() as i32;
        let is_tate = screen_w < 48 || screen_h > (screen_w * 3) / 2;

        // In vertical (Tate) mode, only display HUD on 64px wide (e.g. 64x256) screens.
        // In 32x128 (and narrower), do not display health bars or sprite names.
        // In horizontal mode, display on screen_h >= 32.
        let show_hud = if is_tate {
            screen_w >= 64
        } else {
            screen_h >= 32
        };

        if show_hud {
            let bar_w = 20.min((screen_w - 16) / 2);

            if let (Some(p1), Some(p2)) = (&self.p1, &self.p2) {
                // P1 Health Bar (Left)
                let p1_col = if p1.state == "ko" || p1.dead {
                    (180, 20, 20)
                } else {
                    (30, 220, 60)
                };
                for x in 2..(2 + bar_w) {
                    matrix.set_pixel(x, 2, 50, 50, 60);
                    matrix.set_pixel(x, 5, 50, 50, 60);
                }
                for y in 2..=5 {
                    matrix.set_pixel(2, y, 50, 50, 60);
                    matrix.set_pixel(1 + bar_w, y, 50, 50, 60);
                }
                let fill1_w = if p1.state == "ko" || p1.dead {
                    1
                } else {
                    bar_w - 2
                };
                for x in 3..(3 + fill1_w) {
                    matrix.set_pixel(x, 3, p1_col.0, p1_col.1, p1_col.2);
                    matrix.set_pixel(x, 4, p1_col.0, p1_col.1, p1_col.2);
                }

                // VS Indicator (Center)
                let vs_x = screen_w / 2 - 1;
                matrix.set_pixel(vs_x, 3, 255, 60, 60);
                matrix.set_pixel(vs_x + 1, 3, 255, 60, 60);
                matrix.set_pixel(vs_x, 4, 255, 220, 0);
                matrix.set_pixel(vs_x + 1, 4, 255, 220, 0);

                // P2 Health Bar (Right)
                let p2_col = if p2.state == "ko" || p2.dead {
                    (180, 20, 20)
                } else {
                    (30, 220, 60)
                };
                let p2_bar_x = screen_w - 2 - bar_w;
                for x in p2_bar_x..(p2_bar_x + bar_w) {
                    matrix.set_pixel(x, 2, 50, 50, 60);
                    matrix.set_pixel(x, 5, 50, 50, 60);
                }
                for y in 2..=5 {
                    matrix.set_pixel(p2_bar_x, y, 50, 50, 60);
                    matrix.set_pixel(p2_bar_x + bar_w - 1, y, 50, 50, 60);
                }
                let fill2_w = if p2.state == "ko" || p2.dead {
                    1
                } else {
                    bar_w - 2
                };
                for x in (p2_bar_x + 1)..(p2_bar_x + 1 + fill2_w) {
                    matrix.set_pixel(x, 3, p2_col.0, p2_col.1, p2_col.2);
                    matrix.set_pixel(x, 4, p2_col.0, p2_col.1, p2_col.2);
                }

                // Draw MUGEN arcade fighter tags under their respective health bars:
                // Only on tall 64x256 screens (is_tate && screen_w >= 64 && screen_h >= 200) or high horizontal (screen_h >= 64)
                let show_tags =
                    (is_tate && screen_w >= 64 && screen_h >= 200) || (!is_tate && screen_h >= 64);
                if show_tags {
                    let p1_tag: String = p1
                        .character
                        .name
                        .chars()
                        .take(3)
                        .collect::<String>()
                        .to_uppercase();
                    let p2_tag: String = p2
                        .character
                        .name
                        .chars()
                        .take(3)
                        .collect::<String>()
                        .to_uppercase();

                    // P1 tag aligned on the left directly under P1 bar
                    self.base_renderer.render_text(
                        matrix,
                        &p1_tag,
                        -1,
                        1,
                        2,
                        8,
                        Some((255, 215, 0)),
                        None,
                    );

                    // P2 tag aligned on the right directly under P2 bar
                    let p2_tag_w = p2_tag.len() as i32 * 6 - 1;
                    let p2_tag_x = screen_w - 2 - p2_tag_w;
                    self.base_renderer.render_text(
                        matrix,
                        &p2_tag,
                        -1,
                        1,
                        p2_tag_x,
                        8,
                        Some((0, 200, 255)),
                        None,
                    );
                }
            }
        }
    }

    fn update_anim(p: &mut Player, now: u128, speed_percent: u32) {
        if let Some(anim) = p.character.get_sprite(&p.state) {
            let raw_delay =
                anim.delays[p.frame_idx.min(anim.delays.len().saturating_sub(1))] as u128;
            let mut delay = (raw_delay * 100) / (speed_percent.clamp(25, 200) as u128);
            if p.state != "stand" && p.state != "win" && p.state != "walk" {
                // Snappy combat strikes while maintaining legible animation timing
                delay = (delay * 9) / 10;
                let min_combat = (40 * 100) / (speed_percent.clamp(25, 200) as u128);
                if delay < min_combat {
                    delay = min_combat;
                }
            } else {
                // Natural pacing for walk, stand, and victory poses
                let min_idle = (50 * 100) / (speed_percent.clamp(25, 200) as u128);
                if delay < min_idle {
                    delay = min_idle;
                }
            }

            if now.saturating_sub(p.last_f) >= delay {
                p.frame_idx += 1;
                p.last_f = now;

                if p.frame_idx >= anim.frames.len() {
                    let s = p.state.as_str();
                    if s == "walk" || s == "stand" {
                        p.frame_idx = 0;
                    } else if s.starts_with("attack")
                        || s.starts_with("special")
                        || s.starts_with("super")
                    {
                        p.state = "win".to_string();
                        p.frame_idx = 0;
                    } else if s == "hit" || s == "fall" {
                        p.frame_idx = anim.frames.len().saturating_sub(1);
                        p.dead = true;
                    } else if s == "win" {
                        p.frame_idx = anim.frames.len().saturating_sub(1);
                    }
                }

                if p.state.starts_with("special") || p.state.starts_with("super") {
                    p.x += p.dir * (1.0 * speed_percent as f32 / 100.0);
                }
            }
        }
    }

    fn draw_player(matrix: &mut dyn IDrawingSurface, p: &Player) {
        if let Some(sprite) = p.character.get_sprite(&p.state) {
            let frame = &sprite.frames[p.frame_idx.min(sprite.frames.len().saturating_sub(1))];
            let start_x = p.x as i32;
            let start_y = p.y;

            let w = frame.width() as i32;
            let h = frame.height() as i32;
            let mat_w = matrix.width() as i32;
            let mat_h = matrix.height() as i32;
            let scale = p.scale.max(1);

            for y in 0..h {
                for x in 0..w {
                    let px = frame.get_pixel(x as u32, y as u32);
                    if px[0] > 0 || px[1] > 0 || px[2] > 0 {
                        for dy in 0..scale {
                            for dx in 0..scale {
                                let draw_x = start_x + (x * scale) + dx;
                                let draw_y = start_y + (y * scale) + dy;
                                if draw_x >= 0 && draw_x < mat_w && draw_y >= 0 && draw_y < mat_h {
                                    matrix.set_pixel(draw_x, draw_y, px[0], px[1], px[2]);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fighter_index_parsing() {
        let json = r#"{
            "test_char": {
                "height": 144,
                "ground_y": 126,
                "head_y": -30,
                "origin_x": -15,
                "width": 211,
                "has_special": true,
                "has_super": false
            }
        }"#;

        let parsed: Result<HashMap<String, FighterIndexMeta>, _> = serde_json::from_str(json);
        assert!(parsed.is_ok());
        let map = parsed.unwrap();

        let meta = map.get("test_char").unwrap();
        assert_eq!(meta.head_y, -30);
        assert_eq!(meta.origin_x, -15);
        assert_eq!(meta.has_special, true);
        assert_eq!(meta.has_super, false);
    }

    #[test]
    fn test_fighter_4x3_head_safe_overflow_vs_floor_anchor() {
        // Real fighters_64 metrics from ArcadeMatrix-Assets:
        // Chun-Li: stand_h = 117 - 60 = 57px (shorter than 96px)
        let chunli = FighterIndexMeta {
            height: 58,
            ground_y: 117,
            head_y: 60,
            origin_x: 47,
            width: 106,
            has_special: true,
            has_super: true,
        };
        // Haohmaru: stand_h = 111 - 48 = 63px (shorter than 96px)
        let haohmaru = FighterIndexMeta {
            height: 64,
            ground_y: 111,
            head_y: 48,
            origin_x: 45,
            width: 105,
            has_special: true,
            has_super: true,
        };
        // Gouki: stand_h = 121 - 13 = 108px (EXCEEDS 128x96 vertical resolution!)
        let gouki = FighterIndexMeta {
            height: 111,
            ground_y: 121,
            head_y: 13,
            origin_x: 53,
            width: 125,
            has_special: true,
            has_super: true,
        };
        // Bison: stand_h = 121 - 17 = 104px (also exceeds 128x96)
        let bison = FighterIndexMeta {
            height: 108,
            ground_y: 121,
            head_y: 17,
            origin_x: 60,
            width: 181,
            has_special: true,
            has_super: true,
        };

        // 1. Shorter sprites on 128x96: stand cleanly on floor y = 95, heads well inside [2..95]
        let (scale, y1, y2) =
            FighterEngine::compute_pair_placement(128, 96, false, &haohmaru, &chunli);
        assert_eq!(scale, 1);
        assert_eq!(y1 + haohmaru.ground_y, 95);
        assert_eq!(y2 + chunli.ground_y, 95);
        assert!(y1 + haohmaru.head_y >= 2);
        assert!(y2 + chunli.head_y >= 2);

        // 2. Taller sprites on 128x96 (Gouki 108px > 96px):
        // Ground drops to 110 (> 95) so Gouki's head stays at y = 2 (walk-bob safe!),
        // both fighters share the exact same imaginary off-screen ground line, and ankles crop below y = 95.
        let (scale, y1, y2) = FighterEngine::compute_pair_placement(128, 96, false, &gouki, &bison);
        assert_eq!(scale, 1);
        assert_eq!(y1 + gouki.head_y, 2, "Tallest head must sit 2px below top");
        assert_eq!(y2 + bison.head_y, 6);
        assert_eq!(
            y1 + gouki.ground_y,
            y2 + bison.ground_y,
            "Both fighters must share the exact same imaginary off-screen ground line"
        );
        assert_eq!(y1 + gouki.ground_y, 110);

        // 3. Multiples (96x72 and 256x192 at 1x): never decapitates when sprite exceeds height
        let (scale_72, y1_72, _) =
            FighterEngine::compute_pair_placement(96, 72, false, &gouki, &chunli);
        assert_eq!(scale_72, 1);
        assert_eq!(y1_72 + gouki.head_y, 2);

        let (scale_192, y1_192, y2_192) =
            FighterEngine::compute_pair_placement(256, 192, false, &gouki, &bison);
        assert_eq!(scale_192, 2);
        assert_eq!(y1_192 + gouki.head_y * scale_192, 4);
        assert_eq!(
            y1_192 + gouki.ground_y * scale_192,
            y2_192 + bison.ground_y * scale_192
        );

        // 4. Strict zero-regression on 128x32 and 256x64 (exact legacy formulas preserved)
        let (s_32, y1_32, y2_32) =
            FighterEngine::compute_pair_placement(128, 32, true, &gouki, &bison);
        assert_eq!(s_32, 1);
        assert_eq!(y1_32, 1 - gouki.head_y);
        assert_eq!(y2_32, (1 - gouki.head_y) + gouki.ground_y - bison.ground_y);

        let (s_64, y1_64, y2_64) =
            FighterEngine::compute_pair_placement(256, 64, false, &gouki, &bison);
        assert_eq!(s_64, 1);
        assert_eq!(y1_64, 1 - gouki.head_y);
        assert_eq!(y2_64, (1 - gouki.head_y) + gouki.ground_y - bison.ground_y);
    }
}
