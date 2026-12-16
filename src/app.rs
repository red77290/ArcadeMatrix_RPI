#![allow(unused_assignments)]
use crate::api::run_server;
use crate::core::arbiter::DisplayArbiter;
use crate::core::config::Config;
use crate::core::matrix::{create_surface, IDrawingSurface, MockSurface};
use crate::core::registry::EngineRuntime;
use crate::core::rotation_manager::RotationManager;
use crate::core::runtime::DisplayRuntime;
use crate::core::types::{
    DisplayRequest, DisplaySourceId, EngineHandle, ProducerSyncState, RequestLifecycle,
    TransitionMode,
};

use std::net::UdpSocket;

use std::sync::atomic::Ordering;
use std::sync::Arc;
use tracing::info;

fn get_local_ip() -> String {
    if let Ok(socket) = UdpSocket::bind("0.0.0.0:0") {
        if socket.connect("8.8.8.8:80").is_ok() {
            if let Ok(addr) = socket.local_addr() {
                return addr.ip().to_string();
            }
        }
    }
    "127.0.0.1".to_string()
}

pub struct ArcadeMatrixApp {
    pub config: Arc<Config>,
}

impl ArcadeMatrixApp {
    pub fn new() -> Self {
        let config = Arc::new(Config::new("config.json"));
        Self { config }
    }

    pub async fn run(&self) -> std::io::Result<()> {
        info!(
            "Starting ArcadeMatrix RPi v{} (build {} @ {})",
            crate::core::build_info::VERSION,
            crate::core::build_info::GIT_COMMIT,
            crate::core::build_info::BUILD_TIMESTAMP
        );

        #[cfg(all(target_os = "linux", any(target_arch = "arm", target_arch = "aarch64")))]
        if !crate::core::matrix::is_mock_matrix_mode() {
            let sudoers_file = "/etc/sudoers.d/010_arcadematrix_daemon";
            let sudoers_content =
                "ALL ALL=(ALL) NOPASSWD: /usr/bin/nmcli, /sbin/shutdown, /usr/sbin/shutdown, /sbin/reboot, /usr/sbin/reboot, /sbin/poweroff, /usr/sbin/poweroff, /bin/systemctl, /usr/bin/systemctl\n";
            if std::fs::read_to_string(sudoers_file).unwrap_or_default() != sudoers_content {
                info!("Granting sudo privileges for system power and network commands...");
                std::fs::write(sudoers_file, sudoers_content).ok();
                std::process::Command::new("chmod")
                    .args(["0440", sudoers_file])
                    .status()
                    .ok();
            }

            let boot_config = if std::path::Path::new("/boot/firmware/config.txt").exists() {
                "/boot/firmware/config.txt"
            } else {
                "/boot/config.txt"
            };

            if let Ok(content) = std::fs::read_to_string(boot_config) {
                let disable_wifi_cmd = "dtoverlay=disable-wifi";
                let s = self.config.settings.read().clone();
                let should_be_disabled = s.wifi.disable_internal;
                let is_disabled = content.contains(disable_wifi_cmd);

                if should_be_disabled && !is_disabled {
                    info!(
                        "Disabling internal Wi-Fi in {} (Reboot required)",
                        boot_config
                    );
                    let new_content = format!("{}\n{}\n", content.trim(), disable_wifi_cmd);
                    if let Err(e) = std::fs::write(boot_config, new_content) {
                        tracing::error!("Failed to write to {}: {}", boot_config, e);
                    }
                } else if !should_be_disabled && is_disabled {
                    info!(
                        "Enabling internal Wi-Fi in {} (Reboot required)",
                        boot_config
                    );
                    let new_content = content
                        .lines()
                        .filter(|line| !line.contains(disable_wifi_cmd))
                        .collect::<Vec<_>>()
                        .join("\n");
                    if let Err(e) = std::fs::write(boot_config, new_content) {
                        tracing::error!("Failed to write to {}: {}", boot_config, e);
                    }
                }
            }
        }

        // 0. Setup Wi-Fi if needed
        {
            let s = self.config.settings.read().clone();
            if !s.wifi.ssid.is_empty() && !s.wifi.configured {
                info!("Attempting to configure Wi-Fi for SSID: {}", s.wifi.ssid);

                std::process::Command::new("sudo")
                    .args(["raspi-config", "nonint", "do_wifi_country", "FR"])
                    .output()
                    .ok();
                std::process::Command::new("sudo")
                    .args(["rfkill", "unblock", "wifi"])
                    .output()
                    .ok();
                std::thread::sleep(std::time::Duration::from_secs(2));

                let clean_ssid: String = s
                    .wifi
                    .ssid
                    .chars()
                    .filter(|&c| c != '\r' && c != '\n' && c != '\0')
                    .collect();
                let clean_pass: String = s
                    .wifi
                    .password
                    .chars()
                    .filter(|&c| c != '\r' && c != '\n' && c != '\0')
                    .collect();
                let mut safe_ssid: String = clean_ssid
                    .chars()
                    .map(|c| {
                        if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                            c
                        } else {
                            '_'
                        }
                    })
                    .collect();
                safe_ssid = safe_ssid.trim_start_matches(['-', '.']).to_string();
                if safe_ssid.is_empty() {
                    safe_ssid = "wifi_default".to_string();
                }

                let nm_content = format!(
                    "[connection]\nid={safe_ssid}\ntype=wifi\nautoconnect=true\n\n\
                    [wifi]\nmode=infrastructure\nssid={ssid}\n\n\
                    [wifi-security]\nkey-mgmt=wpa-psk\npsk={pass}\n\n\
                    [ipv4]\nmethod=auto\n\n\
                    [ipv6]\naddr-gen-mode=default\nmethod=auto\n",
                    safe_ssid = safe_ssid,
                    ssid = clean_ssid,
                    pass = clean_pass
                );

                let profile_path = format!(
                    "/etc/NetworkManager/system-connections/{}.nmconnection",
                    safe_ssid
                );
                if let Err(e) = std::fs::write(&profile_path, nm_content) {
                    tracing::error!("Failed to write NetworkManager profile: {}", e);
                } else {
                    std::process::Command::new("sudo")
                        .args(["chmod", "600", &profile_path])
                        .output()
                        .ok();
                    std::process::Command::new("sudo")
                        .args(["nmcli", "connection", "reload"])
                        .output()
                        .ok();
                    let output = std::process::Command::new("sudo")
                        .args(["nmcli", "connection", "up", "--", &safe_ssid])
                        .output()
                        .ok();

                    if let Some(out) = output {
                        if out.status.success() {
                            info!("Connected to Wi-Fi successfully!");
                            let mut ws = self.config.settings.write();
                            ws.wifi.configured = true;
                            drop(ws);
                            self.config.save();
                        } else {
                            let stderr = String::from_utf8_lossy(&out.stderr);
                            tracing::error!("Failed to bring up Wi-Fi connection: {}", stderr);
                        }
                    }
                }
            }
        }

        let local_ip = get_local_ip();
        info!("ArcadeMatrix RPi IP Address: {}", local_ip);

        // Start API server in its own thread, strictly single-threaded.
        // We use a custom current_thread Tokio runtime for Actix to prevent it from
        // spawning a multi-threaded reactor that spans all CPU cores and chokes Wi-Fi IRQs.
        // This perfectly matches the Python Flask behavior.
        let config_clone = Arc::clone(&self.config);
        std::thread::Builder::new()
            .name("api-server".to_string())
            .spawn(move || {
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .unwrap();
                let sys = actix_web::rt::System::with_tokio_rt(|| rt);
                let api_port: u16 = std::env::var("ARCADEMATRIX_HTTP_PORT")
                    .ok()
                    .and_then(|v| v.parse::<u16>().ok())
                    .filter(|&p| p > 0)
                    .unwrap_or(8080);
                if let Err(e) = sys.block_on(run_server(config_clone, api_port)) {
                    tracing::error!("API Server crashed: {}", e);
                }
            })
            .expect("Failed to spawn API thread");

        // Start MQTT client background worker
        crate::engines::frontend_sync::start_mqtt_client(Arc::clone(&self.config));

        // Eagerly restore persisted Vintage Signs global configuration before H-Core spawns
        // so signs/state.json I/O and any pinned .vsg decode never touch the render thread.
        let _ = crate::engines::sign::SignPreemptController::global();

        // Graceful shutdown flag, shared with the render loop.
        let running = Arc::new(std::sync::atomic::AtomicBool::new(true));

        let running_for_carousel = Arc::clone(&running);
        let _ = std::thread::Builder::new()
            .name("sign-carousel".to_string())
            .spawn(move || {
                while running_for_carousel.load(Ordering::Relaxed) {
                    std::thread::sleep(std::time::Duration::from_secs(1));
                    crate::engines::sign::SignPreemptController::global().advance_carousel_if_due();
                }
            });

        // Oneshot used by the render thread to notify the async runtime that it
        // exited on its own (e.g. a configuration change set reload_flag). Without
        // it, run() would await the shutdown signals forever after a self-restart.
        let (render_done_tx, render_done_rx) = tokio::sync::oneshot::channel::<()>();

        // Run the render loop in a dedicated OS thread, completely isolated from
        // the tokio async runtime. This is the same architecture as Python where
        // the matrix render loop runs in the main thread and the web server in a
        // daemon thread. This prevents tokio from scheduling async I/O tasks
        // (HTTP, MQTT, Wi-Fi IRQs) in the same OS thread as the LED DMA engine.
        let config_for_render = Arc::clone(&self.config);
        let running_for_render = Arc::clone(&running);
        let render_handle = std::thread::Builder::new()
            .name("matrix-render".to_string())
            .stack_size(8 * 1024 * 1024) // 8MB stack for render thread
            .spawn(move || {
                // No CPU pinning here: we rely on the kernel's isolcpus=3 (set by autoInstall.sh)
                // to reserve core 3 for the hzeller DMA thread, exactly like the Python version.
                // The OS scheduler freely distributes our render thread and other work across
                // the remaining cores (0, 1, 2).
                Self::render_loop(config_for_render, local_ip, running_for_render);
                let _ = render_done_tx.send(());
            })
            .expect("Failed to spawn render thread");

        // Await either an OS shutdown signal or the render loop self-exiting.
        //
        // We AWAIT here rather than blocking on render_handle.join(). This is
        // critical: main() uses a `current_thread` Tokio runtime, so blocking the
        // main thread would starve the signal futures and SIGTERM would never be
        // observed. systemd would then SIGKILL us after its stop timeout, skipping
        // the LED matrix destructor and leaving GPIO/DMA locked -> the next start
        // fails with "Couldn't create LedMatrix" and falls back to a black screen.
        #[cfg(unix)]
        {
            let mut sigterm =
                tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
            let mut sigint =
                tokio::signal::unix::signal(tokio::signal::unix::SignalKind::interrupt())?;
            tokio::select! {
                _ = sigterm.recv() => tracing::info!("SIGTERM received, shutting down."),
                _ = sigint.recv() => tracing::info!("SIGINT received, shutting down."),
                _ = render_done_rx => tracing::info!("Render loop exited on its own (self-restart)."),
            }
        }
        #[cfg(not(unix))]
        {
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {}
                _ = render_done_rx => {}
            }
        }

        // Ask the render loop to stop and wait for it, so the LED matrix
        // destructor runs and releases GPIO/DMA cleanly before we exit.
        running.store(false, std::sync::atomic::Ordering::SeqCst);
        let _ = render_handle.join();
        Ok(())
    }
}

struct ResolvedRotationEntry {
    handle: EngineHandle,
    duration_sec: u32,
    overlays: crate::core::config::OverlayConfig,
}

struct RuntimeSnapshot {
    rotation: Vec<ResolvedRotationEntry>,
    system: crate::core::config::SystemConfig,
    mqtt: crate::core::config::MqttConfig,
    display_rotation: u8,
    resolved_ui_scale: u32,
    slot_transition: String,
    slot_transition_duration_ms: u32,
    mqtt_handle: EngineHandle,
    marquee_handle: EngineHandle,
    ingame_showcase_handle: EngineHandle,
    sync_celebration_handle: EngineHandle,
    sign_preempt_handle: EngineHandle,
}

#[inline]
pub fn normalize_rotation(val: u32) -> u8 {
    match val {
        90 | 1 => 1,
        180 | 2 => 2,
        270 | 3 => 3,
        _ => 0,
    }
}

fn build_runtime_snapshot(
    config: &Config,
    engine_runtime: &mut EngineRuntime,
    surface: &mut dyn IDrawingSurface,
) -> RuntimeSnapshot {
    let settings = config.settings.read();
    let display_rotation = normalize_rotation(settings.matrix.rotation);
    let resolved_ui_scale = settings
        .matrix
        .ui_scale
        .resolve(surface.physical_width(), surface.physical_height());
    surface.set_rotation(display_rotation);
    surface.set_ui_scale(resolved_ui_scale);
    let mut ctx = crate::core::engine_contract::EngineContext { surface, config };

    let active_instance_ids: std::collections::HashSet<&str> = settings
        .rotation
        .iter()
        .map(|r| r.instance_id.as_str())
        .collect();

    for inst in &settings.instances {
        if active_instance_ids.contains(inst.instance_id.as_str()) {
            let handle =
                engine_runtime.register_instance_handle(&inst.instance_id, &inst.engine_id);
            engine_runtime.init_instance(handle, &mut ctx, &inst.config);
        }
    }
    let mqtt_handle = engine_runtime.register_instance_handle("mqtt_message", "message");
    let empty_cfg = std::collections::HashMap::new();
    engine_runtime.init_instance(mqtt_handle, &mut ctx, &empty_cfg);

    let marquee_handle = engine_runtime.register_instance_handle("marquee", "marquee");
    engine_runtime.init_instance(marquee_handle, &mut ctx, &empty_cfg);

    let ingame_showcase_handle =
        engine_runtime.register_instance_handle("ingame_showcase", "frontend_sync");
    engine_runtime.init_instance(ingame_showcase_handle, &mut ctx, &empty_cfg);

    let sync_celebration_handle =
        engine_runtime.register_instance_handle("sync_celebration", "sync_celebration");
    engine_runtime.init_instance(sync_celebration_handle, &mut ctx, &empty_cfg);

    let sign_preempt_handle =
        engine_runtime.register_instance_handle("__sign_preempt__", "sign_preempt");
    engine_runtime.init_instance(sign_preempt_handle, &mut ctx, &empty_cfg);

    engine_runtime.prune_inactive_instances(
        &active_instance_ids,
        &[
            mqtt_handle,
            marquee_handle,
            ingame_showcase_handle,
            sync_celebration_handle,
            sign_preempt_handle,
        ],
    );

    let mut rotation = Vec::with_capacity(settings.rotation.len());
    for entry in &settings.rotation {
        if let Some(inst) = settings
            .instances
            .iter()
            .find(|i| i.instance_id == entry.instance_id)
        {
            let handle =
                engine_runtime.register_instance_handle(&inst.instance_id, &inst.engine_id);
            rotation.push(ResolvedRotationEntry {
                handle,
                duration_sec: if entry.duration_sec > 0 {
                    entry.duration_sec
                } else {
                    10
                },
                overlays: entry.overlays.clone(),
            });
        }
    }

    RuntimeSnapshot {
        rotation,
        system: settings.system.clone(),
        mqtt: settings.mqtt.clone(),
        display_rotation,
        resolved_ui_scale,
        slot_transition: settings.matrix.slot_transition.clone(),
        slot_transition_duration_ms: settings.matrix.slot_transition_duration_ms,
        mqtt_handle,
        marquee_handle,
        ingame_showcase_handle,
        sync_celebration_handle,
        sign_preempt_handle,
    }
}

impl ArcadeMatrixApp {
    fn render_loop(
        config: Arc<Config>,
        local_ip: String,
        running: Arc<std::sync::atomic::AtomicBool>,
    ) {
        // Initialize hardware surface
        let mut surface: Box<dyn IDrawingSurface> = {
            const MAX_INIT_ATTEMPTS: u32 = 30;
            let mut attempt = 0u32;
            loop {
                let matrix_cfg = config.settings.read().matrix.clone();
                match create_surface(&matrix_cfg) {
                    Ok(s) => break s,
                    Err(e) => {
                        attempt += 1;
                        if attempt >= MAX_INIT_ATTEMPTS {
                            tracing::error!(
                                "Failed to initialize surface after {} attempts: {} — falling back to MockSurface",
                                attempt,
                                e
                            );
                            let (fb_w, fb_h) = matrix_cfg.effective_physical_dimensions();
                            let mut mock = MockSurface::new(fb_w, fb_h);
                            mock.set_rotation(normalize_rotation(matrix_cfg.rotation));
                            let fb_scale = matrix_cfg.ui_scale.resolve(fb_w, fb_h);
                            break Box::new(crate::core::matrix::ScaledDrawingSurface::new(
                                Box::new(mock),
                                fb_scale,
                            ));
                        }
                        tracing::warn!(
                            "Surface init failed (attempt {}/{}): {} — previous process may still hold the GPIO, retrying in 1s",
                            attempt,
                            MAX_INIT_ATTEMPTS,
                            e
                        );
                        std::thread::sleep(std::time::Duration::from_secs(1));
                    }
                }
            }
        };

        let phys_width = surface.physical_width();
        let phys_height = surface.physical_height();

        let mut arbiter = DisplayArbiter::new();
        let mut runtime = DisplayRuntime::new();
        let mut engine_runtime = EngineRuntime::new();
        let mut rotation_manager = RotationManager::new();
        let mut slot_transition = crate::core::slot_transition::SlotTransition::default();
        let (initial_rot, initial_scale) = {
            let mat = &config.settings.read().matrix;
            (
                normalize_rotation(mat.rotation),
                mat.ui_scale.resolve(phys_width, phys_height),
            )
        };
        surface.set_rotation(initial_rot);
        surface.set_ui_scale(initial_scale);
        let mut orientation_manager = crate::core::orientation::OrientationManager::new_with_scale(
            phys_width,
            phys_height,
            initial_rot,
            initial_scale,
        );
        let mut overlay_manager = crate::core::overlay_manager::OverlayManager::new(
            orientation_manager.geometry().width(),
            orientation_manager.geometry().height(),
        );
        let mut message_engine = crate::engines::message::MessageEngine::new();

        let mut snapshot = build_runtime_snapshot(&config, &mut engine_runtime, surface.as_mut());
        runtime.on_display_geometry_changed(orientation_manager.geometry(), &mut engine_runtime);
        overlay_manager.on_display_geometry_changed(orientation_manager.geometry());

        let mut mqtt_req_gen = crate::core::types::RequestIdGenerator::new(1001);
        let mut marquee_req_gen = crate::core::types::RequestIdGenerator::new(2001);
        let mut ingame_req_gen = crate::core::types::RequestIdGenerator::new(3001);
        let mut celebration_req_gen = crate::core::types::RequestIdGenerator::new(4001);
        let mut sign_preempt_req_gen = crate::core::types::RequestIdGenerator::new(5001);

        let mut message_sync = ProducerSyncState::INIT;
        let mut marquee_sync = ProducerSyncState::INIT;
        let mut ingame_sync = ProducerSyncState::INIT;
        let mut sign_preempt_sync = ProducerSyncState::INIT;
        let mut last_sign_request_seq: u32 = 0;
        let mut rotation_sync = ProducerSyncState::INIT;
        let mut last_message_payload: Option<
            std::sync::Arc<crate::engines::message::MessagePayload>,
        > = None;
        let mut last_ingame_token: u64 = 0;
        let mut completed_ingame_token: u64 = 0;
        let mut ingame_cooldown_until: Option<std::time::Instant> = None;
        let mut last_celebration_token: u64 = 0;

        // 1. Run interactive Startup Splash Screen
        let active_ip = crate::core::splash::SplashScreen::run(
            surface.as_mut(),
            &running,
            std::time::Duration::from_millis(5500),
            std::time::Duration::from_secs(12),
        );
        info!("ArcadeMatrix RPi Active IP after splash: {}", active_ip);

        // 2. Display startup IP Address banner with the resolved network IP
        let startup_payload = crate::engines::message::MessagePayload::new(
            format!("IP: {}", active_ip),
            "#00ffc8",
            1,
            "left",
            4,
        );

        let start_time = std::time::Instant::now();
        while running.load(Ordering::SeqCst)
            && start_time.elapsed() < std::time::Duration::from_secs(4)
        {
            surface.clear();
            message_engine.render_payload(surface.as_mut(), &startup_payload);
            surface.present();
            std::thread::sleep(std::time::Duration::from_millis(30));
        }

        surface.clear();
        surface.present();

        let mut cached_is_night = crate::core::rotation::is_night_time(
            snapshot.system.night_mode_enabled,
            &snapshot.system.turn_off_at,
            &snapshot.system.wake_up_at,
        );
        let mut last_night_check = std::time::Instant::now();
        let mut last_memory_watchdog = std::time::Instant::now();
        let mut was_composited = false;

        while running.load(Ordering::SeqCst) {
            let frame_start = std::time::Instant::now();

            // Auto-restart if configuration requires hardware reload
            if config.reload_flag.swap(false, Ordering::Relaxed) {
                tracing::info!(
                    "Configuration changed! Restarting application to apply hardware settings..."
                );
                break;
            }

            if config.reset_rotation.swap(false, Ordering::Relaxed) {
                let prev_handles: Vec<EngineHandle> =
                    snapshot.rotation.iter().map(|r| r.handle).collect();
                snapshot = build_runtime_snapshot(&config, &mut engine_runtime, surface.as_mut());
                let new_handles: Vec<EngineHandle> =
                    snapshot.rotation.iter().map(|r| r.handle).collect();
                cached_is_night = crate::core::rotation::is_night_time(
                    snapshot.system.night_mode_enabled,
                    &snapshot.system.turn_off_at,
                    &snapshot.system.wake_up_at,
                );
                last_night_check = std::time::Instant::now();
                if prev_handles == new_handles && !new_handles.is_empty() {
                    rotation_manager.reset_slot_timer();
                } else {
                    rotation_manager.reset();
                }
                for rot_entry in &snapshot.rotation {
                    engine_runtime
                        .set_instance_rotation_budget(rot_entry.handle, rot_entry.duration_sec);
                }
                surface.set_rotation(snapshot.display_rotation);
                surface.set_ui_scale(snapshot.resolved_ui_scale);
                let rot_changed = orientation_manager.set_rotation(snapshot.display_rotation);
                let scale_changed = orientation_manager.set_ui_scale(snapshot.resolved_ui_scale);
                if rot_changed || scale_changed {
                    runtime.on_display_geometry_changed(
                        orientation_manager.geometry(),
                        &mut engine_runtime,
                    );
                    overlay_manager.on_display_geometry_changed(orientation_manager.geometry());
                }
                tracing::info!(
                    "Display orientation/rotation updated to {}° (ui_scale={}x) in real-time.",
                    (snapshot.display_rotation as u32) * 90,
                    snapshot.resolved_ui_scale
                );
            }

            // Standby / Night mode check (cached to avoid Local::now() & time parsing at 50 FPS)
            if last_night_check.elapsed() >= std::time::Duration::from_secs(1) {
                cached_is_night = crate::core::rotation::is_night_time(
                    snapshot.system.night_mode_enabled,
                    &snapshot.system.turn_off_at,
                    &snapshot.system.wake_up_at,
                );
                last_night_check = std::time::Instant::now();
            }
            let is_night = cached_is_night;

            if is_night {
                if snapshot.system.night_brightness == 0 {
                    surface.clear();
                    surface.present();
                    std::thread::sleep(std::time::Duration::from_secs(1));
                    continue;
                } else {
                    surface.set_brightness(snapshot.system.night_brightness as u8);
                }
            } else {
                let bright = config.matrix_brightness.load(Ordering::Relaxed);
                surface.set_brightness(bright as u8);
            }

            // Power check
            if !config.matrix_power.load(Ordering::Relaxed) {
                surface.clear();
                surface.present();
                std::thread::sleep(std::time::Duration::from_millis(100));
                continue;
            }

            // --- PRODUCER SYNCHRONIZATION (EDGE-TRIGGERED, LOCK-FREE, ZERO ALLOCATION) ---

            // 1. Sync MQTT/Message & Marquee Producers from Lock-Free Snapshot
            let producer_snap = config.producer_snapshot.load();
            let forced_mode = producer_snap.forced_mode;

            match forced_mode {
                crate::core::types::ForcedEngineMode::Message => {
                    if marquee_sync.active {
                        arbiter.cancel_request(DisplaySourceId::Marquee, 0);
                        marquee_sync.update(false, 0, EngineHandle::NULL);
                    }
                    if let Some(ref payload) = producer_snap.message_payload {
                        let is_new = match &last_message_payload {
                            Some(last) => !std::sync::Arc::ptr_eq(last, payload),
                            None => true,
                        };
                        if is_new {
                            last_message_payload = Some(std::sync::Arc::clone(payload));
                            let req_id = mqtt_req_gen.next_id();
                            let (lifecycle, duration_ms) = if payload.timeout_seconds > 0 {
                                (RequestLifecycle::Transient, payload.timeout_seconds * 1000)
                            } else {
                                (RequestLifecycle::Persistent, 0)
                            };
                            let req = DisplayRequest::new(
                                DisplaySourceId::Mqtt,
                                req_id,
                                snapshot.mqtt_handle,
                                DisplaySourceId::Mqtt as u8,
                                lifecycle,
                                true,
                                duration_ms,
                            );
                            arbiter.submit_request(req);
                            message_sync.update(true, req_id, snapshot.mqtt_handle);
                        }
                    }
                }
                crate::core::types::ForcedEngineMode::Marquee => {
                    if message_sync.active {
                        arbiter.cancel_request(DisplaySourceId::Mqtt, 0);
                        message_sync.update(false, 0, EngineHandle::NULL);
                        last_message_payload = None;
                    }
                    if !marquee_sync.active {
                        let req_id = marquee_req_gen.next_id();
                        let req = DisplayRequest::new(
                            DisplaySourceId::Marquee,
                            req_id,
                            snapshot.marquee_handle,
                            DisplaySourceId::Mqtt as u8,
                            RequestLifecycle::Persistent,
                            true,
                            0,
                        );
                        arbiter.submit_request(req);
                        marquee_sync.update(true, req_id, snapshot.marquee_handle);
                    }
                }
                crate::core::types::ForcedEngineMode::None => {
                    last_message_payload = None;
                    if message_sync.active {
                        arbiter.cancel_request(DisplaySourceId::Mqtt, 0);
                        message_sync.update(false, 0, EngineHandle::NULL);
                    }
                    if marquee_sync.active {
                        arbiter.cancel_request(DisplaySourceId::Marquee, 0);
                        marquee_sync.update(false, 0, EngineHandle::NULL);
                    }
                }
            }

            // 1b. Sync In-Game Showcase & HighScore/RA Cards Producer (Late Preemption over Marquee/Banner)
            let active_sync_token = producer_snap
                .ingame_showcase
                .as_ref()
                .map(|ig| ig.session_token)
                .or_else(|| {
                    producer_snap
                        .sync_meta
                        .as_ref()
                        .filter(|m| m.has_any_card())
                        .map(|m| m.session_token)
                });

            match active_sync_token {
                Some(tok) => {
                    if tok != last_ingame_token {
                        last_ingame_token = tok;
                        completed_ingame_token = 0;
                        ingame_cooldown_until = None;
                        let req_id = ingame_req_gen.next_id();
                        let req = DisplayRequest::new(
                            DisplaySourceId::InGameShowcase,
                            req_id,
                            snapshot.ingame_showcase_handle,
                            DisplaySourceId::InGameShowcase as u8,
                            RequestLifecycle::Persistent,
                            true,
                            0,
                        );
                        arbiter.submit_request(req);
                        ingame_sync.update(true, req_id, snapshot.ingame_showcase_handle);
                    } else if completed_ingame_token != tok && !ingame_sync.active {
                        if let Some(until) = ingame_cooldown_until {
                            if std::time::Instant::now() >= until {
                                ingame_cooldown_until = None;
                                let req_id = ingame_req_gen.next_id();
                                let req = DisplayRequest::new(
                                    DisplaySourceId::InGameShowcase,
                                    req_id,
                                    snapshot.ingame_showcase_handle,
                                    DisplaySourceId::InGameShowcase as u8,
                                    RequestLifecycle::Persistent,
                                    true,
                                    0,
                                );
                                arbiter.submit_request(req);
                                ingame_sync.update(true, req_id, snapshot.ingame_showcase_handle);
                            }
                        }
                    }
                }
                None => {
                    last_ingame_token = 0;
                    completed_ingame_token = 0;
                    ingame_cooldown_until = None;
                    if ingame_sync.active {
                        arbiter.cancel_request(DisplaySourceId::InGameShowcase, 0);
                        ingame_sync.update(false, 0, EngineHandle::NULL);
                    }
                }
            }

            // 1c. Sync Priority 55 Celebration Producer (Transient 7.5s Preemptive over InGameShowcase/Marquee/Rotation)
            if let Some(ref cel) = producer_snap.sync_celebration {
                if cel.event_token != 0 && cel.event_token != last_celebration_token {
                    last_celebration_token = cel.event_token;
                    let req_id = celebration_req_gen.next_id();
                    let req = DisplayRequest::new(
                        DisplaySourceId::SyncCelebration,
                        req_id,
                        snapshot.sync_celebration_handle,
                        DisplaySourceId::SyncCelebration as u8,
                        RequestLifecycle::Transient,
                        true,
                        cel.duration_ms.max(1000),
                    );
                    arbiter.submit_request(req);
                }
            }

            // 1d. Sync Priority 95 Vintage Arcade Sign Live Preemption Producer (Lock-Free, Zero Allocation)
            {
                let sign_snap =
                    crate::engines::sign::SignPreemptController::global().load_snapshot();
                if sign_snap.pinned {
                    if !sign_preempt_sync.active || sign_snap.request_seq != last_sign_request_seq {
                        last_sign_request_seq = sign_snap.request_seq;
                        let req_id = sign_preempt_req_gen.next_id();
                        let req = DisplayRequest::new(
                            DisplaySourceId::SignPreempt,
                            req_id,
                            snapshot.sign_preempt_handle,
                            DisplaySourceId::SignPreempt as u8,
                            RequestLifecycle::Persistent,
                            true,
                            0,
                        );
                        arbiter.submit_request(req);
                        sign_preempt_sync.update(true, req_id, snapshot.sign_preempt_handle);
                    }
                } else if sign_preempt_sync.active {
                    arbiter.cancel_request(DisplaySourceId::SignPreempt, 0);
                    sign_preempt_sync.update(false, 0, EngineHandle::NULL);
                }
            }

            // 2. Sync Rotation Producer
            let rotation_entry_changed = if !snapshot.rotation.is_empty() {
                let curr_idx = rotation_manager.current_index() % snapshot.rotation.len();
                let rot_entry = &snapshot.rotation[curr_idx];
                let rot_req = rotation_manager
                    .build_rotation_request_with_handle(rot_entry.handle, rot_entry.duration_sec);

                let changed =
                    rotation_sync.has_changed(true, rot_req.request_id, rot_req.engine_handle);
                if changed {
                    arbiter.submit_request(rot_req);
                    rotation_sync.update(true, rot_req.request_id, rot_req.engine_handle);
                }
                changed
            } else if rotation_sync.active {
                arbiter.cancel_request(DisplaySourceId::Rotation, 0);
                rotation_sync.update(false, 0, EngineHandle::NULL);
                false
            } else {
                false
            };

            // 3. Evaluate Arbiter (O(1), zero allocation)
            let decision = arbiter.evaluate(std::time::Instant::now());

            // 4. Transition, Update & Render Active Engine in scoped context
            let mut realtime_cadence;
            let is_finished;
            let self_paced;
            let allows_overlay;
            let wants_clear;
            let has_frame;
            let transition_mode;

            {
                transition_mode =
                    runtime.transition_session(decision, &arbiter, &mut engine_runtime);

                if runtime.active_session().source_id == DisplaySourceId::Rotation
                    && !snapshot.rotation.is_empty()
                    && (transition_mode != TransitionMode::None || rotation_entry_changed)
                {
                    let curr_idx = rotation_manager.current_index() % snapshot.rotation.len();
                    let rot_entry = &snapshot.rotation[curr_idx];
                    let active_handle = runtime.active_session().engine_handle;
                    engine_runtime
                        .set_instance_rotation_budget(active_handle, rot_entry.duration_sec);
                    if rotation_entry_changed && transition_mode == TransitionMode::None {
                        // Single-engine rotation turn boundary: release previous turn's pages,
                        // evaluate RSS watchdog, and activate the new turn cleanly.
                        crate::core::memory::trim_heap();
                        engine_runtime.enforce_memory_watchdog(
                            active_handle,
                            &[
                                snapshot.mqtt_handle,
                                snapshot.marquee_handle,
                                snapshot.ingame_showcase_handle,
                                snapshot.sync_celebration_handle,
                                snapshot.sign_preempt_handle,
                            ],
                            None,
                        );
                        engine_runtime.activate_instance(active_handle);
                    }
                }

                // Periodic RSS watchdog (every 15s) to protect long/infinite single-engine sessions
                if last_memory_watchdog.elapsed() >= std::time::Duration::from_secs(15) {
                    last_memory_watchdog = std::time::Instant::now();
                    engine_runtime.enforce_memory_watchdog(
                        runtime.active_session().engine_handle,
                        &[
                            snapshot.mqtt_handle,
                            snapshot.marquee_handle,
                            snapshot.ingame_showcase_handle,
                            snapshot.sync_celebration_handle,
                            snapshot.sign_preempt_handle,
                        ],
                        None,
                    );
                }

                // Always advance engine state/timers BEFORE querying has_new_frame()
                {
                    let mut ctx = crate::core::engine_contract::EngineContext {
                        surface: surface.as_mut(),
                        config: &config,
                    };
                    runtime.update(&mut engine_runtime, &mut ctx);
                }

                if let Some(engine) =
                    engine_runtime.get_active_instance(runtime.active_session().engine_handle)
                {
                    wants_clear = engine.wants_clear();
                    has_frame = engine.has_new_frame();
                    realtime_cadence = engine.is_realtime();
                    is_finished = engine.is_finished();
                    self_paced = engine.self_paced();
                    allows_overlay = engine.allows_overlay();
                } else {
                    wants_clear = true;
                    has_frame = true;
                    realtime_cadence = false;
                    is_finished = false;
                    self_paced = false;
                    allows_overlay = false;
                }
            }

            // 5. Configure Overlay before rendering so we know if overlay compositing is active
            if decision.source_id == DisplaySourceId::Mqtt
                || decision.source_id == DisplaySourceId::Marquee
            {
                if snapshot.mqtt.allow_overlay {
                    let mut ov = crate::core::config::OverlayConfig::default();
                    ov.fighter = true;
                    overlay_manager.configure(&ov, &snapshot.system);
                } else {
                    overlay_manager.configure(
                        &crate::core::config::OverlayConfig::default(),
                        &snapshot.system,
                    );
                }
            } else if allows_overlay && !snapshot.rotation.is_empty() {
                let curr_idx = rotation_manager.current_index() % snapshot.rotation.len();
                let rot_entry = &snapshot.rotation[curr_idx];
                overlay_manager.configure(&rot_entry.overlays, &snapshot.system);
            } else {
                overlay_manager.configure(
                    &crate::core::config::OverlayConfig::default(),
                    &snapshot.system,
                );
            }

            overlay_manager.update(surface.width(), surface.height());

            let transition_running = slot_transition.is_running();
            let overlay_active = overlay_manager.is_active();
            let overlay_loading = overlay_manager.is_loading();
            let should_render = has_frame
                || transition_mode != TransitionMode::None
                || transition_running
                || overlay_active
                || was_composited;

            if should_render {
                if wants_clear || transition_mode != TransitionMode::None {
                    surface.clear();
                }
                let mut ctx = crate::core::engine_contract::EngineContext {
                    surface: surface.as_mut(),
                    config: &config,
                };
                runtime.render(&mut engine_runtime, &mut ctx);
            }

            // 6. Check rotation advance & In-Game Showcase cycle completion
            if runtime.active_session().source_id == DisplaySourceId::InGameShowcase && is_finished
            {
                if let Some(ref ig) = producer_snap.ingame_showcase {
                    match ig.cycle_mode {
                        crate::core::types::InGameCycleMode::Once => {
                            completed_ingame_token = ig.session_token;
                            arbiter.cancel_request(DisplaySourceId::InGameShowcase, 0);
                            ingame_sync.update(false, 0, EngineHandle::NULL);
                            config.clear_ingame_showcase_if_token(ig.session_token);
                            crate::engines::frontend_sync::notify_ingame_once_completed(
                                ig.session_token,
                            );
                        }
                        crate::core::types::InGameCycleMode::Alternating {
                            marquee_interval_sec,
                        } => {
                            ingame_cooldown_until = Some(
                                std::time::Instant::now()
                                    + std::time::Duration::from_secs(
                                        marquee_interval_sec.max(5) as u64
                                    ),
                            );
                            arbiter.cancel_request(DisplaySourceId::InGameShowcase, 0);
                            ingame_sync.update(false, 0, EngineHandle::NULL);
                        }
                        crate::core::types::InGameCycleMode::Loop => {}
                    }
                } else if let Some(ref meta) = producer_snap.sync_meta {
                    let marq_sec = snapshot
                        .mqtt
                        .ingame_marquee_interval_sec
                        .max(meta.card_duration_sec)
                        .clamp(5, 3600);
                    ingame_cooldown_until = Some(
                        std::time::Instant::now() + std::time::Duration::from_secs(marq_sec as u64),
                    );
                    arbiter.cancel_request(DisplaySourceId::InGameShowcase, 0);
                    ingame_sync.update(false, 0, EngineHandle::NULL);
                } else {
                    arbiter.cancel_request(DisplaySourceId::InGameShowcase, 0);
                    ingame_sync.update(false, 0, EngineHandle::NULL);
                }
            } else if runtime.active_session().source_id == DisplaySourceId::Rotation
                && !snapshot.rotation.is_empty()
            {
                let curr_idx = rotation_manager.current_index() % snapshot.rotation.len();
                let rot_entry = &snapshot.rotation[curr_idx];
                let should_advance = if self_paced {
                    is_finished
                } else {
                    rotation_manager.slot_elapsed()
                        >= std::time::Duration::from_secs(rot_entry.duration_sec as u64)
                        || is_finished
                };
                if should_advance {
                    rotation_manager.advance_len(snapshot.rotation.len());
                    if snapshot.rotation.len() > 1 {
                        slot_transition.configure(
                            &snapshot.slot_transition,
                            snapshot.slot_transition_duration_ms,
                        );
                        slot_transition.start();
                    }
                }
            }

            // The transition covers the gap while the next engine prepares its first frame: a GIF
            // spends it opening a file, which used to show as a blank panel.
            let mut composited_this_frame = false;
            if slot_transition.is_running() {
                slot_transition.render(surface.as_mut());
                realtime_cadence = true;
                composited_this_frame = true;
            }

            if overlay_active {
                overlay_manager.composite(surface.as_mut());
                realtime_cadence = true;
                composited_this_frame = true;
            } else if overlay_loading {
                realtime_cadence = true;
            }
            was_composited = composited_this_frame;
            surface.present();

            // Adaptive frame-paced sleep: realtime engines target ~60fps (16ms),
            // FrontendSync marquee/banner polls at 40ms for <40ms menu browsing latency, static idle at 200ms
            if realtime_cadence {
                let elapsed = frame_start.elapsed();
                let target = std::time::Duration::from_millis(16);
                if elapsed < target {
                    std::thread::sleep(target - elapsed);
                } else {
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
            } else if forced_mode != crate::core::types::ForcedEngineMode::None
                || producer_snap.ingame_showcase.is_some()
            {
                std::thread::sleep(std::time::Duration::from_millis(40));
            } else {
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
        }

        surface.clear();
        surface.present();
        tracing::info!("Render loop exited cleanly.");
    }
}
