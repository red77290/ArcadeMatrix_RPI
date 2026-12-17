//! Dual-Mode Vintage Arcade Sign Engine (`sign` & `sign_preempt`).
//!
//! - **Rotation Mode (`sign`)**: Multi-instance schema-driven engine (`16` `ConfigField`s) allowing
//!   users to schedule multiple independent vector sign presets or category playlists in rotation.
//! - **Max-Priority Live Preemption Mode (`sign_preempt`, `DisplaySourceId::SignPreempt = 95`)**:
//!   Dedicated live HUB75 DMD controller backed by lock-free `ArcSwap<SignLiveSnapshot>` so WebUI
//!   controls (`POST /api/signs/preempt`, `POST /api/signs/live`) adjust 60 FPS light physics,
//!   monolithic 3D extrusion depth, angles, starter ballast ignition, and carousel with **zero
//!   heap allocations and zero locks** on the H-Core `matrix-render` thread.

use crate::core::engine_contract::{
    Capabilities, ConfigField, ConfigOption, ConfigSchema, ConfigType, Engine, EngineConfig,
    EngineContext, EngineDescriptor, EngineError, EngineMetadata, Requirements, ValidationPolicy,
};
use crate::core::registry::ENGINES;
use crate::core::types::DisplayGeometry;
use crate::engines::builtin_signs::BUILTIN_VSG_SIGNS;
use crate::engines::renderers::sign_vector::{
    decode_vsg_binary, render_vsg_vector_frame, validate_vsg_header_and_crc, DecodedVsgSign,
    SignMode3D, SignPhysicsParams, SignWheelMode, VsgFrameWorkspace, SIGN_LAYER_BODY,
    SIGN_LAYER_BOX, SIGN_LAYER_FIBER, SIGN_LAYER_NEON, SIGN_LAYER_SWEEP, VSG_MAX_FILE_BYTES,
};
use arc_swap::ArcSwap;
use linkme::distributed_slice;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Instant;

pub const SIGNS_DIR: &str = "signs";

#[derive(Debug, Clone, Serialize)]
pub struct SignCatalogItem {
    pub id: String,
    pub category: String,
    pub tags: String,
    pub label: String,
    pub bytes: usize,
    #[serde(rename = "fromSd")]
    pub from_sd: bool,
}

#[derive(Debug, Clone)]
pub struct DecodedSignScene {
    pub resolved_id: String,
    pub category: String,
    pub primary: DecodedVsgSign,
    pub neighbors: Vec<DecodedVsgSign>,
    /// Face index mapping for 4-face Cube4 mode (`0` = primary, `1..=3` = `neighbors[m-1]`).
    pub face_map: [usize; 4],
}

impl Default for DecodedSignScene {
    fn default() -> Self {
        Self {
            resolved_id: String::new(),
            category: String::new(),
            primary: DecodedVsgSign::default(),
            neighbors: Vec::new(),
            face_map: [0, 0, 0, 0],
        }
    }
}

impl DecodedSignScene {
    #[inline]
    pub fn cube_faces(&self) -> [&DecodedVsgSign; 4] {
        let resolve = |idx: usize| -> &DecodedVsgSign {
            if idx == 0 {
                &self.primary
            } else {
                self.neighbors.get(idx - 1).unwrap_or(&self.primary)
            }
        };
        [
            resolve(self.face_map[0]),
            resolve(self.face_map[1]),
            resolve(self.face_map[2]),
            resolve(self.face_map[3]),
        ]
    }
}

#[derive(Debug, Clone)]
pub struct SignLiveSnapshot {
    pub pinned: bool,
    pub carousel: bool,
    pub carousel_interval_sec: u16,
    pub requested_id: String,
    pub cube_ids: Vec<String>,
    pub physics: SignPhysicsParams,
    pub ignite_seq: u32,
    pub request_seq: u32,
    pub scene: Arc<DecodedSignScene>,
}

impl Default for SignLiveSnapshot {
    fn default() -> Self {
        let default_id = BUILTIN_VSG_SIGNS
            .first()
            .map(|b| b.id)
            .unwrap_or("mikado_neon");
        let scene = load_decoded_scene(default_id, 1).unwrap_or_default();
        Self {
            pinned: false,
            carousel: false,
            carousel_interval_sec: 8,
            requested_id: default_id.to_string(),
            cube_ids: Vec::new(),
            physics: SignPhysicsParams::default(),
            ignite_seq: 1,
            request_seq: 0,
            scene: Arc::new(scene),
        }
    }
}

fn sanitize_cube_ids(raw: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(4);
    for item in raw.iter().take(4) {
        let clean = sanitize_sign_slug(item);
        if clean.is_empty() {
            continue;
        }
        if !out
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(&clean))
        {
            out.push(clean);
        }
    }
    out
}

const SIGN_STATE_FILE: &str = "state.json";
const SIGN_STATE_TMP_FILE: &str = "_state.tmp";

fn default_carousel_interval_sec() -> u16 {
    8
}
fn default_fiber_speed() -> f32 {
    1.10
}
fn default_neon_glow() -> f32 {
    1.05
}
fn default_speed_3d() -> f32 {
    1.00
}
fn default_depth_3d() -> f32 {
    1.00
}
fn default_gas_flicker() -> f32 {
    0.20
}
fn default_led_bloom() -> f32 {
    0.25
}
fn default_core_intensity() -> f32 {
    1.00
}
fn default_layer_mask() -> u8 {
    crate::engines::renderers::sign_vector::SIGN_LAYERS_ALL
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedSignState {
    #[serde(default)]
    pinned: bool,
    #[serde(default)]
    carousel: bool,
    #[serde(default = "default_carousel_interval_sec")]
    carousel_interval_sec: u16,
    #[serde(default)]
    requested_id: String,
    #[serde(default)]
    cube_ids: Vec<String>,
    #[serde(default)]
    mode3d: String,
    #[serde(default)]
    wheel_palette: String,
    #[serde(default)]
    double_sided: bool,
    #[serde(default = "default_fiber_speed")]
    fiber_speed: f32,
    #[serde(default = "default_neon_glow")]
    neon_glow: f32,
    #[serde(default = "default_speed_3d")]
    speed_3d: f32,
    #[serde(default = "default_depth_3d")]
    depth_3d: f32,
    #[serde(default = "default_gas_flicker")]
    gas_flicker: f32,
    #[serde(default = "default_led_bloom")]
    led_bloom: f32,
    #[serde(default = "default_core_intensity")]
    core_intensity: f32,
    #[serde(default)]
    yaw_offset: f32,
    #[serde(default)]
    pitch_offset: f32,
    #[serde(default = "default_layer_mask")]
    layer_mask: u8,
}

impl PersistedSignState {
    fn from_snapshot(snap: &SignLiveSnapshot) -> Self {
        let p = &snap.physics;
        Self {
            pinned: snap.pinned,
            carousel: snap.carousel,
            carousel_interval_sec: snap.carousel_interval_sec.max(3),
            requested_id: snap.requested_id.clone(),
            cube_ids: snap.cube_ids.clone(),
            mode3d: p.mode3d.as_str().to_string(),
            wheel_palette: p.wheel_override.as_str().to_string(),
            double_sided: p.double_sided,
            fiber_speed: p.fiber_speed,
            neon_glow: p.neon_glow,
            speed_3d: p.speed_3d,
            depth_3d: p.depth_3d,
            gas_flicker: p.gas_flicker,
            led_bloom: p.led_bloom,
            core_intensity: p.core_intensity,
            yaw_offset: p.yaw_offset,
            pitch_offset: p.pitch_offset,
            layer_mask: p.layer_mask,
        }
    }

    fn into_snapshot(self) -> SignLiveSnapshot {
        let mut snap = SignLiveSnapshot::default();
        snap.carousel = self.carousel;
        snap.carousel_interval_sec = self.carousel_interval_sec.max(3);
        let req = self.requested_id.trim();
        if !req.is_empty() {
            snap.requested_id = req.to_string();
        }
        snap.cube_ids = sanitize_cube_ids(&self.cube_ids);
        snap.physics = SignPhysicsParams {
            mode3d: SignMode3D::from_str_opt(&self.mode3d),
            wheel_override: SignWheelMode::from_str_opt(&self.wheel_palette),
            fiber_speed: self.fiber_speed.clamp(0.0, 3.0),
            neon_glow: self.neon_glow.clamp(0.0, 2.2),
            speed_3d: self.speed_3d.clamp(0.0, 2.5),
            depth_3d: self.depth_3d.clamp(0.15, 2.2),
            gas_flicker: self.gas_flicker.clamp(0.0, 1.0),
            led_bloom: self.led_bloom.clamp(0.0, 1.0),
            core_intensity: self.core_intensity.clamp(0.5, 1.6),
            yaw_offset: self.yaw_offset.clamp(-3.15, 3.15),
            pitch_offset: self.pitch_offset.clamp(-0.68, 0.68),
            layer_mask: self.layer_mask & crate::engines::renderers::sign_vector::SIGN_LAYERS_ALL,
            double_sided: self.double_sided,
        };
        if self.pinned {
            let cube_slice =
                if snap.physics.mode3d == SignMode3D::Cube4 && !snap.cube_ids.is_empty() {
                    Some(snap.cube_ids.as_slice())
                } else {
                    None
                };
            if let Some(sc) = load_decoded_scene_with_cube(&snap.requested_id, 1, cube_slice) {
                snap.scene = Arc::new(sc);
                snap.pinned = true;
                snap.request_seq = 1;
            }
        }
        snap
    }
}

fn save_snapshot_to_path(snap: &SignLiveSnapshot, path: &Path) -> bool {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let payload = match serde_json::to_vec_pretty(&PersistedSignState::from_snapshot(snap)) {
        Ok(b) => b,
        Err(_) => return false,
    };
    let tmp = path.with_file_name(SIGN_STATE_TMP_FILE);
    if std::fs::write(&tmp, &payload).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return false;
    }
    if std::fs::rename(&tmp, path).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return false;
    }
    true
}

fn load_snapshot_from_path(path: &Path) -> Option<SignLiveSnapshot> {
    let raw = std::fs::read(path).ok()?;
    let state: PersistedSignState = serde_json::from_slice(&raw).ok()?;
    Some(state.into_snapshot())
}

pub struct SignPreemptController {
    live: ArcSwap<SignLiveSnapshot>,
    writer_lock: Mutex<(u32, Instant, Option<String>)>, // (carousel_salt, last_carousel_step, carousel_tag_filter)
}

impl SignPreemptController {
    fn new() -> Self {
        #[cfg(not(test))]
        let initial =
            load_snapshot_from_path(&signs_directory().join(SIGN_STATE_FILE)).unwrap_or_default();
        #[cfg(test)]
        let initial = SignLiveSnapshot::default();
        let initial_filter = if initial.requested_id.len() > 4
            && initial.requested_id[..4].eq_ignore_ascii_case("cat_")
        {
            let tag = sanitize_sign_slug(&initial.requested_id[4..]);
            if tag.is_empty() {
                None
            } else {
                Some(tag)
            }
        } else {
            None
        };
        Self {
            live: ArcSwap::from_pointee(initial),
            writer_lock: Mutex::new((1, Instant::now(), initial_filter)),
        }
    }

    pub fn global() -> &'static Self {
        static INSTANCE: OnceLock<SignPreemptController> = OnceLock::new();
        INSTANCE.get_or_init(Self::new)
    }

    /// Atomically persists the global Vintage Signs live configuration to `signs/state.json`
    /// so physics, 3D mode, Double-Sided, Cube 4 faces, and pinned sign survive reboots.
    pub fn save_persisted_state(&self) {
        #[cfg(not(test))]
        {
            let snap = self.live.load_full();
            let path = signs_directory().join(SIGN_STATE_FILE);
            if !save_snapshot_to_path(&snap, &path) {
                tracing::warn!("Failed to persist Vintage Signs state to {:?}", path);
            }
        }
    }

    /// Wait-free, zero-allocation snapshot load for the H-Core `matrix-render` thread.
    #[inline]
    pub fn load_snapshot(&self) -> arc_swap::Guard<Arc<SignLiveSnapshot>> {
        self.live.load()
    }

    pub fn pin_sign(
        &self,
        slug_or_filter: Option<&str>,
        optional_physics: Option<SignPhysicsParams>,
        carousel_override: Option<bool>,
        custom_cube_ids: Option<&[String]>,
    ) -> bool {
        let mut guard = self.writer_lock.lock();
        guard.0 = guard.0.wrapping_add(1);
        let salt = guard.0;

        let prev = self.live.load_full();
        let mut next = (*prev).clone();
        if let Some(ids) = custom_cube_ids {
            next.cube_ids = sanitize_cube_ids(ids);
        }

        let target = slug_or_filter
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&prev.requested_id);
        let eff_mode = optional_physics
            .map(|p| p.mode3d)
            .unwrap_or(next.physics.mode3d);
        let cube_slice = if eff_mode == SignMode3D::Cube4 && !next.cube_ids.is_empty() {
            Some(next.cube_ids.as_slice())
        } else {
            None
        };

        let scene = match load_decoded_scene_with_cube(target, salt, cube_slice) {
            Some(sc) => sc,
            None => return false,
        };

        next.pinned = true;
        next.requested_id = target.to_string();
        guard.2 = if target.len() > 4 && target[..4].eq_ignore_ascii_case("cat_") {
            let tg = sanitize_sign_slug(&target[4..]);
            if tg.is_empty() {
                None
            } else {
                Some(tg)
            }
        } else {
            None
        };
        if let Some(p) = optional_physics {
            next.physics = p;
        }
        if let Some(car) = carousel_override {
            next.carousel = car;
        }
        next.ignite_seq = next.ignite_seq.wrapping_add(1);
        next.request_seq = next.request_seq.wrapping_add(1);
        if next.request_seq == 0 {
            next.request_seq = 1;
        }
        next.scene = Arc::new(scene);
        guard.1 = Instant::now();
        self.live.store(Arc::new(next));
        true
    }

    pub fn unpin(&self) {
        let _guard = self.writer_lock.lock();
        let prev = self.live.load_full();
        let mut next = (*prev).clone();
        next.pinned = false;
        next.carousel = false;
        self.live.store(Arc::new(next));
    }

    pub fn update_live_physics(
        &self,
        physics: SignPhysicsParams,
        trigger_ignite: bool,
        carousel_toggle: Option<bool>,
        custom_cube_ids: Option<&[String]>,
    ) {
        let mut guard = self.writer_lock.lock();
        let prev = self.live.load_full();
        let mut next = (*prev).clone();
        let mode_switched_to_cube =
            next.physics.mode3d != SignMode3D::Cube4 && physics.mode3d == SignMode3D::Cube4;
        let mut cube_changed = false;
        if let Some(ids) = custom_cube_ids {
            let clean = sanitize_cube_ids(ids);
            if clean != next.cube_ids {
                next.cube_ids = clean;
                cube_changed = true;
            }
        }
        next.physics = physics;
        if trigger_ignite {
            next.ignite_seq = next.ignite_seq.wrapping_add(1);
        }
        if let Some(car) = carousel_toggle {
            next.carousel = car;
            if car {
                guard.1 = Instant::now();
            }
        }

        if next.pinned
            && physics.mode3d == SignMode3D::Cube4
            && (cube_changed || mode_switched_to_cube)
        {
            guard.0 = guard.0.wrapping_add(1);
            let salt = guard.0;
            let target = if !next.scene.resolved_id.is_empty() {
                next.scene.resolved_id.as_str()
            } else {
                next.requested_id.as_str()
            };
            let cube_slice = if !next.cube_ids.is_empty() {
                Some(next.cube_ids.as_slice())
            } else {
                None
            };
            if let Some(sc) = load_decoded_scene_with_cube(target, salt, cube_slice) {
                next.scene = Arc::new(sc);
            }
        }

        self.live.store(Arc::new(next));
    }

    pub fn reload_active_if_matching(&self, slug: &str) {
        let cur = self.live.load_full();
        if cur.pinned
            && (cur.requested_id.eq_ignore_ascii_case(slug)
                || cur.cube_ids.iter().any(|c| c.eq_ignore_ascii_case(slug)))
        {
            let _ = self.pin_sign(Some(slug), None, None, None);
        }
    }

    /// Invoked from a background/API timer or non-allocating check to advance carousel if due.
    pub fn advance_carousel_if_due(&self) {
        let cur = self.live.load();
        if !cur.pinned || !cur.carousel {
            return;
        }
        let interval = std::time::Duration::from_secs(cur.carousel_interval_sec.max(3) as u64);
        let mut guard = match self.writer_lock.try_lock() {
            Some(g) => g,
            None => return,
        };
        if guard.1.elapsed() < interval {
            return;
        }
        guard.1 = Instant::now();
        guard.0 = guard.0.wrapping_add(1);
        let salt = guard.0;

        let all_items = list_sign_catalog();
        let filtered: Vec<SignCatalogItem> = match guard.2.as_deref() {
            Some(tag) => {
                let m: Vec<SignCatalogItem> = all_items
                    .iter()
                    .filter(|it| tags_contain(&it.tags, tag))
                    .cloned()
                    .collect();
                if m.is_empty() {
                    all_items
                } else {
                    m
                }
            }
            None => all_items,
        };
        if filtered.is_empty() {
            return;
        }
        let prev = self.live.load_full();
        let current_resolved = &prev.scene.resolved_id;
        let mut idx = 0usize;
        for (i, it) in filtered.iter().enumerate() {
            if it.id.eq_ignore_ascii_case(current_resolved) {
                idx = (i + 1) % filtered.len();
                break;
            }
        }
        let cube_slice = if prev.physics.mode3d == SignMode3D::Cube4 && !prev.cube_ids.is_empty() {
            Some(prev.cube_ids.as_slice())
        } else {
            None
        };
        if let Some(scene) = load_decoded_scene_with_cube(&filtered[idx].id, salt, cube_slice) {
            let mut next = (*prev).clone();
            next.requested_id = filtered[idx].id.clone();
            next.ignite_seq = next.ignite_seq.wrapping_add(1);
            next.scene = Arc::new(scene);
            self.live.store(Arc::new(next));
        }
    }
}

pub const SIGN_TAGS_FILE: &str = "_tags.tsv";
const SIGN_TAGS_TMP_FILE: &str = "_tags.tmp";

pub fn sanitize_sign_slug(raw: &str) -> String {
    let mut s = raw.trim();
    if s.len() > 4 && s[s.len() - 4..].eq_ignore_ascii_case(".vsg") {
        s = &s[..s.len() - 4];
    }
    let mut out = String::with_capacity(48);
    let mut prev_sep = true;
    for ch in s.chars() {
        if out.len() >= 47 {
            break;
        }
        let c = ch.to_ascii_lowercase();
        if c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' {
            out.push(c);
            prev_sep = false;
        } else if matches!(c, '_' | ' ' | '.' | '\'' | '/' | '&') && !prev_sep {
            out.push('_');
            prev_sep = true;
        }
    }
    while out.ends_with('_') || out.ends_with('-') {
        out.pop();
    }
    out
}

pub fn sanitize_sign_label(raw: &str) -> String {
    let mut out = String::with_capacity(40);
    let mut leading = true;
    for ch in raw.chars() {
        if out.chars().count() >= 39 {
            break;
        }
        if ch.is_control() || ch == '"' || ch == '\\' || ch == '\t' {
            continue;
        }
        if leading && ch == ' ' {
            continue;
        }
        leading = false;
        out.push(ch);
    }
    out.trim_end().to_string()
}

pub fn sanitize_sign_tags(raw: &str) -> String {
    let mut tokens: Vec<String> = Vec::new();
    for part in raw.split(|c| c == ',' || c == ';' || c == '\r' || c == '\n') {
        let mut tok = String::with_capacity(16);
        for ch in part.trim().chars() {
            if tok.len() >= 15 {
                break;
            }
            let c = ch.to_ascii_lowercase();
            if c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-' {
                tok.push(c);
            } else if c == ' ' && !tok.is_empty() && !tok.ends_with('_') {
                tok.push('_');
            }
        }
        while tok.ends_with('_') || tok.ends_with('-') {
            tok.pop();
        }
        if !tok.is_empty() && !tokens.iter().any(|t| t.eq_ignore_ascii_case(&tok)) {
            tokens.push(tok);
        }
    }
    let mut out = String::new();
    for tok in tokens {
        let add_len = if out.is_empty() { 0 } else { 1 } + tok.len();
        if out.len() + add_len > 47 {
            break;
        }
        if !out.is_empty() {
            out.push(',');
        }
        out.push_str(&tok);
    }
    out
}

pub fn tags_contain(tags_csv: &str, target: &str) -> bool {
    let needle = target.trim();
    if needle.is_empty() {
        return false;
    }
    tags_csv
        .split(',')
        .any(|tok| tok.trim().eq_ignore_ascii_case(needle))
}

pub fn first_tag(tags_csv: &str) -> String {
    tags_csv
        .split(',')
        .map(str::trim)
        .find(|t| !t.is_empty())
        .unwrap_or("custom")
        .to_string()
}

pub fn lookup_sign_meta_in_tsv(tsv: &str, slug: &str) -> Option<(String, String)> {
    if slug.is_empty() {
        return None;
    }
    for raw_line in tsv.lines() {
        let line = raw_line.trim_end_matches(&['\r', '\n'][..]);
        let mut cols = line.split('\t');
        let Some(id) = cols.next() else { continue };
        if !id.eq_ignore_ascii_case(slug) {
            continue;
        }
        let col2 = cols.next().unwrap_or("");
        if let Some(col3) = cols.next() {
            return Some((sanitize_sign_label(col2), sanitize_sign_tags(col3)));
        }
        return Some((String::new(), sanitize_sign_tags(col2)));
    }
    None
}

pub fn upsert_sign_meta_in_tsv(tsv: &str, slug: &str, label: &str, tags: &str) -> String {
    let clean_slug = sanitize_sign_slug(slug);
    let clean_lbl = sanitize_sign_label(label);
    let clean_tags = sanitize_sign_tags(tags);
    let mut out = String::with_capacity(tsv.len() + 96);
    for raw_line in tsv.lines() {
        let line = raw_line.trim_end_matches(&['\r', '\n'][..]);
        if line.is_empty() {
            continue;
        }
        let id = line.split('\t').next().unwrap_or("");
        if !clean_slug.is_empty() && id.eq_ignore_ascii_case(&clean_slug) {
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    if !clean_slug.is_empty() && (!clean_lbl.is_empty() || !clean_tags.is_empty()) {
        out.push_str(&clean_slug);
        out.push('\t');
        out.push_str(&clean_lbl);
        out.push('\t');
        out.push_str(&clean_tags);
        out.push('\n');
    }
    out
}

pub fn save_sign_meta_to_disk(
    raw_slug: &str,
    raw_label: &str,
    raw_tags: &str,
) -> Result<(String, String, String, String), &'static str> {
    let clean_slug = sanitize_sign_slug(raw_slug);
    if clean_slug.is_empty() {
        return Err("Invalid sign slug");
    }
    let clean_lbl = sanitize_sign_label(raw_label);
    let clean_tags = sanitize_sign_tags(raw_tags);
    let cat = first_tag(&clean_tags);

    let dir = signs_directory();
    if std::fs::create_dir_all(&dir).is_err() {
        return Err("Failed to create signs directory");
    }
    let path = dir.join(SIGN_TAGS_FILE);
    let tmp_path = dir.join(SIGN_TAGS_TMP_FILE);
    let cur = std::fs::read_to_string(&path).unwrap_or_default();
    let next = upsert_sign_meta_in_tsv(&cur, &clean_slug, &clean_lbl, &clean_tags);
    if next.is_empty() {
        let _ = std::fs::remove_file(&path);
        return Ok((clean_slug, clean_lbl, cat, clean_tags));
    }
    if std::fs::write(&tmp_path, next.as_bytes()).is_err() {
        return Err("Failed to write temporary tags file");
    }
    if std::fs::rename(&tmp_path, &path).is_err() {
        let _ = std::fs::remove_file(&tmp_path);
        return Err("Failed to commit tags file");
    }
    Ok((clean_slug, clean_lbl, cat, clean_tags))
}

pub fn format_human_label_from_slug(slug: &str) -> String {
    let mut out = String::with_capacity(slug.len() + 4);
    let mut cap_next = true;
    for ch in slug.chars() {
        if ch == '_' || ch == '-' {
            out.push(' ');
            cap_next = true;
        } else if cap_next {
            out.push(ch.to_ascii_uppercase());
            cap_next = false;
        } else {
            out.push(ch);
        }
    }
    out
}

pub fn signs_directory() -> PathBuf {
    PathBuf::from(SIGNS_DIR)
}

fn apply_meta_override(tsv: &str, item: &mut SignCatalogItem) {
    if let Some((lbl, tgs)) = lookup_sign_meta_in_tsv(tsv, &item.id) {
        if !lbl.is_empty() {
            item.label = lbl;
        }
        if !tgs.is_empty() {
            item.tags = tgs;
        }
    }
    if item.tags.is_empty() {
        item.tags = "custom".to_string();
    }
    item.category = first_tag(&item.tags);
}

pub fn list_sign_catalog() -> Vec<SignCatalogItem> {
    let dir = signs_directory();
    let tags_tsv = std::fs::read_to_string(dir.join(SIGN_TAGS_FILE)).unwrap_or_default();

    let mut out = Vec::with_capacity(BUILTIN_VSG_SIGNS.len() + 8);
    for b in BUILTIN_VSG_SIGNS {
        let mut item = SignCatalogItem {
            id: b.id.to_string(),
            category: b.category.to_string(),
            tags: b.category.to_string(),
            label: b.label.to_string(),
            bytes: b.data.len(),
            from_sd: false,
        };
        apply_meta_override(&tags_tsv, &mut item);
        out.push(item);
    }

    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten().take(160) {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let ext_ok = path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("vsg"));
            if !ext_ok {
                continue;
            }
            let meta_len = match entry.metadata() {
                Ok(m) => m.len() as usize,
                Err(_) => continue,
            };
            if !(28..=VSG_MAX_FILE_BYTES).contains(&meta_len) {
                continue;
            }
            let stem = match path.file_stem().and_then(|s| s.to_str()) {
                Some(s) => sanitize_sign_slug(s),
                None => continue,
            };
            if stem.is_empty() {
                continue;
            }
            if let Some(existing) = out.iter_mut().find(|it| it.id.eq_ignore_ascii_case(&stem)) {
                existing.bytes = meta_len;
                existing.from_sd = true;
            } else {
                let mut item = SignCatalogItem {
                    label: format_human_label_from_slug(&stem),
                    id: stem,
                    category: "custom".to_string(),
                    tags: "custom".to_string(),
                    bytes: meta_len,
                    from_sd: true,
                };
                apply_meta_override(&tags_tsv, &mut item);
                out.push(item);
            }
        }
    }

    out
}

fn read_vsg_from_disk(clean_slug: &str) -> Option<Vec<u8>> {
    if clean_slug.is_empty() {
        return None;
    }
    let path = signs_directory().join(format!("{}.vsg", clean_slug));
    if !path.is_file() {
        return None;
    }
    let bytes = std::fs::read(&path).ok()?;
    if validate_vsg_header_and_crc(&bytes).is_some() {
        Some(bytes)
    } else {
        None
    }
}

fn decode_by_exact_id(slug: &str) -> Option<DecodedVsgSign> {
    let clean = sanitize_sign_slug(slug);
    if clean.is_empty() {
        return None;
    }
    if let Some(disk_bytes) = read_vsg_from_disk(&clean) {
        if let Some(dec) = decode_vsg_binary(&disk_bytes) {
            return Some(dec);
        }
    }
    for b in BUILTIN_VSG_SIGNS {
        if b.id.eq_ignore_ascii_case(&clean) {
            return decode_vsg_binary(b.data);
        }
    }
    None
}

pub fn load_decoded_scene(slug_or_filter: &str, salt: u32) -> Option<DecodedSignScene> {
    load_decoded_scene_with_cube(slug_or_filter, salt, None)
}

pub fn load_decoded_scene_with_cube(
    slug_or_filter: &str,
    salt: u32,
    custom_cube_ids: Option<&[String]>,
) -> Option<DecodedSignScene> {
    if let Some(ids) = custom_cube_ids {
        if !ids.is_empty() {
            let mut primary_opt: Option<(DecodedVsgSign, String, String)> = None;
            let mut neighbors: Vec<DecodedVsgSign> = Vec::with_capacity(3);
            for raw in ids.iter().take(4) {
                let clean = sanitize_sign_slug(raw);
                if clean.is_empty() {
                    continue;
                }
                if let Some(dec) = decode_by_exact_id(&clean) {
                    if primary_opt.is_none() {
                        let cat = BUILTIN_VSG_SIGNS
                            .iter()
                            .find(|b| b.id.eq_ignore_ascii_case(&clean))
                            .map(|b| b.category)
                            .unwrap_or("custom")
                            .to_string();
                        primary_opt = Some((dec, clean, cat));
                    } else if neighbors.len() < 3 {
                        neighbors.push(dec);
                    }
                }
            }
            if let Some((primary, resolved_id, category)) = primary_opt {
                let unique_count = 1 + neighbors.len();
                let mut face_map = [0usize; 4];
                let mut seed = salt ^ 0x9E37_79B9u32;
                for (f, slot) in face_map.iter_mut().enumerate() {
                    if f < unique_count {
                        *slot = f;
                    } else {
                        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                        *slot = ((seed >> 16) as usize) % unique_count;
                    }
                }
                return Some(DecodedSignScene {
                    resolved_id,
                    category,
                    primary,
                    neighbors,
                    face_map,
                });
            }
        }
    }

    let catalog = list_sign_catalog();
    if catalog.is_empty() {
        return None;
    }

    let req = {
        let t = slug_or_filter.trim();
        if t.is_empty() {
            "random"
        } else {
            t
        }
    };

    let chosen_idx = if req.eq_ignore_ascii_case("random") || req.eq_ignore_ascii_case("all") {
        (salt as usize) % catalog.len()
    } else if req.len() > 4 && req[..4].eq_ignore_ascii_case("cat_") {
        let cat_name = &req[4..];
        let matches: Vec<usize> = catalog
            .iter()
            .enumerate()
            .filter(|(_, it)| tags_contain(&it.tags, cat_name))
            .map(|(i, _)| i)
            .collect();
        if !matches.is_empty() {
            matches[(salt as usize) % matches.len()]
        } else {
            (salt as usize) % catalog.len()
        }
    } else {
        let clean = sanitize_sign_slug(req);
        catalog
            .iter()
            .position(|it| it.id.eq_ignore_ascii_case(&clean))
            .unwrap_or(0)
    };

    let (primary, resolved_id, category) = match decode_by_exact_id(&catalog[chosen_idx].id) {
        Some(dec) => (
            dec,
            catalog[chosen_idx].id.clone(),
            catalog[chosen_idx].category.clone(),
        ),
        None => {
            let first = BUILTIN_VSG_SIGNS.first()?;
            (
                decode_vsg_binary(first.data)?,
                first.id.to_string(),
                first.category.to_string(),
            )
        }
    };

    let mut pool: Vec<usize> = catalog
        .iter()
        .enumerate()
        .filter(|(i, it)| *i != chosen_idx && tags_contain(&it.tags, &category))
        .map(|(i, _)| i)
        .collect();
    for i in 0..catalog.len() {
        if pool.len() >= 3 {
            break;
        }
        if i != chosen_idx && !pool.contains(&i) {
            pool.push(i);
        }
    }

    let mut neighbors = Vec::with_capacity(3);
    let pool_len = pool.len();
    if pool_len > 0 {
        let start_off = (salt as usize) % pool_len;
        for step in 0..pool_len {
            if neighbors.len() >= 3 {
                break;
            }
            let idx = pool[(start_off + step) % pool_len];
            if let Some(dec) = decode_by_exact_id(&catalog[idx].id) {
                neighbors.push(dec);
            }
        }
    }

    let n = neighbors.len();
    let mut face_map = [0usize; 4];
    for (f, slot) in face_map.iter_mut().enumerate().skip(1) {
        *slot = if f <= n {
            f
        } else if n > 0 {
            1 + ((f - 1) % n)
        } else {
            0
        };
    }

    Some(DecodedSignScene {
        resolved_id,
        category,
        primary,
        neighbors,
        face_map,
    })
}

pub fn save_vsg_to_disk(raw_slug: &str, data: &[u8]) -> Result<String, &'static str> {
    let clean = sanitize_sign_slug(raw_slug);
    if clean.is_empty() {
        return Err("Invalid sign slug");
    }
    if validate_vsg_header_and_crc(data).is_none() {
        return Err("Invalid VSG1 magic, header, or IEEE 802.3 CRC-32");
    }
    let dir = signs_directory();
    if std::fs::create_dir_all(&dir).is_err() {
        return Err("Failed to create signs directory");
    }
    let tmp_path = dir.join(format!("{}.tmp", clean));
    let final_path = dir.join(format!("{}.vsg", clean));
    if std::fs::write(&tmp_path, data).is_err() {
        return Err("Failed to write temporary .vsg file");
    }
    if std::fs::rename(&tmp_path, &final_path).is_err() {
        let _ = std::fs::remove_file(&tmp_path);
        return Err("Failed to commit .vsg file");
    }
    Ok(clean)
}

pub fn delete_vsg_from_disk(raw_slug: &str) -> bool {
    let clean = sanitize_sign_slug(raw_slug);
    if clean.is_empty() {
        return false;
    }
    let path = signs_directory().join(format!("{}.vsg", clean));
    if Path::new(&path).is_file() && std::fs::remove_file(path).is_ok() {
        let _ = save_sign_meta_to_disk(&clean, "", "");
        true
    } else {
        false
    }
}

fn parse_f32_cfg(config: &dyn EngineConfig, key: &str, default_val: f32, lo: f32, hi: f32) -> f32 {
    config
        .get_string(key, "")
        .trim()
        .parse::<f32>()
        .unwrap_or(default_val)
        .clamp(lo, hi)
}

pub struct SignEngine {
    preempt_mode: bool,
    width: u32,
    height: u32,
    configured_sign_id: String,
    params: SignPhysicsParams,
    local_scene: DecodedSignScene,
    workspace: VsgFrameWorkspace,
    visit_salt: u32,
    scene_dirty: bool,
    boot_instant: Instant,
    last_tick: Instant,
    ignition_start: Instant,
    auto_phase_sec: f32,
    last_seen_ignite_seq: u32,
}

impl SignEngine {
    pub fn new(preempt_mode: bool) -> Self {
        let now = Instant::now();
        Self {
            preempt_mode,
            width: 64,
            height: 32,
            configured_sign_id: "random".to_string(),
            params: SignPhysicsParams::default(),
            local_scene: DecodedSignScene::default(),
            workspace: VsgFrameWorkspace::new(),
            visit_salt: 0,
            scene_dirty: true,
            boot_instant: now,
            last_tick: now,
            ignition_start: now,
            auto_phase_sec: 0.0,
            last_seen_ignite_seq: 0,
        }
    }

    fn apply_config(&mut self, config: &dyn EngineConfig) {
        if self.preempt_mode {
            return;
        }
        let mut sid = config.get_string("sign_id", "random");
        if sid.trim().is_empty() {
            sid = "random".to_string();
        }
        if sid.trim() != self.configured_sign_id {
            self.configured_sign_id = sid.trim().to_string();
            self.scene_dirty = true;
        }

        self.params.mode3d = SignMode3D::from_str_opt(&config.get_string("sign_mode_3d", "auto"));
        self.params.wheel_override =
            SignWheelMode::from_str_opt(&config.get_string("sign_wheel_palette", "auto"));
        self.params.fiber_speed = parse_f32_cfg(config, "sign_fiber_speed", 1.10, 0.0, 3.0);
        self.params.neon_glow = parse_f32_cfg(config, "sign_neon_glow", 1.05, 0.0, 2.2);
        self.params.speed_3d = parse_f32_cfg(config, "sign_3d_speed", 1.00, 0.0, 2.5);
        self.params.depth_3d = parse_f32_cfg(config, "sign_3d_depth", 1.00, 0.15, 2.2);
        self.params.double_sided = config.get_bool("sign_3d_double_sided", false);
        self.params.gas_flicker = parse_f32_cfg(config, "sign_gas_flicker", 0.20, 0.0, 1.0);
        self.params.led_bloom = parse_f32_cfg(config, "sign_led_bloom", 0.25, 0.0, 1.0);
        self.params.core_intensity = parse_f32_cfg(config, "sign_core_intensity", 1.00, 0.5, 1.6);

        let mut mask = 0u8;
        if config.get_bool("sign_layer_body", true) {
            mask |= SIGN_LAYER_BODY;
        }
        if config.get_bool("sign_layer_box", true) {
            mask |= SIGN_LAYER_BOX;
        }
        if config.get_bool("sign_layer_neon", true) {
            mask |= SIGN_LAYER_NEON;
        }
        if config.get_bool("sign_layer_fiber", true) {
            mask |= SIGN_LAYER_FIBER;
        }
        if config.get_bool("sign_layer_sweep", true) {
            mask |= SIGN_LAYER_SWEEP;
        }
        self.params.layer_mask = mask;
    }

    fn ensure_local_scene_loaded(&mut self) {
        if self.preempt_mode {
            return;
        }
        let id = self.configured_sign_id.as_str();
        let is_random_or_cat = id.eq_ignore_ascii_case("random")
            || id.eq_ignore_ascii_case("all")
            || (id.len() > 4 && id[..4].eq_ignore_ascii_case("cat_"));
        if !self.local_scene.primary.valid || self.scene_dirty || is_random_or_cat {
            self.visit_salt = self.visit_salt.wrapping_add(1);
            let jitter =
                (self.boot_instant.elapsed().as_millis() as u32).wrapping_add(self.visit_salt);
            if let Some(sc) = load_decoded_scene(id, jitter) {
                self.local_scene = sc;
            }
            self.scene_dirty = false;
        }
    }
}

impl Default for SignEngine {
    fn default() -> Self {
        Self::new(false)
    }
}

impl Engine for SignEngine {
    fn initialize(
        &mut self,
        context: &mut EngineContext,
        config: &dyn EngineConfig,
    ) -> Result<(), EngineError> {
        self.width = context.surface.width().max(1);
        self.height = context.surface.height().max(1);
        if !self.preempt_mode {
            self.apply_config(config);
            self.ensure_local_scene_loaded();
        }
        self.workspace.ensure(self.width, self.height);
        Ok(())
    }

    fn activate(&mut self) {
        let now = Instant::now();
        self.last_tick = now;
        self.ignition_start = now;
        self.auto_phase_sec = 0.0;
        self.workspace.ensure(self.width.max(1), self.height.max(1));
        if !self.preempt_mode {
            self.ensure_local_scene_loaded();
        } else {
            self.last_seen_ignite_seq = SignPreemptController::global().load_snapshot().ignite_seq;
        }
    }

    fn update(&mut self, context: &mut EngineContext) {
        let now = Instant::now();
        let mut dt_sec = now.duration_since(self.last_tick).as_secs_f32();
        self.last_tick = now;
        if !(0.0..=0.10).contains(&dt_sec) {
            dt_sec = 0.016;
        }

        let sw = context.surface.width();
        let sh = context.surface.height();
        if sw > 0
            && sh > 0
            && (!self.workspace.ready()
                || self.workspace.width() as u32 != sw
                || self.workspace.height() as u32 != sh)
        {
            self.width = sw;
            self.height = sh;
            self.workspace.ensure(sw, sh);
        }

        if self.preempt_mode {
            let snap = SignPreemptController::global().load_snapshot();
            self.params = snap.physics;
            if snap.ignite_seq != self.last_seen_ignite_seq {
                self.last_seen_ignite_seq = snap.ignite_seq;
                self.ignition_start = now;
            }
        }

        self.auto_phase_sec += dt_sec * self.params.speed_3d;
    }

    fn render(&mut self, context: &mut EngineContext) {
        if !self.workspace.ready() {
            return;
        }
        let now = Instant::now();
        let elapsed_ignition_ms = now
            .duration_since(self.ignition_start)
            .as_millis()
            .min(u32::MAX as u128) as u32;
        let now_sec = now.duration_since(self.boot_instant).as_secs_f32();

        if self.preempt_mode {
            let snap = SignPreemptController::global().load_snapshot();
            let sc = &snap.scene;
            if !sc.primary.valid {
                context.surface.clear();
                return;
            }
            let faces = sc.cube_faces();
            render_vsg_vector_frame(
                context.surface,
                &mut self.workspace,
                &sc.primary,
                &faces,
                &self.params,
                self.auto_phase_sec,
                now_sec,
                elapsed_ignition_ms,
            );
        } else {
            let sc = &self.local_scene;
            if !sc.primary.valid {
                context.surface.clear();
                return;
            }
            let faces = sc.cube_faces();
            render_vsg_vector_frame(
                context.surface,
                &mut self.workspace,
                &sc.primary,
                &faces,
                &self.params,
                self.auto_phase_sec,
                now_sec,
                elapsed_ignition_ms,
            );
        }
    }

    fn deactivate(&mut self) {
        self.workspace.release();
    }

    fn wants_clear(&self) -> bool {
        false
    }

    fn is_realtime(&self) -> bool {
        true
    }

    fn allows_overlay(&self) -> bool {
        !self.preempt_mode
    }

    fn allow_rotation(&self) -> bool {
        !self.preempt_mode
    }

    fn on_config_changed(&mut self, config: &dyn EngineConfig) {
        if !self.preempt_mode {
            self.apply_config(config);
            self.ensure_local_scene_loaded();
        }
    }

    fn on_display_geometry_changed(&mut self, geometry: &DisplayGeometry) {
        self.width = geometry.width().max(1);
        self.height = geometry.height().max(1);
        if self.workspace.ready() {
            self.workspace.ensure(self.width, self.height);
        }
    }
}

pub fn create_sign_engine() -> Box<dyn Engine> {
    Box::new(SignEngine::new(false))
}

pub fn create_sign_preempt_engine() -> Box<dyn Engine> {
    Box::new(SignEngine::new(true))
}

#[distributed_slice(ENGINES)]
pub static SIGN_DESCRIPTOR: fn() -> EngineDescriptor = || {
    EngineDescriptor::new(
        EngineMetadata {
            id: "sign",
            name: "Vintage Arcade Sign",
            category: "media",
            version: "1.0.0",
        },
        Capabilities {
            supports_128x32: true,
            supports_256x64: true,
            realtime: true,
            interruptible: true,
            allows_overlay: true,
            allow_rotation: true,
        },
        Requirements::default(),
        ConfigSchema {
            fields: vec![
                ConfigField {
                    id: "sign_id",
                    field_type: ConfigType::Options,
                    label: "Arcade Sign",
                    description:
                        "Select a specific VSG1 sign, category playlist, or random rotation",
                    default_value: "random",
                    options_endpoint: Some("/api/signs"),
                    validation_policy: ValidationPolicy::Accept,
                    ..Default::default()
                },
                ConfigField {
                    id: "sign_mode_3d",
                    field_type: ConfigType::Options,
                    label: "3D Projection Mode",
                    description:
                        "2D Front, 3D 360 Spin, 3D Gimbal, or 4-Face Akihabara Rooftop Cube",
                    default_value: "auto",
                    options: Some(vec![
                        ConfigOption {
                            label: "Auto (Sign Recipe)",
                            value: "auto",
                        },
                        ConfigOption {
                            label: "2D Front",
                            value: "2d",
                        },
                        ConfigOption {
                            label: "3D 360 Spin",
                            value: "spin360",
                        },
                        ConfigOption {
                            label: "3D Gimbal",
                            value: "gimbal",
                        },
                        ConfigOption {
                            label: "3D Akihabara Cube",
                            value: "cube4",
                        },
                    ]),
                    validation_policy: ValidationPolicy::FallbackDefault,
                    ..Default::default()
                },
                ConfigField {
                    id: "sign_wheel_palette",
                    field_type: ConfigType::Options,
                    label: "Dichroic Color Wheel",
                    description: "Halogen color wheel palette driving optic fibers",
                    default_value: "auto",
                    options: Some(vec![
                        ConfigOption {
                            label: "Auto (Sign Recipe)",
                            value: "auto",
                        },
                        ConfigOption {
                            label: "Halogen Rainbow",
                            value: "rainbow",
                        },
                        ConfigOption {
                            label: "SEGA Cyan / Blue",
                            value: "sega",
                        },
                        ConfigOption {
                            label: "Arcade Gold / Cyan",
                            value: "gold_cyan",
                        },
                        ConfigOption {
                            label: "Cave Danmaku Pink",
                            value: "danmaku",
                        },
                        ConfigOption {
                            label: "Xbox Neon Green",
                            value: "xbox",
                        },
                    ]),
                    validation_policy: ValidationPolicy::FallbackDefault,
                    ..Default::default()
                },
                ConfigField {
                    id: "sign_fiber_speed",
                    field_type: ConfigType::Float,
                    label: "Fiber Wheel Speed",
                    description:
                        "Rotation speed multiplier of the dichroic fiber wheel (0.0x - 3.0x)",
                    default_value: "1.1",
                    min_val: Some("0.0"),
                    max_val: Some("3.0"),
                    step: Some("0.05"),
                    validation_policy: ValidationPolicy::Clamp,
                    ..Default::default()
                },
                ConfigField {
                    id: "sign_neon_glow",
                    field_type: ConfigType::Float,
                    label: "Gas Neon Halo",
                    description: "Dual-exponential gas neon halo diffusion intensity (0.0 - 2.2)",
                    default_value: "1.05",
                    min_val: Some("0.0"),
                    max_val: Some("2.2"),
                    step: Some("0.05"),
                    validation_policy: ValidationPolicy::Clamp,
                    ..Default::default()
                },
                ConfigField {
                    id: "sign_3d_speed",
                    field_type: ConfigType::Float,
                    label: "3D Rotation Speed",
                    description:
                        "Angular velocity multiplier for 3D Spin, Gimbal, and Akihabara Cube",
                    default_value: "1.0",
                    min_val: Some("0.0"),
                    max_val: Some("2.5"),
                    step: Some("0.05"),
                    validation_policy: ValidationPolicy::Clamp,
                    ..Default::default()
                },
                ConfigField {
                    id: "sign_3d_depth",
                    field_type: ConfigType::Float,
                    label: "3D Extrusion Depth",
                    description:
                        "Physical thickness multiplier of the monolithic 3D extruded block",
                    default_value: "1.0",
                    min_val: Some("0.15"),
                    max_val: Some("2.2"),
                    step: Some("0.05"),
                    validation_policy: ValidationPolicy::Clamp,
                    ..Default::default()
                },
                ConfigField {
                    id: "sign_3d_double_sided",
                    field_type: ConfigType::Boolean,
                    label: "Double-Sided 3D",
                    description: "Readable on both sides during 360° spin (off = single-face mirrored at 180°)",
                    default_value: "false",
                    validation_policy: ValidationPolicy::FallbackDefault,
                    ..Default::default()
                },
                ConfigField {
                    id: "sign_gas_flicker",
                    field_type: ConfigType::Float,
                    label: "Gas Micro-Flicker",
                    description:
                        "37 Hz high-voltage ballast plasma hum and micro-dropouts (0.0 - 1.0)",
                    default_value: "0.20",
                    min_val: Some("0.0"),
                    max_val: Some("1.0"),
                    step: Some("0.02"),
                    validation_policy: ValidationPolicy::Clamp,
                    ..Default::default()
                },
                ConfigField {
                    id: "sign_led_bloom",
                    field_type: ConfigType::Float,
                    label: "Optical LED Bloom",
                    description:
                        "4-neighbor SMD optical diffusion across adjacent LEDs (0.0 - 1.0)",
                    default_value: "0.25",
                    min_val: Some("0.0"),
                    max_val: Some("1.0"),
                    step: Some("0.05"),
                    validation_policy: ValidationPolicy::Clamp,
                    ..Default::default()
                },
                ConfigField {
                    id: "sign_core_intensity",
                    field_type: ConfigType::Float,
                    label: "Tube / Spot Core",
                    description:
                        "Hot neon tube core brightness and CPS chrome specular sheen (0.5 - 1.6)",
                    default_value: "1.0",
                    min_val: Some("0.5"),
                    max_val: Some("1.6"),
                    step: Some("0.05"),
                    validation_policy: ValidationPolicy::Clamp,
                    ..Default::default()
                },
                ConfigField {
                    id: "sign_layer_body",
                    field_type: ConfigType::Boolean,
                    label: "Logo / Tubes Layer",
                    description: "Enable primary vector neon tubes and typography",
                    default_value: "true",
                    validation_policy: ValidationPolicy::FallbackDefault,
                    ..Default::default()
                },
                ConfigField {
                    id: "sign_layer_box",
                    field_type: ConfigType::Boolean,
                    label: "Acrylic Lightbox Layer",
                    description: "Enable backlit thermoformed acrylic lightbox casing",
                    default_value: "true",
                    validation_policy: ValidationPolicy::FallbackDefault,
                    ..Default::default()
                },
                ConfigField {
                    id: "sign_layer_neon",
                    field_type: ConfigType::Boolean,
                    label: "Gas Neon Halo Layer",
                    description: "Enable real-time distance-field gas neon halo",
                    default_value: "true",
                    validation_policy: ValidationPolicy::FallbackDefault,
                    ..Default::default()
                },
                ConfigField {
                    id: "sign_layer_fiber",
                    field_type: ConfigType::Boolean,
                    label: "Optic Fibers / Bulbs Layer",
                    description: "Enable dichroic fiber-optic strands and chasing marquee bulbs",
                    default_value: "true",
                    validation_policy: ValidationPolicy::FallbackDefault,
                    ..Default::default()
                },
                ConfigField {
                    id: "sign_layer_sweep",
                    field_type: ConfigType::Boolean,
                    label: "Chrome / Spots Layer",
                    description: "Enable CPS metallic specular spotlight sweep",
                    default_value: "true",
                    validation_policy: ValidationPolicy::FallbackDefault,
                    ..Default::default()
                },
            ],
        },
        create_sign_engine,
    )
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persisted_sign_state_round_trip() {
        let mut snap = SignLiveSnapshot::default();
        snap.pinned = true;
        snap.carousel = true;
        snap.requested_id = "snes_neon".to_string();
        snap.cube_ids = vec!["snes_neon".to_string(), "nintendo_dual_neon".to_string()];
        snap.physics.mode3d = SignMode3D::Cube4;
        snap.physics.double_sided = true;
        snap.physics.neon_glow = 1.65;
        snap.physics.depth_3d = 1.45;
        snap.physics.layer_mask = SIGN_LAYER_BODY | SIGN_LAYER_NEON;

        let dir = std::env::temp_dir().join(format!(
            "arcadematrix_sign_state_test_{}",
            std::process::id()
        ));
        let path = dir.join("state.json");
        assert!(save_snapshot_to_path(&snap, &path));
        let restored = load_snapshot_from_path(&path).expect("restored state");
        let _ = std::fs::remove_dir_all(&dir);

        assert!(restored.pinned);
        assert!(restored.carousel);
        assert_eq!(restored.requested_id, "snes_neon");
        assert_eq!(restored.cube_ids, vec!["snes_neon", "nintendo_dual_neon"]);
        assert_eq!(restored.physics.mode3d, SignMode3D::Cube4);
        assert!(restored.physics.double_sided);
        assert!((restored.physics.neon_glow - 1.65).abs() < 1e-4);
        assert!((restored.physics.depth_3d - 1.45).abs() < 1e-4);
        assert_eq!(
            restored.physics.layer_mask,
            SIGN_LAYER_BODY | SIGN_LAYER_NEON
        );
    }

    #[test]
    fn dynamic_sign_tags_and_tsv_round_trip() {
        assert_eq!(
            sanitize_sign_slug("  Dr. Pepper 1985.vsg"),
            "dr_pepper_1985"
        );
        assert_eq!(sanitize_sign_slug("Coca-Cola"), "coca-cola");
        assert_eq!(
            sanitize_sign_label("  Coca-Cola \"Classic\"\t\n "),
            "Coca-Cola Classic"
        );
        let tags = sanitize_sign_tags(" Brands, drinks ; BRANDS, Diner Food! ");
        assert_eq!(tags, "brands,drinks,diner_food");
        assert!(tags_contain(&tags, "drinks"));
        assert!(tags_contain(&tags, "BRANDS"));
        assert!(!tags_contain(&tags, "drink"));
        assert_eq!(first_tag(&tags), "brands");

        let tsv = upsert_sign_meta_in_tsv("", "coca_cola", "Coca-Cola", "Brands, Drinks");
        let tsv = upsert_sign_meta_in_tsv(&tsv, "pepsi", "Pepsi", "drinks,vintage");
        let tsv =
            upsert_sign_meta_in_tsv(&tsv, "coca_cola", "Coca-Cola Classic", "brands,drinks,soda");
        assert_eq!(
            lookup_sign_meta_in_tsv(&tsv, "coca_cola"),
            Some((
                "Coca-Cola Classic".to_string(),
                "brands,drinks,soda".to_string()
            ))
        );
        assert_eq!(
            lookup_sign_meta_in_tsv(&tsv, "pepsi"),
            Some(("Pepsi".to_string(), "drinks,vintage".to_string()))
        );
        let tsv = upsert_sign_meta_in_tsv(&tsv, "pepsi", "", "");
        assert_eq!(lookup_sign_meta_in_tsv(&tsv, "pepsi"), None);
    }
}
