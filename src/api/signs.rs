//! REST API Routes for Vintage Arcade Signs (`VSG1`), Live 60 FPS HUB75 DMD Preemption,
//! Binary `.vsg` Upload, and Keep-Alive GitHub `_catalog/` Sync (`/api/signs/*`).

use crate::api::server::{check_auth, AppState};
use crate::engines::renderers::sign_vector::{
    SignMode3D, SignPhysicsParams, SignWheelMode, SIGN_LAYER_BODY, SIGN_LAYER_BOX,
    SIGN_LAYER_FIBER, SIGN_LAYER_NEON, SIGN_LAYER_SWEEP, VSG_MAX_FILE_BYTES,
};
use crate::engines::sign::{
    delete_vsg_from_disk, first_tag, format_human_label_from_slug, list_sign_catalog,
    sanitize_sign_label, sanitize_sign_slug, sanitize_sign_tags, save_sign_meta_to_disk,
    save_vsg_to_disk, signs_directory, SignPreemptController,
};
use actix_web::{delete, get, post, web, HttpRequest, HttpResponse, Responder};
use parking_lot::Mutex;
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicU16, AtomicU8, Ordering};
use std::sync::OnceLock;

struct SignSyncTelemetry {
    state: AtomicU8, // 0=idle, 1=running, 2=done, 3=error
    completed: AtomicU16,
    total: AtomicU16,
    meta: Mutex<(String, String)>, // (current_slug, last_error)
}

impl SignSyncTelemetry {
    fn global() -> &'static Self {
        static TELE: OnceLock<SignSyncTelemetry> = OnceLock::new();
        TELE.get_or_init(|| Self {
            state: AtomicU8::new(0),
            completed: AtomicU16::new(0),
            total: AtomicU16::new(42),
            meta: Mutex::new((String::new(), String::new())),
        })
    }

    fn set_meta(&self, slug: &str, err: &str) {
        let mut g = self.meta.lock();
        g.0.clear();
        g.0.push_str(slug);
        g.1.clear();
        g.1.push_str(err);
    }
}

fn parse_physics_from_json(body: &Value, p: &mut SignPhysicsParams) {
    if let Some(m) = body.get("mode3d").and_then(Value::as_str) {
        p.mode3d = SignMode3D::from_str_opt(m);
    }
    if let Some(w) = body.get("wheelPalette").and_then(Value::as_str) {
        p.wheel_override = SignWheelMode::from_str_opt(w);
    }
    if let Some(ds) = body.get("doubleSided").and_then(Value::as_bool) {
        p.double_sided = ds;
    }
    if let Some(v) = body.get("fiberSpeed").and_then(Value::as_f64) {
        p.fiber_speed = (v as f32).clamp(0.0, 3.0);
    }
    if let Some(v) = body.get("neonGlow").and_then(Value::as_f64) {
        p.neon_glow = (v as f32).clamp(0.0, 2.2);
    }
    if let Some(v) = body.get("speed3d").and_then(Value::as_f64) {
        p.speed_3d = (v as f32).clamp(0.0, 2.5);
    }
    if let Some(v) = body.get("depth3d").and_then(Value::as_f64) {
        p.depth_3d = (v as f32).clamp(0.15, 2.2);
    }
    if let Some(v) = body.get("gasFlicker").and_then(Value::as_f64) {
        p.gas_flicker = (v as f32).clamp(0.0, 1.0);
    }
    if let Some(v) = body.get("ledBloom").and_then(Value::as_f64) {
        p.led_bloom = (v as f32).clamp(0.0, 1.0);
    }
    if let Some(v) = body.get("coreIntensity").and_then(Value::as_f64) {
        p.core_intensity = (v as f32).clamp(0.5, 1.6);
    }
    if let Some(v) = body.get("yawOffset").and_then(Value::as_f64) {
        p.yaw_offset = (v as f32).clamp(-3.15, 3.15);
    }
    if let Some(v) = body.get("pitchOffset").and_then(Value::as_f64) {
        p.pitch_offset = (v as f32).clamp(-0.68, 0.68);
    }
    if let Some(ly) = body.get("layers").and_then(Value::as_object) {
        let mut mask = p.layer_mask;
        let mut set_bit = |key: &str, bit: u8| {
            if let Some(on) = ly.get(key).and_then(Value::as_bool) {
                if on {
                    mask |= bit;
                } else {
                    mask &= !bit;
                }
            }
        };
        set_bit("body", SIGN_LAYER_BODY);
        set_bit("box", SIGN_LAYER_BOX);
        set_bit("neon", SIGN_LAYER_NEON);
        set_bit("fiber", SIGN_LAYER_FIBER);
        set_bit("sweep", SIGN_LAYER_SWEEP);
        p.layer_mask = mask;
    }
}

fn disk_sign_matches_crc_and_size(
    clean_slug: &str,
    expected_crc: u32,
    expected_bytes: usize,
) -> bool {
    if clean_slug.is_empty() || expected_bytes < 28 || expected_bytes > VSG_MAX_FILE_BYTES {
        return false;
    }
    let path = signs_directory().join(format!("{}.vsg", clean_slug));
    let Ok(bytes) = std::fs::read(&path) else {
        return false;
    };
    if bytes.len() != expected_bytes {
        return false;
    }
    match crate::engines::renderers::sign_vector::validate_vsg_header_and_crc(&bytes) {
        Some(actual_crc) => expected_crc == 0 || actual_crc == expected_crc,
        None => false,
    }
}

fn run_github_catalog_sync_worker() {
    let tele = SignSyncTelemetry::global();
    let client = crate::core::memory::api_http_client();
    let manifest_url =
        "https://raw.githubusercontent.com/red77290/arcadematrix_sign_studio/main/_catalog/signs.tsv";

    let tsv_text = match client.get(manifest_url).send() {
        Ok(resp) if resp.status().is_success() => match resp.text() {
            Ok(t) => t,
            Err(e) => {
                tele.set_meta("", &format!("Failed reading signs.tsv: {}", e));
                tele.state.store(3, Ordering::Release);
                return;
            }
        },
        Ok(resp) => {
            tele.set_meta("", &format!("Manifest HTTP {}", resp.status().as_u16()));
            tele.state.store(3, Ordering::Release);
            return;
        }
        Err(e) => {
            tele.set_meta("", &format!("Manifest request failed: {}", e));
            tele.state.store(3, Ordering::Release);
            return;
        }
    };

    let mut rows: Vec<(String, u32, usize, String)> = Vec::with_capacity(48);
    for (idx, raw_line) in tsv_text.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if idx == 0 && (line.starts_with("id\t") || line.starts_with("slug\t")) {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() >= 3 {
            let slug = sanitize_sign_slug(cols[0]);
            let expected_crc = u32::from_str_radix(cols[1].trim(), 16).unwrap_or(0);
            let bytes = cols[2].trim().parse::<usize>().unwrap_or(0);
            let cat = cols
                .get(3)
                .map(|c| sanitize_sign_tags(c))
                .unwrap_or_default();
            if !slug.is_empty() && bytes >= 28 {
                rows.push((slug, expected_crc, bytes, cat));
            }
        }
    }

    if rows.is_empty() {
        tele.set_meta("", "Empty _catalog/signs.tsv manifest");
        tele.state.store(3, Ordering::Release);
        return;
    }

    tele.total.store(rows.len() as u16, Ordering::Release);
    tele.completed.store(0, Ordering::Release);

    let mut ok_count = 0u16;
    for (slug, expected_crc, expected_bytes, cat) in rows {
        tele.set_meta(&slug, "");
        if expected_bytes >= 28
            && disk_sign_matches_crc_and_size(&slug, expected_crc, expected_bytes)
        {
            ok_count += 1;
            tele.completed.store(ok_count, Ordering::Release);
            continue;
        }

        let url = format!(
            "https://raw.githubusercontent.com/red77290/arcadematrix_sign_studio/main/_catalog/signs/{}.vsg",
            slug
        );
        let bytes = match client.get(&url).send() {
            Ok(resp) if resp.status().is_success() => match resp.bytes() {
                Ok(b) => b,
                Err(e) => {
                    tele.set_meta(&slug, &format!("Read error on {}.vsg: {}", slug, e));
                    tele.state.store(3, Ordering::Release);
                    return;
                }
            },
            Ok(resp) => {
                tele.set_meta(
                    &slug,
                    &format!("HTTP {} fetching {}.vsg", resp.status().as_u16(), slug),
                );
                tele.state.store(3, Ordering::Release);
                return;
            }
            Err(e) => {
                tele.set_meta(&slug, &format!("Network error on {}.vsg: {}", slug, e));
                tele.state.store(3, Ordering::Release);
                return;
            }
        };

        if let Err(err_msg) = save_vsg_to_disk(&slug, &bytes) {
            tele.set_meta(&slug, &format!("{}: {}", slug, err_msg));
            tele.state.store(3, Ordering::Release);
            return;
        }
        if !cat.is_empty() {
            let _ = save_sign_meta_to_disk(&slug, "", &cat);
        }

        ok_count += 1;
        tele.completed.store(ok_count, Ordering::Release);
    }

    tele.set_meta("done", "");
    tele.state.store(2, Ordering::Release);
    tracing::info!("Synced {} VSG1 signs to signs/ directory.", ok_count);
}

#[get("/api/signs")]
pub async fn get_signs() -> impl Responder {
    let items = list_sign_catalog();
    let mut unique_tags: Vec<String> = Vec::new();
    for it in &items {
        for tok in it.tags.split(',').map(str::trim).filter(|t| !t.is_empty()) {
            let lower = tok.to_ascii_lowercase();
            if !unique_tags.contains(&lower) {
                unique_tags.push(lower);
            }
        }
    }
    unique_tags.sort();

    let mut arr = Vec::with_capacity(items.len() + unique_tags.len() + 1);
    arr.push(json!({ "value": "random", "label": "Random (All Signs)", "preset": true }));
    for tg in &unique_tags {
        arr.push(json!({
            "value": format!("cat_{}", tg),
            "label": format_human_label_from_slug(tg),
            "preset": true,
        }));
    }

    for it in items {
        arr.push(json!({
            "value": it.id,
            "label": it.label,
            "category": it.category,
            "tags": it.tags,
            "bytes": it.bytes,
            "fromSd": it.from_sd,
        }));
    }
    HttpResponse::Ok().json(arr)
}

#[get("/api/signs/state")]
pub async fn get_signs_state() -> impl Responder {
    let snap = SignPreemptController::global().load_snapshot();
    let p = &snap.physics;
    HttpResponse::Ok().json(json!({
        "pinned": snap.pinned,
        "carousel": snap.carousel,
        "carouselIntervalSec": snap.carousel_interval_sec,
        "id": snap.requested_id,
        "resolvedId": snap.scene.resolved_id,
        "sdAvailable": true,
        "hasPsram": true,
        "mode3d": p.mode3d.as_str(),
        "wheelPalette": p.wheel_override.as_str(),
        "doubleSided": p.double_sided,
        "fiberSpeed": p.fiber_speed,
        "neonGlow": p.neon_glow,
        "speed3d": p.speed_3d,
        "depth3d": p.depth_3d,
        "gasFlicker": p.gas_flicker,
        "ledBloom": p.led_bloom,
        "coreIntensity": p.core_intensity,
        "yawOffset": p.yaw_offset,
        "pitchOffset": p.pitch_offset,
        "layers": {
            "body": (p.layer_mask & SIGN_LAYER_BODY) != 0,
            "box": (p.layer_mask & SIGN_LAYER_BOX) != 0,
            "neon": (p.layer_mask & SIGN_LAYER_NEON) != 0,
            "fiber": (p.layer_mask & SIGN_LAYER_FIBER) != 0,
            "sweep": (p.layer_mask & SIGN_LAYER_SWEEP) != 0,
        },
        "cubeFaces": snap.cube_ids,
    }))
}

fn parse_cube_faces_from_json(body: &Value) -> Option<Vec<String>> {
    let arr = body.get("cubeFaces")?.as_array()?;
    let mut out = Vec::with_capacity(4);
    for v in arr.iter().take(4) {
        if let Some(s) = v.as_str() {
            if !s.trim().is_empty() {
                out.push(s.trim().to_string());
            }
        }
    }
    Some(out)
}

#[get("/api/signs/sync-status")]
pub async fn get_signs_sync_status() -> impl Responder {
    let tele = SignSyncTelemetry::global();
    let st_code = tele.state.load(Ordering::Acquire);
    let st_str = match st_code {
        1 => "running",
        2 => "done",
        3 => "error",
        _ => "idle",
    };
    let (slug, err) = tele.meta.lock().clone();
    let mut obj = json!({
        "state": st_str,
        "completed": tele.completed.load(Ordering::Acquire),
        "total": tele.total.load(Ordering::Acquire),
        "dmdBlanked": false,
        "currentSlug": slug,
    });
    if !err.is_empty() {
        obj["error"] = Value::String(err);
    }
    HttpResponse::Ok().json(obj)
}

#[post("/api/signs/sync")]
pub async fn post_signs_sync(req: HttpRequest, data: web::Data<AppState>) -> impl Responder {
    if let Err(e) = check_auth(&req, &data.config) {
        return e;
    }
    let tele = SignSyncTelemetry::global();
    if tele.state.load(Ordering::Acquire) == 1 {
        return HttpResponse::Ok().json(json!({ "status": "already_running" }));
    }
    tele.completed.store(0, Ordering::Release);
    tele.total.store(42, Ordering::Release);
    tele.set_meta("manifest", "");
    tele.state.store(1, Ordering::Release);

    if std::thread::Builder::new()
        .name("sign-gh-sync".to_string())
        .spawn(run_github_catalog_sync_worker)
        .is_err()
    {
        tele.set_meta("", "Failed to spawn sync worker thread");
        tele.state.store(3, Ordering::Release);
        return HttpResponse::InternalServerError()
            .json(json!({ "status": "error", "message": "Failed to spawn sync worker" }));
    }
    HttpResponse::Ok().json(json!({ "status": "started" }))
}

#[delete("/api/signs/preempt")]
pub async fn delete_signs_preempt(req: HttpRequest, data: web::Data<AppState>) -> impl Responder {
    if let Err(e) = check_auth(&req, &data.config) {
        return e;
    }
    let ctrl = SignPreemptController::global();
    ctrl.unpin();
    ctrl.save_persisted_state();
    HttpResponse::Ok().json(json!({ "status": "resumed", "pinned": false }))
}

#[post("/api/signs/preempt")]
pub async fn post_signs_preempt(
    req: HttpRequest,
    data: web::Data<AppState>,
    body: web::Json<Value>,
) -> impl Responder {
    if let Err(e) = check_auth(&req, &data.config) {
        return e;
    }
    let ctrl = SignPreemptController::global();
    let mut next_phys = ctrl.load_snapshot().physics;
    parse_physics_from_json(&body, &mut next_phys);

    let req_id = body.get("id").and_then(Value::as_str);
    let carousel = body.get("carousel").and_then(Value::as_bool);
    let cube_faces = parse_cube_faces_from_json(&body);
    if !ctrl.pin_sign(req_id, Some(next_phys), carousel, cube_faces.as_deref()) {
        return HttpResponse::NotFound()
            .json(json!({ "status": "error", "message": "Failed to decode VSG1 sign" }));
    }
    ctrl.save_persisted_state();
    HttpResponse::Ok().json(json!({ "status": "pinned", "pinned": true }))
}

#[post("/api/signs/live")]
pub async fn post_signs_live(
    req: HttpRequest,
    data: web::Data<AppState>,
    body: web::Json<Value>,
) -> impl Responder {
    if let Err(e) = check_auth(&req, &data.config) {
        return e;
    }
    let ctrl = SignPreemptController::global();
    let mut next_phys = ctrl.load_snapshot().physics;
    parse_physics_from_json(&body, &mut next_phys);

    let ignite = body.get("ignite").and_then(Value::as_bool).unwrap_or(false);
    let persist = body.get("persist").and_then(Value::as_bool).unwrap_or(true);
    let carousel = body.get("carousel").and_then(Value::as_bool);
    let cube_faces = parse_cube_faces_from_json(&body);
    ctrl.update_live_physics(next_phys, ignite, carousel, cube_faces.as_deref());
    if persist {
        ctrl.save_persisted_state();
    }
    HttpResponse::Ok().json(json!({ "status": "ok" }))
}

#[derive(Deserialize)]
pub struct SignIdQuery {
    pub id: Option<String>,
    pub name: Option<String>,
    pub label: Option<String>,
    pub tags: Option<String>,
}

#[post("/api/signs/upload")]
pub async fn post_signs_upload(
    req: HttpRequest,
    data: web::Data<AppState>,
    query: web::Query<SignIdQuery>,
    body: web::Bytes,
) -> impl Responder {
    if let Err(e) = check_auth(&req, &data.config) {
        return e;
    }
    if !(28..=VSG_MAX_FILE_BYTES).contains(&body.len()) {
        return HttpResponse::BadRequest().json(json!({
            "status": "error",
            "message": format!("Invalid VSG1 file size (28..{} B)", VSG_MAX_FILE_BYTES)
        }));
    }
    let raw_label = query
        .name
        .as_deref()
        .or(query.label.as_deref())
        .unwrap_or("");
    let raw_tags = query.tags.as_deref().unwrap_or("");
    let clean_label = sanitize_sign_label(raw_label);
    let clean_tags = sanitize_sign_tags(raw_tags);
    let raw_id = query
        .id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(if !clean_label.is_empty() {
            clean_label.as_str()
        } else {
            "custom_sign"
        });
    match save_vsg_to_disk(raw_id, &body) {
        Ok(clean_slug) => {
            if !clean_label.is_empty() || !clean_tags.is_empty() {
                let _ = save_sign_meta_to_disk(&clean_slug, &clean_label, &clean_tags);
            }
            let cat = first_tag(&clean_tags);
            SignPreemptController::global().reload_active_if_matching(&clean_slug);
            HttpResponse::Ok().json(json!({
                "status": "ok",
                "id": clean_slug,
                "label": clean_label,
                "category": cat,
                "tags": clean_tags,
                "bytes": body.len(),
            }))
        }
        Err(msg) => HttpResponse::BadRequest().json(json!({
            "status": "error",
            "message": msg,
        })),
    }
}

#[post("/api/signs/meta")]
pub async fn post_signs_meta(
    req: HttpRequest,
    data: web::Data<AppState>,
    body: web::Json<Value>,
) -> impl Responder {
    if let Err(e) = check_auth(&req, &data.config) {
        return e;
    }
    let raw_id = body.get("id").and_then(Value::as_str).unwrap_or("");
    let raw_label = body
        .get("label")
        .or_else(|| body.get("name"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let raw_tags = body.get("tags").and_then(Value::as_str).unwrap_or("");
    match save_sign_meta_to_disk(raw_id, raw_label, raw_tags) {
        Ok((id, label, category, tags)) => HttpResponse::Ok().json(json!({
            "status": "ok",
            "id": id,
            "label": label,
            "category": category,
            "tags": tags,
        })),
        Err(msg) => HttpResponse::BadRequest().json(json!({
            "status": "error",
            "message": msg,
        })),
    }
}

#[delete("/api/signs/file")]
pub async fn delete_signs_file(
    req: HttpRequest,
    data: web::Data<AppState>,
    query: web::Query<SignIdQuery>,
) -> impl Responder {
    if let Err(e) = check_auth(&req, &data.config) {
        return e;
    }
    let raw_id = match query.id.as_deref() {
        Some(id) if !id.trim().is_empty() => id,
        _ => {
            return HttpResponse::BadRequest()
                .json(json!({ "status": "error", "message": "Missing id" }));
        }
    };
    if delete_vsg_from_disk(raw_id) {
        HttpResponse::Ok().json(json!({ "status": "deleted" }))
    } else {
        HttpResponse::NotFound().json(json!({ "status": "error", "message": "Not found" }))
    }
}
