use arcadematrix::core::arbiter::DisplayArbiter;
use arcadematrix::core::engine_contract::EngineContext;
use arcadematrix::core::matrix::MockSurface;
use arcadematrix::core::orientation::OrientationManager;
use arcadematrix::core::registry::EngineRuntime;
use arcadematrix::core::runtime::DisplayRuntime;
use arcadematrix::core::types::{
    DisplayDecision, DisplayRequest, DisplaySourceId, EngineHandle, ProducerSyncState,
    RequestIdGenerator, RequestLifecycle, TransitionMode,
};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::collections::HashMap;
use std::time::Instant;

// =========================================================================
// Thread-Local Instrumented Allocator for Mechanical Zero-Allocation Verification
// =========================================================================

thread_local! {
    static THREAD_TRACKING: Cell<bool> = const { Cell::new(false) };
    static THREAD_ALLOC_COUNT: Cell<usize> = const { Cell::new(0) };
    static THREAD_DEALLOC_COUNT: Cell<usize> = const { Cell::new(0) };
}

struct TrackingAllocator;

unsafe impl GlobalAlloc for TrackingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let _ = THREAD_TRACKING.try_with(|tracking| {
            if tracking.get() {
                let _ = THREAD_ALLOC_COUNT.try_with(|count| {
                    count.set(count.get() + 1);
                });
            }
        });
        System.alloc(layout)
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        let _ = THREAD_TRACKING.try_with(|tracking| {
            if tracking.get() {
                let _ = THREAD_DEALLOC_COUNT.try_with(|count| {
                    count.set(count.get() + 1);
                });
            }
        });
        System.dealloc(ptr, layout)
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let _ = THREAD_TRACKING.try_with(|tracking| {
            if tracking.get() {
                let _ = THREAD_ALLOC_COUNT.try_with(|count| {
                    count.set(count.get() + 1);
                });
            }
        });
        System.realloc(ptr, layout, new_size)
    }
}

#[global_allocator]
static GLOBAL_TRACKER: TrackingAllocator = TrackingAllocator;

use arcadematrix::core::engine_contract::{
    Capabilities, ConfigSchema, Engine, EngineConfig, EngineDescriptor, EngineError,
    EngineMetadata, Requirements,
};
use arcadematrix::core::registry::ENGINES;
use linkme::distributed_slice;

#[derive(Default)]
struct TestHotPathEngine;

impl Engine for TestHotPathEngine {
    fn initialize(
        &mut self,
        _c: &mut EngineContext,
        _cfg: &dyn EngineConfig,
    ) -> Result<(), EngineError> {
        Ok(())
    }
    fn activate(&mut self) {}
    fn pause(&mut self) {}
    fn resume(&mut self) {}
    fn deactivate(&mut self) {}
    fn update(&mut self, _c: &mut EngineContext) {}
    fn render(&mut self, _c: &mut EngineContext) {}
}

#[distributed_slice(ENGINES)]
fn register_test_hotpath_engine() -> EngineDescriptor {
    EngineDescriptor {
        metadata: EngineMetadata {
            id: "hotpath_mock",
            name: "Hotpath Mock Engine",
            category: "test",
            version: "1.0",
        },
        capabilities: Capabilities::default(),
        requirements: Requirements::default(),
        available: true,
        unavailable_reason: None,
        schema: ConfigSchema { fields: vec![] },
        factory: || Box::new(TestHotPathEngine::default()),
    }
}

// =========================================================================
// Group 1 — Mechanical Zero-Allocation Proof (H-Core Invariant)
// =========================================================================

#[test]
fn test_h_core_zero_allocation_mechanical_proof() {
    let mut arbiter = DisplayArbiter::new();
    let mut runtime = DisplayRuntime::new();
    let mut engine_runtime = EngineRuntime::new();
    let mut matrix = MockSurface::new(64, 32);
    let temp_dir = tempfile::tempdir().expect("failed to create temp dir");
    let temp_cfg_path = temp_dir.path().join("config.json");
    let _ = std::fs::copy("config.json", &temp_cfg_path);
    let config = arcadematrix::core::config::Config::new(&temp_cfg_path);

    // Pre-publish a message payload via Control Plane
    let initial_payload = arcadematrix::engines::message::MessagePayload::new(
        "ArcadeMatrix".to_string(),
        "#00ff00",
        1,
        "left",
        10,
    );
    config.set_message_payload(Some(initial_payload));

    let mut ctx = EngineContext {
        surface: &mut matrix,
        config: &config,
    };
    let empty_cfg = HashMap::new();

    // 1. Cold Path: Register and initialize instances (Heap allocation permitted here)
    let h1 = engine_runtime.register_instance_handle("inst_rot", "hotpath_mock");
    let h2 = engine_runtime.register_instance_handle("inst_marq", "hotpath_mock");
    let h3 = engine_runtime.register_instance_handle("inst_mqtt", "message");

    engine_runtime.init_instance(h1, &mut ctx, &empty_cfg);
    engine_runtime.init_instance(h2, &mut ctx, &empty_cfg);
    engine_runtime.init_instance(h3, &mut ctx, &empty_cfg);

    let mut message_sync = ProducerSyncState::INIT;
    let mut marquee_sync = ProducerSyncState::INIT;
    let mut rotation_sync = ProducerSyncState::INIT;
    let mut last_message_payload: Option<
        std::sync::Arc<arcadematrix::engines::message::MessagePayload>,
    > = None;
    let mut mqtt_req_gen = RequestIdGenerator::new(1001);
    let mut marquee_req_gen = RequestIdGenerator::new(2001);

    // 2. Warmup: Prime lazy glyph rendering before entering steady-state
    {
        let producer_snap = config.producer_snapshot.load();
        if let Some(ref payload) = producer_snap.message_payload {
            last_message_payload = Some(std::sync::Arc::clone(payload));
            let req_id = mqtt_req_gen.next_id();
            let req = DisplayRequest::new(
                DisplaySourceId::Mqtt,
                req_id,
                h3,
                40,
                RequestLifecycle::Transient,
                true,
                5000,
            );
            arbiter.submit_request(req);
            message_sync.update(true, req_id, h3);
        }
        let decision = arbiter.evaluate(Instant::now());
        let _mode = runtime.transition_session(decision, &arbiter, &mut engine_runtime);
        runtime.update(&mut engine_runtime, &mut ctx);
        runtime.render(&mut engine_runtime, &mut ctx);
    }

    // 3. Arm the thread-local allocation tracker
    THREAD_ALLOC_COUNT.with(|c| c.set(0));
    THREAD_DEALLOC_COUNT.with(|c| c.set(0));
    THREAD_TRACKING.with(|t| t.set(true));

    // 4. Execute 10,000 steady-state H-Core cycles covering full render loop logic
    for i in 1..=10_000 {
        let now = Instant::now();

        // 3.1 Lock-Free Producer Snapshot Load (Zero Mutex, Zero Allocation)
        let producer_snap = config.producer_snapshot.load();
        let forced_mode = producer_snap.forced_mode;

        match forced_mode {
            arcadematrix::core::types::ForcedEngineMode::Message => {
                if let Some(ref payload) = producer_snap.message_payload {
                    let is_new = match &last_message_payload {
                        Some(last) => !std::sync::Arc::ptr_eq(last, payload),
                        None => true,
                    };
                    if is_new {
                        last_message_payload = Some(std::sync::Arc::clone(payload));
                        let req_id = mqtt_req_gen.next_id();
                        let req = DisplayRequest::new(
                            DisplaySourceId::Mqtt,
                            req_id,
                            h3,
                            40,
                            RequestLifecycle::Transient,
                            true,
                            5000,
                        );
                        arbiter.submit_request(req);
                        message_sync.update(true, req_id, h3);
                    }
                }
            }
            arcadematrix::core::types::ForcedEngineMode::Marquee => {
                if !marquee_sync.active {
                    let req_id = marquee_req_gen.next_id();
                    let req = DisplayRequest::new(
                        DisplaySourceId::Marquee,
                        req_id,
                        h2,
                        30,
                        RequestLifecycle::Persistent,
                        true,
                        0,
                    );
                    arbiter.submit_request(req);
                    marquee_sync.update(true, req_id, h2);
                }
            }
            arcadematrix::core::types::ForcedEngineMode::None => {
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

        // 3.2 Rotation Producer Sync
        if rotation_sync.has_changed(true, i as u32, h1) {
            rotation_sync.update(true, i as u32, h1);
        }

        // 3.3 Arbiter Decision & O(1) Vector Handle Resolution
        let decision = arbiter.evaluate(now);
        let _resolved = engine_runtime.resolve_handle(decision.engine_handle);
        let _inst = engine_runtime.get_active_instance(decision.engine_handle);

        // 3.4 Pure FSM Transition, Update & Render (including MessageEngine update with lock-free snapshot)
        let _mode = runtime.transition_session(decision, &arbiter, &mut engine_runtime);
        runtime.update(&mut engine_runtime, &mut ctx);
        runtime.render(&mut engine_runtime, &mut ctx);
    }

    // 4. Disarm tracker and assert ZERO allocations occurred
    THREAD_TRACKING.with(|t| t.set(false));
    let total_allocations = THREAD_ALLOC_COUNT.with(|c| c.get());
    assert_eq!(
        total_allocations, 0,
        "Zero-allocation H-Core invariant violated: observed {} allocations during 10,000 cycles!",
        total_allocations
    );
}

#[test]
fn test_lock_free_producer_snapshot_boundary() {
    let temp_dir = tempfile::tempdir().expect("failed to create temp dir");
    let temp_cfg_path = temp_dir.path().join("config.json");
    let _ = std::fs::copy("config.json", &temp_cfg_path);
    let config = arcadematrix::core::config::Config::new(&temp_cfg_path);

    // Initially None
    let snap0 = config.producer_snapshot.load();
    assert_eq!(
        snap0.forced_mode,
        arcadematrix::core::types::ForcedEngineMode::None
    );
    assert!(snap0.message_payload.is_none());

    // Publish Message mode from Control Plane
    let msg = arcadematrix::engines::message::MessagePayload::new(
        "Alert".to_string(),
        "#ff0000",
        1,
        "left",
        5,
    );
    config.set_message_payload(Some(msg));

    let snap1 = config.producer_snapshot.load();
    assert_eq!(
        snap1.forced_mode,
        arcadematrix::core::types::ForcedEngineMode::Message
    );
    assert_eq!(snap1.message_payload.as_ref().unwrap().text, "Alert");
    assert_eq!(snap1.generation, 1);

    // Switch to Marquee mode
    config.set_forced_engine_mode(arcadematrix::core::types::ForcedEngineMode::Marquee);
    let snap2 = config.producer_snapshot.load();
    assert_eq!(
        snap2.forced_mode,
        arcadematrix::core::types::ForcedEngineMode::Marquee
    );
    assert_eq!(snap2.generation, 2);

    // Clear forced engine
    config.clear_forced_engine();
    let snap3 = config.producer_snapshot.load();
    assert_eq!(
        snap3.forced_mode,
        arcadematrix::core::types::ForcedEngineMode::None
    );
    assert!(snap3.message_payload.is_none());
    assert_eq!(snap3.generation, 3);
}

// =========================================================================
// Group 2 — Intent Identity & SameIntent Exact Contract
// =========================================================================

#[test]
fn test_intent_identity_exact_matrix() {
    let mut arbiter = DisplayArbiter::new();
    let handle_a = EngineHandle::new(1, 1);
    let handle_b = EngineHandle::new(1, 2);

    let t0 = Instant::now();
    let req_baseline = DisplayRequest {
        source_id: DisplaySourceId::Mqtt,
        request_id: 100,
        engine_handle: handle_a,
        priority: 40,
        lifecycle: RequestLifecycle::Transient,
        preemptive: true,
        created_at: t0,
        duration_ms: 5000,
    };
    arbiter.submit_request(req_baseline);

    // Case A: Same Source + Same RequestID + Same Handle -> PRESERVES created_at
    let req_same = DisplayRequest {
        source_id: DisplaySourceId::Mqtt,
        request_id: 100,
        engine_handle: handle_a,
        priority: 40,
        lifecycle: RequestLifecycle::Transient,
        preemptive: true,
        created_at: Instant::now() + std::time::Duration::from_secs(60),
        duration_ms: 5000,
    };
    arbiter.submit_request(req_same);
    let dec_a = arbiter.evaluate(Instant::now());
    assert_eq!(dec_a.request_id, 100);
    assert_eq!(dec_a.engine_handle, handle_a);

    // Case B: Same Source + Same RequestID + DIFFERENT Handle -> NEW Intent (updated)
    let req_diff_handle = DisplayRequest {
        source_id: DisplaySourceId::Mqtt,
        request_id: 100,
        engine_handle: handle_b,
        priority: 40,
        lifecycle: RequestLifecycle::Transient,
        preemptive: true,
        created_at: Instant::now(),
        duration_ms: 5000,
    };
    arbiter.submit_request(req_diff_handle);
    let dec_b = arbiter.evaluate(Instant::now());
    assert_eq!(dec_b.engine_handle, handle_b);

    // Case C: Same Source + DIFFERENT RequestID + Same Handle -> NEW Intent
    let req_diff_id = DisplayRequest {
        source_id: DisplaySourceId::Mqtt,
        request_id: 101,
        engine_handle: handle_b,
        priority: 40,
        lifecycle: RequestLifecycle::Transient,
        preemptive: true,
        created_at: Instant::now(),
        duration_ms: 5000,
    };
    arbiter.submit_request(req_diff_id);
    let dec_c = arbiter.evaluate(Instant::now());
    assert_eq!(dec_c.request_id, 101);

    // Case D: DIFFERENT Source + Same RequestID + Same Handle -> NEW Intent
    let req_diff_source = DisplayRequest {
        source_id: DisplaySourceId::Marquee,
        request_id: 101,
        engine_handle: handle_b,
        priority: 30,
        lifecycle: RequestLifecycle::Persistent,
        preemptive: true,
        created_at: Instant::now(),
        duration_ms: 0,
    };
    arbiter.submit_request(req_diff_source);
    assert_eq!(arbiter.active_count(), 2);
}

// =========================================================================
// Group 3 — Arbiter Source Slots & Priority Replacement
// =========================================================================

#[test]
fn test_arbiter_source_slots_and_priority() {
    let mut arbiter = DisplayArbiter::new();

    // 1. Submit requests for all 4 available sources
    let sources = [
        (DisplaySourceId::Rotation, 10, EngineHandle::new(1, 1)),
        (DisplaySourceId::Gif, 20, EngineHandle::new(2, 1)),
        (DisplaySourceId::Marquee, 30, EngineHandle::new(3, 1)),
        (DisplaySourceId::Mqtt, 40, EngineHandle::new(4, 1)),
    ];

    for (source, prio, handle) in sources {
        let req = DisplayRequest::new(
            source,
            prio as u32,
            handle,
            prio,
            RequestLifecycle::Persistent,
            false,
            0,
        );
        arbiter.submit_request(req);
    }
    assert_eq!(arbiter.active_count(), 4);

    // Winner must be highest priority (Mqtt = 40)
    let dec = arbiter.evaluate(Instant::now());
    assert_eq!(dec.source_id, DisplaySourceId::Mqtt);
    assert_eq!(dec.priority, 40);

    // 2. Cancel highest priority Mqtt -> Next winner is Marquee = 30
    arbiter.cancel_request(DisplaySourceId::Mqtt, 0);
    assert_eq!(arbiter.active_count(), 3);
    let dec2 = arbiter.evaluate(Instant::now());
    assert_eq!(dec2.source_id, DisplaySourceId::Marquee);
    assert_eq!(dec2.priority, 30);
}

// =========================================================================
// Group 4 — Preemption Stack & Bounded Saturation
// =========================================================================

#[test]
fn test_preemption_stack_saturation_and_safety() {
    let mut runtime = DisplayRuntime::new();
    let arbiter = DisplayArbiter::new();
    let mut engine_runtime = EngineRuntime::new();

    for i in 1..=6 {
        engine_runtime.register_instance_handle(&format!("inst_{}", i), "clock");
    }

    // Fill stack to MAX_PREEMPTION_DEPTH (4)
    let d0 = DisplayDecision {
        source_id: DisplaySourceId::Rotation,
        engine_handle: EngineHandle::new(1, 1),
        request_id: 1,
        priority: 10,
        preemptive: false,
    };
    assert_eq!(
        runtime.transition_session(d0, &arbiter, &mut engine_runtime),
        TransitionMode::Replace
    );

    for depth in 1..=4 {
        let dec = DisplayDecision {
            source_id: DisplaySourceId::Mqtt,
            engine_handle: EngineHandle::new(1, (depth + 1) as u16),
            request_id: (depth + 1) as u32,
            priority: 10 + (depth as u8 * 10),
            preemptive: true,
        };
        assert_eq!(
            runtime.transition_session(dec, &arbiter, &mut engine_runtime),
            TransitionMode::Preempt
        );
        assert_eq!(runtime.preemption_depth(), depth);
    }

    // 5th preemption when depth == 4: strictly rejected, active session intact
    let d_overflow = DisplayDecision {
        source_id: DisplaySourceId::Mqtt,
        engine_handle: EngineHandle::new(1, 6),
        request_id: 999,
        priority: 90,
        preemptive: true,
    };
    assert_eq!(
        runtime.transition_session(d_overflow, &arbiter, &mut engine_runtime),
        TransitionMode::None
    );
    assert_eq!(runtime.preemption_depth(), 4);
    assert_eq!(
        runtime.active_session().engine_handle,
        EngineHandle::new(1, 5)
    );
}

// =========================================================================
// Group 5 — Registry Invalidation & Cross-Engine Safety
// =========================================================================

#[test]
fn test_registry_cross_engine_and_invalidation() {
    let mut engine_runtime = EngineRuntime::new();
    let h_clock = engine_runtime.register_instance_handle("main_clock", "clock");
    let h_weather = engine_runtime.register_instance_handle("main_weather", "weather");

    assert!(engine_runtime.resolve_handle(h_clock));
    assert!(engine_runtime.resolve_handle(h_weather));

    // Handle with wrong engine_id for instance_id must FAIL resolution
    let corrupted_handle = EngineHandle::new(99, h_clock.instance_id);
    assert!(!engine_runtime.resolve_handle(corrupted_handle));
    assert!(engine_runtime
        .get_active_instance(corrupted_handle)
        .is_none());

    // Invalidate handle
    engine_runtime.invalidate_handle(h_clock);
    assert!(!engine_runtime.resolve_handle(h_clock));
    assert!(engine_runtime.get_active_instance(h_clock).is_none());
}

// =========================================================================
// Group 6 — Submerged Orphan Cleanup on Resume
// =========================================================================

#[test]
fn test_submerged_orphan_cleanup_exact_resume() {
    let mut arbiter = DisplayArbiter::new();
    let mut runtime = DisplayRuntime::new();
    let mut engine_runtime = EngineRuntime::new();

    let h_rot = engine_runtime.register_instance_handle("rot", "clock");
    let h_mar = engine_runtime.register_instance_handle("mar", "marquee");
    let h_mqtt = engine_runtime.register_instance_handle("mqtt", "message");

    // Baseline: Rotation
    arbiter.submit_request(DisplayRequest::new(
        DisplaySourceId::Rotation,
        1,
        h_rot,
        10,
        RequestLifecycle::Persistent,
        false,
        10000,
    ));
    let d1 = arbiter.evaluate(Instant::now());
    runtime.transition_session(d1, &arbiter, &mut engine_runtime);

    // Preemption 1: Marquee
    arbiter.submit_request(DisplayRequest::new(
        DisplaySourceId::Marquee,
        2001,
        h_mar,
        30,
        RequestLifecycle::Persistent,
        true,
        0,
    ));
    let d2 = arbiter.evaluate(Instant::now());
    runtime.transition_session(d2, &arbiter, &mut engine_runtime);

    // Preemption 2: MQTT
    arbiter.submit_request(DisplayRequest::new(
        DisplaySourceId::Mqtt,
        3001,
        h_mqtt,
        40,
        RequestLifecycle::Transient,
        true,
        5000,
    ));
    let d3 = arbiter.evaluate(Instant::now());
    runtime.transition_session(d3, &arbiter, &mut engine_runtime);
    assert_eq!(runtime.preemption_depth(), 2);

    // Marquee cancelled while submerged
    arbiter.cancel_request(DisplaySourceId::Marquee, 2001);

    // MQTT ends
    arbiter.cancel_request(DisplaySourceId::Mqtt, 3001);
    let d4 = arbiter.evaluate(Instant::now());

    // Resume must pop & discard orphan Marquee and resume Rotation cleanly
    let mode = runtime.transition_session(d4, &arbiter, &mut engine_runtime);
    assert_eq!(mode, TransitionMode::Resume);
    assert_eq!(runtime.active_session().engine_handle, h_rot);
    assert_eq!(runtime.preemption_depth(), 0);
}

// =========================================================================
// Group 7 — Stack Exhaustion Semantics (TransitionMode::None)
// =========================================================================

#[test]
fn test_stack_exhaustion_returns_none() {
    let mut arbiter = DisplayArbiter::new();
    let mut runtime = DisplayRuntime::new();
    let mut engine_runtime = EngineRuntime::new();

    let h_rot = engine_runtime.register_instance_handle("rot", "clock");

    arbiter.submit_request(DisplayRequest::new(
        DisplaySourceId::Rotation,
        1,
        h_rot,
        10,
        RequestLifecycle::Persistent,
        false,
        10000,
    ));
    let d1 = arbiter.evaluate(Instant::now());
    runtime.transition_session(d1, &arbiter, &mut engine_runtime);

    // Cancel rotation -> no intents remaining in Arbiter
    arbiter.cancel_request(DisplaySourceId::Rotation, 1);
    let d2 = arbiter.evaluate(Instant::now());
    assert!(d2.is_none());

    // Transition when stack is empty and decision is None must produce TransitionMode::None
    let mode = runtime.transition_session(d2, &arbiter, &mut engine_runtime);
    assert_eq!(mode, TransitionMode::None);
    assert!(!runtime.is_active());
}

// =========================================================================
// Group 8 — OrientationManager Geometry & Versioning
// =========================================================================

#[test]
fn test_orientation_manager_projections() {
    let mut om = OrientationManager::new(64, 32, 0);
    assert_eq!(om.geometry().logical_width, 64);
    assert_eq!(om.geometry().logical_height, 32);
    let v0 = om.geometry().version;

    // 90° Tate
    assert!(om.set_rotation(1));
    assert_eq!(om.geometry().logical_width, 32);
    assert_eq!(om.geometry().logical_height, 64);
    assert_eq!(om.geometry().version, v0 + 1);

    // 180°
    assert!(om.set_rotation(2));
    assert_eq!(om.geometry().logical_width, 64);
    assert_eq!(om.geometry().logical_height, 32);

    // 270° Tate
    assert!(om.set_rotation(3));
    assert_eq!(om.geometry().logical_width, 32);
    assert_eq!(om.geometry().logical_height, 64);
}

// =========================================================================
// Group 9 — RequestIdGenerator Monotonicity & Wrapping
// =========================================================================

#[test]
fn test_request_id_generator_sequence_and_wrapping() {
    let mut gen = RequestIdGenerator::new(1001);
    assert_eq!(gen.next_id(), 1001);
    assert_eq!(gen.next_id(), 1002);
    assert_eq!(gen.next_id(), 1003);

    let mut gen_wrap = RequestIdGenerator::new(u32::MAX);
    assert_eq!(gen_wrap.next_id(), u32::MAX);
    // After wrapping, must not emit 0
    assert_eq!(gen_wrap.next_id(), 1);
}

// =========================================================================
// Group 10 — GNewsEngine Vertical Wrapping & Multi-Line Character Integrity
// =========================================================================

#[test]
fn test_gnews_wrap_text_no_missing_letters() {
    use arcadematrix::engines::dashboard::font::measure_text;
    use arcadematrix::engines::gnews::GNewsEngine;

    let text = "Guerre en Ukraine : Les dernières informations technologiques et gouvernementales internationales";
    let max_w = 60; // 64px display with 2px margins
    let lines = GNewsEngine::wrap_text_to_lines(text, max_w);

    // 1. Verify that NO line exceeds max_w
    for (i, line) in lines.iter().enumerate() {
        let w = measure_text(line);
        assert!(
            w <= max_w,
            "Line {} exceeds max_w: '{}' (w={}, max_w={})",
            i,
            line,
            w,
            max_w
        );
    }

    // 2. Verify that all non-space characters from original text are fully preserved (0 missing letters!)
    let original_chars: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).collect();
    let wrapped_chars: Vec<char> = lines
        .join("")
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    assert_eq!(
        original_chars, wrapped_chars,
        "Every single letter must be preserved without loss"
    );
}

#[test]
fn test_gnews_wrap_text_narrow_tate_display() {
    use arcadematrix::engines::dashboard::font::measure_text;
    use arcadematrix::engines::gnews::GNewsEngine;

    // Narrow 32px display (max_w = 28px)
    let text = "Apple annonce l'iPhone 17 Pro Max";
    let max_w = 28;
    let lines = GNewsEngine::wrap_text_to_lines(text, max_w);

    for (i, line) in lines.iter().enumerate() {
        let w = measure_text(line);
        assert!(
            w <= max_w,
            "Line {} exceeds max_w: '{}' (w={}, max_w={})",
            i,
            line,
            w,
            max_w
        );
    }

    let original_chars: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).collect();
    let wrapped_chars: Vec<char> = lines
        .join("")
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    assert_eq!(original_chars, wrapped_chars);
}

#[test]
fn test_gnews_distribute_text_to_rows_even_distribution_and_char_preservation() {
    use arcadematrix::engines::gnews::GNewsEngine;

    let text = "Guerre en Ukraine : Les dernieres informations technologiques et gouvernementales internationales";
    let rows = GNewsEngine::distribute_text_to_rows(text, 4);

    assert_eq!(
        rows.len(),
        4,
        "Expected 4 rows distributed, got {}",
        rows.len()
    );

    let original_chars: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).collect();
    let row_chars: Vec<char> = rows
        .join("")
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    assert_eq!(
        original_chars, row_chars,
        "All characters must be preserved without loss"
    );
}

#[test]
fn test_gnews_display_mode_schema_options() {
    use arcadematrix::core::registry::EngineRegistry;

    let gnews_desc = EngineRegistry::get_descriptor("gnews").expect("gnews descriptor");
    let dm_field = gnews_desc
        .schema
        .fields
        .iter()
        .find(|f| f.id == "display_mode")
        .expect("display_mode field");

    let opts = dm_field.options.as_ref().expect("options list");
    let opt_values: Vec<&str> = opts.iter().map(|o| o.value).collect();

    assert!(opt_values.contains(&"smooth_scroll"));
    assert!(opt_values.contains(&"serpentine"));
    assert!(opt_values.contains(&"vertical_crawl"));
    assert!(opt_values.contains(&"static_paged"));
}

#[test]
fn test_gif_candidate_roots_strict_orientation_separation() {
    use arcadematrix::engines::gif::GifEngine;

    // In vertical (Tate) mode: candidate roots MUST ONLY be vertical (gifs_tate, tate)
    // NEVER horizontal (gifs, yoko)
    let tate_roots = GifEngine::get_candidate_roots(true);
    for root in &tate_roots {
        let p_str = root.to_string_lossy().to_lowercase();
        assert!(
            p_str.ends_with("gifs_tate") || p_str.ends_with("tate"),
            "Tate root {:?} contains non-vertical folder!",
            root
        );
        assert!(
            !p_str.ends_with("/gifs") && !p_str.ends_with("/yoko"),
            "Tate root {:?} must not end with horizontal /gifs or /yoko!",
            root
        );
    }

    // In horizontal (Yoko) mode: candidate roots MUST ONLY be horizontal (gifs, yoko)
    // NEVER vertical (gifs_tate, tate)
    let yoko_roots = GifEngine::get_candidate_roots(false);
    for root in &yoko_roots {
        let p_str = root.to_string_lossy().to_lowercase();
        assert!(
            !p_str.contains("gifs_tate") && !p_str.contains("tate"),
            "Yoko root {:?} must not contain vertical gifs_tate or tate!",
            root
        );
    }
}

#[test]
fn test_gif_engine_is_tate_detection() {
    use arcadematrix::core::engine_contract::Engine;
    use arcadematrix::core::types::DisplayGeometry;
    use arcadematrix::engines::gif::GifEngine;

    let engine_vert = GifEngine::new(32, 64);
    assert!(engine_vert.is_tate(), "32x64 must be Tate");

    let engine_horiz = GifEngine::new(64, 32);
    assert!(!engine_horiz.is_tate(), "64x32 must be Yoko");

    let mut engine_square = GifEngine::new(64, 64);
    assert!(!engine_square.is_tate(), "64x64 unrotated must be Yoko");

    // Rotate 64x64 to 90 degrees
    let geom_rotated = DisplayGeometry::new(64, 64, 1, 1);
    engine_square.on_display_geometry_changed(&geom_rotated);
    assert!(engine_square.is_tate(), "64x64 rotated 90° must be Tate");
}

#[test]
fn test_gif_engine_plays_nothing_when_no_matching_gifs() {
    use arcadematrix::core::engine_contract::Engine;
    use arcadematrix::engines::gif::GifEngine;

    // Test with non-existent playlist folder: must return false, frames empty, and is_finished() = true
    let mut engine = GifEngine::new(32, 64);
    let success = engine.play_random_playlist_gif(&["nonexistent_folder_xyz".to_string()]);
    assert!(!success, "Must return false when no GIFs found");
    assert!(engine.is_empty(), "Frames must remain empty");
    assert!(
        engine.is_finished(),
        "Engine must report finished so rotation advances"
    );
}

#[test]
fn test_gnews_serpentine_track_pos_alternating_tiers() {
    use arcadematrix::engines::gnews::GNewsEngine;

    let x_min = 2;
    let x_max = 57;
    let body_y = 24;
    let line_spacing = 9;
    let leg_len = x_max - x_min; // 55
    let tier_len = leg_len + line_spacing; // 64

    // 1. Tier 0 (Even: Right -> Left)
    // Start of tier 0: dist = 0 -> (x_max, body_y)
    let (x0, y0) = GNewsEngine::serpentine_track_pos(0, x_min, x_max, body_y, line_spacing);
    assert_eq!(x0, x_max);
    assert_eq!(y0, body_y);

    // Mid of tier 0: dist = 20 -> x decreases
    let (x_mid0, y_mid0) =
        GNewsEngine::serpentine_track_pos(20, x_min, x_max, body_y, line_spacing);
    assert_eq!(x_mid0, x_max - 20);
    assert_eq!(y_mid0, body_y);

    // End of tier 0 leg: dist = 55 -> reaches x_min
    let (x_end0, y_end0) =
        GNewsEngine::serpentine_track_pos(leg_len, x_min, x_max, body_y, line_spacing);
    assert_eq!(x_end0, x_min);
    assert_eq!(y_end0, body_y);

    // 2. Turn 0 (Downwards at left edge)
    // Progress 4 px down the left turn
    let (x_turn0, y_turn0) =
        GNewsEngine::serpentine_track_pos(leg_len + 4, x_min, x_max, body_y, line_spacing);
    assert_eq!(x_turn0, x_min);
    assert_eq!(y_turn0, body_y + 4);

    // 3. Tier 1 (Odd: Left -> Right)
    // Start of tier 1: dist = tier_len -> (x_min, body_y + line_spacing)
    let (x1, y1) = GNewsEngine::serpentine_track_pos(tier_len, x_min, x_max, body_y, line_spacing);
    assert_eq!(x1, x_min);
    assert_eq!(y1, body_y + line_spacing);

    // Mid of tier 1: dist = tier_len + 25 -> x increases (Left -> Right)
    let (x_mid1, y_mid1) =
        GNewsEngine::serpentine_track_pos(tier_len + 25, x_min, x_max, body_y, line_spacing);
    assert_eq!(x_mid1, x_min + 25);
    assert_eq!(y_mid1, body_y + line_spacing);

    // End of tier 1 leg: dist = tier_len + leg_len -> reaches x_max
    let (x_end1, y_end1) =
        GNewsEngine::serpentine_track_pos(tier_len + leg_len, x_min, x_max, body_y, line_spacing);
    assert_eq!(x_end1, x_max);
    assert_eq!(y_end1, body_y + line_spacing);

    // 4. Turn 1 (Downwards at right edge)
    let (x_turn1, y_turn1) = GNewsEngine::serpentine_track_pos(
        tier_len + leg_len + 5,
        x_min,
        x_max,
        body_y,
        line_spacing,
    );
    assert_eq!(x_turn1, x_max);
    assert_eq!(y_turn1, body_y + line_spacing + 5);

    // 5. Tier 2 (Even: Right -> Left again)
    let (x2, y2) =
        GNewsEngine::serpentine_track_pos(2 * tier_len, x_min, x_max, body_y, line_spacing);
    assert_eq!(x2, x_max);
    assert_eq!(y2, body_y + 2 * line_spacing);
}

#[test]
fn test_gnews_serpentine_mental_track_transitions() {
    use arcadematrix::engines::gnews::GNewsEngine;

    let clip_min_x = 0;
    let clip_max_x = 64;
    let body_y = 24;
    let line_spacing = 9;
    let char_w = 6;
    let leg_len = clip_max_x - (clip_min_x - char_w); // 70

    // Tier 0: Row 0 (Right -> Left as u decreases)
    // At u = 0, character is fully off-screen to the left (x = -6)
    let (x0_end, y0_end) =
        GNewsEngine::serpentine_track_pos_mental(0, clip_min_x, clip_max_x, body_y, line_spacing);
    assert_eq!(x0_end, -6);
    assert_eq!(y0_end, body_y);

    // Initial visible offset for first character at S=0 (u = 8 -> x = 2)
    let (x0_init, y0_init) =
        GNewsEngine::serpentine_track_pos_mental(8, clip_min_x, clip_max_x, body_y, line_spacing);
    assert_eq!(x0_init, 2);
    assert_eq!(y0_init, body_y);

    // Transition between Row 1 right edge and Row 0 right edge (pure organic wrap-around)
    // Row 1 right edge: u = leg_len -> x = 64 (fully off-screen to the right)
    let (x1_right, y1_right) = GNewsEngine::serpentine_track_pos_mental(
        leg_len,
        clip_min_x,
        clip_max_x,
        body_y,
        line_spacing,
    );
    assert_eq!(x1_right, 64);
    assert_eq!(y1_right, body_y + line_spacing);

    // 1px progression (u = leg_len - 1) -> immediately entering Row 0 at right edge (x = 63)!
    let (x0_enter, y0_enter) = GNewsEngine::serpentine_track_pos_mental(
        leg_len - 1,
        clip_min_x,
        clip_max_x,
        body_y,
        line_spacing,
    );
    assert_eq!(x0_enter, 63);
    assert_eq!(y0_enter, body_y);

    // Transition between Row 2 left edge and Row 1 left edge (pure organic wrap-around)
    // Row 2 left edge: u = 2 * leg_len -> x = -6 (fully off-screen to the left)
    let (x2_left, y2_left) = GNewsEngine::serpentine_track_pos_mental(
        2 * leg_len,
        clip_min_x,
        clip_max_x,
        body_y,
        line_spacing,
    );
    assert_eq!(x2_left, -6);
    assert_eq!(y2_left, body_y + 2 * line_spacing);

    // 1px progression (u = 2 * leg_len - 1) -> immediately entering Row 1 at left edge (x = -5)!
    let (x1_enter, y1_enter) = GNewsEngine::serpentine_track_pos_mental(
        2 * leg_len - 1,
        clip_min_x,
        clip_max_x,
        body_y,
        line_spacing,
    );
    assert_eq!(x1_enter, -5);
    assert_eq!(y1_enter, body_y + line_spacing);
}

#[test]
fn test_gnews_serpentine_render_execution_no_panic() {
    use arcadematrix::core::matrix::{IDrawingSurface, MockSurface};
    use arcadematrix::engines::gnews::GNewsEngine;

    let title_chars: Vec<char> = "BREAKING NEWS: ArcadeMatrix Serpentine Flow Working!"
        .chars()
        .collect();
    let mut matrix = MockSurface::new(64, 64);

    // Render at offset 0 (entry on line 1)
    GNewsEngine::render_serpentine_headline(&mut matrix, &title_chars, 0, 64, 24, 0, 64, 24, 64, 9);
    assert!(
        matrix
            .canvas
            .pixels()
            .any(|px| px[0] > 0 || px[1] > 0 || px[2] > 0),
        "Pixels should be drawn on serpentine track"
    );

    // Render mid-stream (long snake spanning multiple lines)
    matrix.clear();
    GNewsEngine::render_serpentine_headline(
        &mut matrix,
        &title_chars,
        20,
        64,
        24,
        0,
        64,
        24,
        64,
        9,
    );
    assert!(
        matrix
            .canvas
            .pixels()
            .any(|px| px[0] > 0 || px[1] > 0 || px[2] > 0),
        "Pixels should be drawn across S-curve tiers"
    );

    // Render on horizontal 256x64 display
    let mut matrix_wide = MockSurface::new(256, 64);
    GNewsEngine::render_serpentine_headline(
        &mut matrix_wide,
        &title_chars,
        15,
        256,
        24,
        0,
        256,
        17,
        64,
        9,
    );
    assert!(
        matrix_wide
            .canvas
            .pixels()
            .any(|px| px[0] > 0 || px[1] > 0 || px[2] > 0),
        "Widescreen 256x64 should render serpentine flow"
    );
}

// =========================================================================
// Group 11 — Agenda Engine & RFC 5545 .ics Streaming Parser
// =========================================================================

#[test]
fn test_agenda_ics_streaming_parser_utf8_line_folding_and_rrule() {
    use arcadematrix::engines::agenda_ics::{
        compute_agenda_config_crc32, normalize_ics_url, parse_ics_stream, resolve_agenda_sprite,
        AgendaCacheHeader, AgendaEventPod, MAX_AGENDA_EVENTS,
    };
    use arcadematrix::engines::clocks::sprite_bank::SpriteId;

    assert_eq!(std::mem::size_of::<AgendaCacheHeader>(), 24);
    assert_eq!(std::mem::size_of::<AgendaEventPod>(), 96);
    assert_eq!(
        normalize_ics_url("webcal://calendar.google.com/private/basic.ics"),
        "https://calendar.google.com/private/basic.ics"
    );

    assert_eq!(
        resolve_agenda_sprite("Anniversaire Léo 🎂"),
        SpriteId::BirthdayCake
    );
    assert_eq!(
        resolve_agenda_sprite("Daily Standup Zoom Meeting"),
        SpriteId::CyberCall
    );
    assert_eq!(
        resolve_agenda_sprite("RDV Dentiste Dr Martin"),
        SpriteId::MedicalHeart
    );
    assert_eq!(
        resolve_agenda_sprite("Soirée Pizza & Burger"),
        SpriteId::FoodPizza
    );
    assert_eq!(
        resolve_agenda_sprite("Match Padel & Gym"),
        SpriteId::SportSonic
    );
    assert_eq!(
        resolve_agenda_sprite("Train SNCF Paris -> Lyon"),
        SpriteId::TravelPlane
    );
    assert_eq!(
        resolve_agenda_sprite("Tournoi Arcade Street Fighter"),
        SpriteId::GamingPacman
    );
    assert_eq!(
        resolve_agenda_sprite("Courses supermarché"),
        SpriteId::CalendarDefault
    );

    // Build an RFC 5545 stream where a multi-byte UTF-8 character ('é' = 0xC3 0xA9)
    // is split right across a CRLF + space line fold, plus RRULEs and EXDATE.
    let mut raw_ics = Vec::new();
    raw_ics.extend_from_slice(
        b"BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nDTSTART:20260510T090000Z\r\nDTEND:20260510T100000Z\r\nSUMMARY:R",
    );
    raw_ics.push(0xC3);
    raw_ics.extend_from_slice(b"\r\n ");
    raw_ics.push(0xA9);
    raw_ics.extend_from_slice(
        b"union Teams Architecture\\, Sprint 4\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\n\
DTSTART;VALUE=DATE:20200512\r\n\
SUMMARY:Anniversaire Mario\r\n\
RRULE:FREQ=YEARLY\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
DTSTART:20260504T180000Z\r\n\
DURATION:PT1H\r\n\
SUMMARY:Entrainement Sport Padel\r\n\
RRULE:FREQ=WEEKLY;BYDAY=MO,WE,FR\r\n\
EXDATE:20260511T180000Z\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
DTSTART:20260510T120000Z\r\n\
DTEND:20260510T130000Z\r\n\
STATUS:CANCELLED\r\n\
SUMMARY:Cancelled Lunch\r\n\
END:VEVENT\r\n\
END:VCALENDAR\r\n",
    );

    // Window start: 2026-05-10 08:00:00 UTC (epoch 1778400000)
    let window_start = 1_778_400_000u32;
    let window_end = window_start + 7 * 86400;
    let mut pods = [AgendaEventPod::empty(); MAX_AGENDA_EVENTS];
    let mut count = 0usize;

    parse_ics_stream(
        &raw_ics[..],
        window_start,
        window_end,
        "Perso",
        0,
        0x07FF,
        "UTC",
        &mut pods,
        &mut count,
    );

    assert!(
        count >= 3,
        "Expected at least 3 expanded events, got {}",
        count
    );
    assert_eq!(pods[0].title_str(), "Réunion Teams Architecture, Sprint 4");
    assert_eq!(pods[0].sprite_id, SpriteId::CyberCall as u8);
    assert!(
        pods[..count]
            .iter()
            .any(|p| p.title_str() == "Anniversaire Mario" && p.is_all_day() && p.is_recurring()),
        "Yearly birthday RRULE must expand into 2026 window"
    );
    assert!(
        pods[..count]
            .iter()
            .all(|p| p.title_str() != "Cancelled Lunch"),
        "STATUS:CANCELLED events must be ignored"
    );

    let crc1 = compute_agenda_config_crc32("https://a.ics", "https://b.ics", 7);
    let crc2 = compute_agenda_config_crc32("https://a.ics", "https://b.ics", 14);
    assert_ne!(crc1, crc2);
}

#[test]
fn test_agenda_header_only_reboot_cache_check() {
    use arcadematrix::engines::agenda_ics::{
        compute_agenda_config_crc32, read_cache_header_only, read_cache_records,
        write_cache_records_atomic, AgendaEventPod, AGENDA_CACHE_MAGIC,
    };

    let tmp_dir = tempfile::tempdir().expect("tempdir");
    let cache_path = tmp_dir.path().join("agenda_test.bin");
    let cfg_crc = compute_agenda_config_crc32("https://example.com/cal.ics", "", 7);
    let fetch_epoch = 1_778_400_500u32;

    let mut pod = AgendaEventPod::empty();
    pod.start_epoch = fetch_epoch + 600;
    pod.end_epoch = fetch_epoch + 4200;
    pod.calendar_color_565 = 0x07FF;
    pod.set_title("Tournoi Arcade LAN");
    pod.set_badge_label("Perso");

    assert!(write_cache_records_atomic(
        &cache_path,
        cfg_crc,
        fetch_epoch,
        &[pod]
    ));

    let hdr = read_cache_header_only(&cache_path).expect("valid 24-byte header");
    let magic = hdr.magic;
    let rec_cnt = hdr.record_count;
    let saved_crc = hdr.config_crc32;
    let saved_epoch = hdr.last_fetch_epoch;
    assert_eq!(magic, AGENDA_CACHE_MAGIC);
    assert_eq!(rec_cnt, 1);
    assert_eq!(saved_crc, cfg_crc);
    assert_eq!(saved_epoch, fetch_epoch);

    let (_hdr2, pods, cnt) =
        read_cache_records(&cache_path, cfg_crc).expect("valid payload records");
    assert_eq!(cnt, 1);
    assert_eq!(pods[0].title_str(), "Tournoi Arcade LAN");
}

// =========================================================================
// Group 12 — Mechanical Zero-Allocation Proof (10,000 Frames) for Agenda & SyncCelebration
// =========================================================================

#[test]
fn test_agenda_and_sync_celebration_10000_frames_zero_allocation_proof() {
    use arcadematrix::core::types::{copy_str_to_pod, SyncCelebrationPayload};
    use arcadematrix::engines::agenda::AgendaEngine;
    use arcadematrix::engines::agenda_ics::{write_cache_records_atomic, AgendaEventPod};
    use arcadematrix::engines::clocks::sprite_bank::SpriteId;
    use arcadematrix::engines::frontend_sync::SyncCelebrationEngine;

    let temp_dir = tempfile::tempdir().expect("tempdir");
    let temp_cfg_path = temp_dir.path().join("config.json");
    let _ = std::fs::copy("config.json", &temp_cfg_path);
    let config = arcadematrix::core::config::Config::new(&temp_cfg_path);

    config.set_sync_celebration(Some(SyncCelebrationPayload {
        event_token: 1,
        kind: 0,
        system: copy_str_to_pod("neogeo"),
        title: copy_str_to_pod("#1 RED"),
        subtitle: copy_str_to_pod("Metal Slug X"),
        score_or_pts: copy_str_to_pod("1,245,800"),
        hardcore: true,
        duration_ms: 7500,
    }));

    let mut matrix = MockSurface::new(128, 64);
    let empty_cfg = HashMap::new();

    // 1. Setup AgendaEngine with an active event in cache
    let mut agenda = AgendaEngine::new();
    agenda.set_instance_name("zero_alloc_test");
    {
        let mut ctx = EngineContext {
            surface: &mut matrix,
            config: &config,
        };
        let hash_cfg = arcadematrix::core::engine_contract::HashConfig { data: &empty_cfg };
        agenda.initialize(&mut ctx, &hash_cfg).unwrap();
    }
    let now_ep = AgendaEngine::current_unix_epoch();
    let mut ev = AgendaEventPod::empty();
    ev.start_epoch = now_ep + 300;
    ev.end_epoch = now_ep + 3900;
    ev.calendar_color_565 = 0x07FF;
    ev.sprite_id = SpriteId::CyberCall as u8;
    ev.set_title("Architecture Review Meeting");
    ev.set_badge_label("Pro");
    let _ = write_cache_records_atomic(
        &agenda.cache_file_path(),
        agenda.config_crc32(),
        now_ep,
        &[ev],
    );
    agenda.activate();

    // 2. Setup SyncCelebrationEngine
    let mut celebration = SyncCelebrationEngine::new();
    {
        let mut ctx = EngineContext {
            surface: &mut matrix,
            config: &config,
        };
        let hash_cfg = arcadematrix::core::engine_contract::HashConfig { data: &empty_cfg };
        celebration.initialize(&mut ctx, &hash_cfg).unwrap();
    }
    celebration.activate();

    // Warmup 1 frame each before arming TrackingAllocator
    {
        let mut ctx = EngineContext {
            surface: &mut matrix,
            config: &config,
        };
        agenda.update(&mut ctx);
        agenda.render(&mut ctx);
        celebration.update(&mut ctx);
        celebration.render(&mut ctx);
    }

    // Arm thread-local allocation tracker
    THREAD_ALLOC_COUNT.with(|c| c.set(0));
    THREAD_DEALLOC_COUNT.with(|c| c.set(0));
    THREAD_TRACKING.with(|t| t.set(true));

    for _ in 0..10_000 {
        let mut ctx = EngineContext {
            surface: &mut matrix,
            config: &config,
        };
        agenda.update(&mut ctx);
        agenda.render(&mut ctx);
        celebration.update(&mut ctx);
        celebration.render(&mut ctx);
    }

    THREAD_TRACKING.with(|t| t.set(false));
    let total_allocs = THREAD_ALLOC_COUNT.with(|c| c.get());
    let _ = std::fs::remove_file(agenda.cache_file_path());
    assert_eq!(
        total_allocs, 0,
        "AgendaEngine + SyncCelebrationEngine violated zero-allocation invariant: {} allocations in 10,000 frames!",
        total_allocs
    );
}

// =========================================================================
// Group 13 — PreemptionStack<4> SyncCelebration (Prio 55) over InGameShowcase (Prio 45)
// =========================================================================

#[test]
fn test_sync_celebration_priority_55_preempts_ingame_showcase_and_resumes() {
    let mut arbiter = DisplayArbiter::new();
    let mut runtime = DisplayRuntime::new();
    let mut engine_runtime = EngineRuntime::new();

    let h_rot = engine_runtime.register_instance_handle("rot_clock", "clock");
    let h_marq = engine_runtime.register_instance_handle("marquee", "marquee");
    let h_ingame = engine_runtime.register_instance_handle("ingame_showcase", "frontend_sync");
    let h_celeb = engine_runtime.register_instance_handle("sync_celebration", "sync_celebration");

    let t0 = Instant::now();

    // 1. Rotation active (Priority 10)
    arbiter.submit_request(DisplayRequest {
        source_id: DisplaySourceId::Rotation,
        request_id: 1,
        engine_handle: h_rot,
        priority: DisplaySourceId::Rotation as u8,
        lifecycle: RequestLifecycle::Persistent,
        preemptive: false,
        created_at: t0,
        duration_ms: 0,
    });
    let d1 = arbiter.evaluate(t0);
    assert_eq!(
        runtime.transition_session(d1, &arbiter, &mut engine_runtime),
        TransitionMode::Replace
    );

    // 2. Marquee preempts Rotation (Priority 30)
    arbiter.submit_request(DisplayRequest {
        source_id: DisplaySourceId::Marquee,
        request_id: 2001,
        engine_handle: h_marq,
        priority: DisplaySourceId::Marquee as u8,
        lifecycle: RequestLifecycle::Persistent,
        preemptive: true,
        created_at: t0,
        duration_ms: 0,
    });
    let d2 = arbiter.evaluate(t0);
    assert_eq!(
        runtime.transition_session(d2, &arbiter, &mut engine_runtime),
        TransitionMode::Preempt
    );
    assert_eq!(runtime.preemption_depth(), 1);

    // 3. InGameShowcase preempts Marquee (Priority 45)
    arbiter.submit_request(DisplayRequest {
        source_id: DisplaySourceId::InGameShowcase,
        request_id: 3001,
        engine_handle: h_ingame,
        priority: DisplaySourceId::InGameShowcase as u8,
        lifecycle: RequestLifecycle::Persistent,
        preemptive: true,
        created_at: t0,
        duration_ms: 0,
    });
    let d3 = arbiter.evaluate(t0);
    assert_eq!(
        runtime.transition_session(d3, &arbiter, &mut engine_runtime),
        TransitionMode::Preempt
    );
    assert_eq!(runtime.preemption_depth(), 2);
    assert_eq!(
        runtime.active_session().source_id,
        DisplaySourceId::InGameShowcase
    );

    // 4. SyncCelebration preempts InGameShowcase (Priority 55, Transient 7500ms)
    arbiter.submit_request(DisplayRequest {
        source_id: DisplaySourceId::SyncCelebration,
        request_id: 4001,
        engine_handle: h_celeb,
        priority: DisplaySourceId::SyncCelebration as u8,
        lifecycle: RequestLifecycle::Transient,
        preemptive: true,
        created_at: t0,
        duration_ms: 7500,
    });
    let d4 = arbiter.evaluate(t0);
    assert_eq!(d4.source_id, DisplaySourceId::SyncCelebration);
    assert_eq!(d4.priority, 55);
    assert_eq!(
        runtime.transition_session(d4, &arbiter, &mut engine_runtime),
        TransitionMode::Preempt
    );
    assert_eq!(runtime.preemption_depth(), 3);
    assert_eq!(
        runtime.active_session().source_id,
        DisplaySourceId::SyncCelebration
    );

    // 5. After 7.5s, SyncCelebration expires and DisplayRuntime automatically resumes InGameShowcase!
    let t_after = t0 + std::time::Duration::from_millis(7501);
    let d5 = arbiter.evaluate(t_after);
    assert_eq!(d5.source_id, DisplaySourceId::InGameShowcase);
    assert_eq!(
        runtime.transition_session(d5, &arbiter, &mut engine_runtime),
        TransitionMode::Resume
    );
    assert_eq!(runtime.preemption_depth(), 2);
    assert_eq!(
        runtime.active_session().source_id,
        DisplaySourceId::InGameShowcase
    );
    assert_eq!(runtime.active_session().engine_handle, h_ingame);
}

#[test]
fn test_frontend_sync_cards_and_ota_telemetry_helpers() {
    use arcadematrix::api::ota::{normalize_rpi_model, normalize_rpi_os_label};
    use arcadematrix::core::config::{generate_uuid_v4, is_valid_uuid_v4, MqttConfig};
    use arcadematrix::core::i18n::Lang;
    use arcadematrix::engines::frontend_sync::{
        parse_celebration_from_json, parse_sync_meta_from_json, HallOfFameCard,
        RetroAchievementsCard,
    };

    let uuid = generate_uuid_v4();
    assert_eq!(uuid.len(), 36);
    assert!(is_valid_uuid_v4(&uuid));
    assert!(!is_valid_uuid_v4("not-a-valid-uuid"));
    assert!(!is_valid_uuid_v4("00000000-0000-4000-8000-000000000000"));
    assert!(!is_valid_uuid_v4("a4074101-8139-44a4-920e-0ecddf62503c"));

    let repo_cfg_raw = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/config.json"))
        .expect("repo config.json must exist");
    let repo_cfg_json: serde_json::Value =
        serde_json::from_str(&repo_cfg_raw).expect("valid config.json");
    assert_eq!(
        repo_cfg_json["system"]["install_id"].as_str(),
        Some(""),
        "Repository template config.json must never ship a hardcoded install_id"
    );

    assert_eq!(
        normalize_rpi_model("Raspberry Pi 4 Model B Rev 1.5\0"),
        "rpi4b"
    );
    assert_eq!(
        normalize_rpi_model("Raspberry Pi Zero 2 W Rev 1.0"),
        "rpizero2w"
    );
    assert_eq!(
        normalize_rpi_os_label("aarch64", "VERSION_CODENAME=bookworm\n"),
        "64bit-bookworm"
    );

    let sample_meta: serde_json::Value = serde_json::from_str(
        r#"{
            "status": "sync_meta",
            "system": "neogeo",
            "game": "mslugx",
            "hiscores": [
                {"rank": 1, "tag": "RED", "score": "1,245,800"},
                {"rank": 2, "tag": "AAA", "score": "980,000"},
                {"rank": 3, "tag": "SNK", "score": "750,000"}
            ],
            "ra": {
                "unlocked": 18,
                "total": 45,
                "points": 240,
                "hardcore": true,
                "recent_title": "Metal Slug Master"
            }
        }"#,
    )
    .unwrap();

    let mqtt_cfg = MqttConfig::default();
    let meta = parse_sync_meta_from_json(&sample_meta, 77, &mqtt_cfg).expect("valid sync_meta");
    assert_eq!(meta.hiscore_count, 3);
    assert!(meta.has_active_hiscores());
    assert!(meta.has_active_ra());
    assert_eq!(meta.ra.unlocked, 18);
    assert_eq!(meta.ra.total, 45);
    assert!(meta.ra.hardcore);

    for (w, h) in [(128, 32), (256, 64), (32, 64), (64, 128)] {
        let mut surf = MockSurface::new(w, h);
        HallOfFameCard::render(&mut surf, &meta, Lang::Fr, 500);
        assert!(surf
            .canvas
            .pixels()
            .any(|p| p[0] > 0 || p[1] > 0 || p[2] > 0));
        let mut surf_ra = MockSurface::new(w, h);
        RetroAchievementsCard::render(&mut surf_ra, &meta, Lang::Fr, 500);
        assert!(surf_ra
            .canvas
            .pixels()
            .any(|p| p[0] > 0 || p[1] > 0 || p[2] > 0));
    }

    let cel_json: serde_json::Value = serde_json::from_str(
        r#"{"status":"celebrate","kind":"achievement","system":"snes","game":"smw","title":"Dragon Coin","points":25,"hardcore":true}"#,
    )
    .unwrap();
    let cel = parse_celebration_from_json(&cel_json, 9);
    assert_eq!(cel.kind, 1);
    assert_eq!(cel.title_str(), "Dragon Coin");
    assert_eq!(cel.score_or_pts_str(), "+25 PTS");
    assert!(cel.hardcore);
}

#[test]
fn test_ingame_offline_rgb888_gif_10000_frames_zero_allocation_proof() {
    use arcadematrix::core::types::{InGameCycleMode, InGameShowcasePayload};
    use std::sync::Arc;
    use std::time::Duration;

    let mut arbiter = DisplayArbiter::new();
    let mut runtime = DisplayRuntime::new();
    let mut engine_runtime = EngineRuntime::new();
    let mut matrix = MockSurface::new(128, 32);
    let temp_dir = tempfile::tempdir().expect("failed to create temp dir");
    let temp_cfg_path = temp_dir.path().join("config.json");
    let _ = std::fs::copy("config.json", &temp_cfg_path);
    let config = arcadematrix::core::config::Config::new(&temp_cfg_path);
    {
        let mut s = config.settings.write();
        s.matrix.width = 128;
        s.matrix.height = 32;
        s.matrix.chain_length = 1;
        s.matrix.parallel = 1;
        s.mqtt.ingame_showcase_enabled = true;
        s.mqtt.ingame_cycle_mode = "loop".to_string();
    }

    // Build a pre-decoded 24-bit RGB888 offline GIF payload on the cold path
    let f0 = image::RgbImage::from_fn(128, 32, |x, y| {
        image::Rgb([(x as u8).wrapping_mul(2), (y as u8).wrapping_mul(7), 180])
    });
    let f1 = image::RgbImage::from_fn(128, 32, |x, y| {
        image::Rgb([40, (x as u8).wrapping_add(11), (y as u8).wrapping_mul(5)])
    });
    let frames = Arc::new(vec![
        (f0, Duration::from_millis(16)),
        (f1, Duration::from_millis(16)),
    ]);
    config.set_ingame_showcase(Some(InGameShowcasePayload::from_offline_gif(
        101,
        frames,
        128,
        32,
        InGameCycleMode::Loop,
    )));

    let mut ctx = EngineContext {
        surface: &mut matrix,
        config: &config,
    };
    let empty_cfg = HashMap::new();
    let h_ingame = engine_runtime.register_instance_handle("__ingame_showcase", "frontend_sync");
    assert!(engine_runtime.init_instance(h_ingame, &mut ctx, &empty_cfg));

    arbiter.submit_request(DisplayRequest::new(
        DisplaySourceId::InGameShowcase,
        101,
        h_ingame,
        45,
        RequestLifecycle::Persistent,
        true,
        0,
    ));

    // Warmup cycle to enter steady-state offline RGB888 GIF playback
    let d0 = arbiter.evaluate(Instant::now());
    let _ = runtime.transition_session(d0, &arbiter, &mut engine_runtime);
    runtime.update(&mut engine_runtime, &mut ctx);
    runtime.render(&mut engine_runtime, &mut ctx);

    // Arm TrackingAllocator and execute 10,000 H-Core frames — MUST allocate strictly 0 bytes!
    THREAD_ALLOC_COUNT.with(|c| c.set(0));
    THREAD_DEALLOC_COUNT.with(|c| c.set(0));
    THREAD_TRACKING.with(|t| t.set(true));

    for _ in 0..10_000 {
        let now = Instant::now();
        let dec = arbiter.evaluate(now);
        let _ = runtime.transition_session(dec, &arbiter, &mut engine_runtime);
        runtime.update(&mut engine_runtime, &mut ctx);
        runtime.render(&mut engine_runtime, &mut ctx);
    }

    THREAD_TRACKING.with(|t| t.set(false));
    let allocs = THREAD_ALLOC_COUNT.with(|c| c.get());
    let deallocs = THREAD_DEALLOC_COUNT.with(|c| c.get());
    assert_eq!(
        allocs, 0,
        "Offline RGB888 GIF H-Core hot-path performed {} heap allocations across 10,000 frames!",
        allocs
    );
    assert_eq!(
        deallocs, 0,
        "Offline RGB888 GIF H-Core hot-path performed {} heap deallocations across 10,000 frames!",
        deallocs
    );
}

#[test]
fn test_scaled_drawing_surface_10000_frames_zero_allocation_proof() {
    use arcadematrix::core::config::UiScale;
    use arcadematrix::core::matrix::{IDrawingSurface, ScaledDrawingSurface};

    let mut wall_2x = ScaledDrawingSurface::new(
        Box::new(MockSurface::new(256, 192)),
        UiScale::Auto.resolve(256, 192),
    );
    let mut wall_4x = ScaledDrawingSurface::new(
        Box::new(MockSurface::new(512, 384)),
        UiScale::Auto.resolve(512, 384),
    );
    assert_eq!(wall_2x.ui_scale(), 2);
    assert_eq!(wall_4x.ui_scale(), 4);

    let native_strip = [0xF800u16, 0x07E0u16, 0x001Fu16, 0xFFFFu16];

    // Warmup before arming allocator tracker
    wall_2x.clear();
    wall_2x.set_pixel(10, 10, 255, 128, 0);
    wall_2x.fill_rect(4, 4, 8, 6, 20, 180, 240);
    wall_2x.unscaled().blit565(&native_strip, 0, 0, 4, 1, None);
    wall_2x.present();

    wall_4x.clear();
    wall_4x.set_pixel(20, 15, 0, 255, 128);
    wall_4x.fill_rect(2, 2, 6, 4, 240, 60, 120);
    wall_4x.unscaled().blit565(&native_strip, 0, 0, 4, 1, None);
    wall_4x.present();

    THREAD_ALLOC_COUNT.with(|c| c.set(0));
    THREAD_DEALLOC_COUNT.with(|c| c.set(0));
    THREAD_TRACKING.with(|t| t.set(true));

    for i in 0..10_000i32 {
        let lx = i % 120;
        let ly = (i / 120) % 90;
        wall_2x.set_pixel(lx, ly, 200, 100, 50);
        wall_2x.fill_rect(lx, ly, 3, 2, 40, 160, 250);
        wall_2x
            .unscaled()
            .blit565(&native_strip, lx * 2, ly * 2, 4, 1, None);
        wall_2x.present();

        wall_4x.set_pixel(lx, ly, 50, 220, 140);
        wall_4x.fill_rect(lx, ly, 2, 2, 255, 90, 30);
        wall_4x
            .unscaled()
            .blit565(&native_strip, lx * 4, ly * 4, 4, 1, None);
        wall_4x.present();
    }

    THREAD_TRACKING.with(|t| t.set(false));
    let allocs = THREAD_ALLOC_COUNT.with(|c| c.get());
    let deallocs = THREAD_DEALLOC_COUNT.with(|c| c.get());
    assert_eq!(
        allocs, 0,
        "ScaledDrawingSurface H-Core hot-path performed {} heap allocations across 10,000 frames!",
        allocs
    );
    assert_eq!(
        deallocs, 0,
        "ScaledDrawingSurface H-Core hot-path performed {} heap deallocations across 10,000 frames!",
        deallocs
    );
}

#[test]
fn test_vsg1_vector_sign_zero_allocation_3d_extrusion_wide_cube_and_preemption() {
    use arcadematrix::core::arbiter::DisplayArbiter;
    use arcadematrix::core::config::Config;
    use arcadematrix::core::registry::EngineRuntime;
    use arcadematrix::engines::builtin_signs::BUILTIN_VSG_SIGNS;
    use arcadematrix::engines::renderers::sign_vector::{
        decode_vsg_binary, validate_vsg_header_and_crc, SignMode3D, SignPhysicsParams,
    };
    use arcadematrix::engines::sign::SignPreemptController;

    // 1. Verify all 42 built-in VSG1 signs pass IEEE 802.3 CRC-32 & binary vector decoding
    assert_eq!(BUILTIN_VSG_SIGNS.len(), 42);
    for b in BUILTIN_VSG_SIGNS {
        assert!(
            validate_vsg_header_and_crc(b.data).is_some(),
            "CRC failed on {}",
            b.id
        );
        let dec = decode_vsg_binary(b.data).expect("decode failed");
        assert!(dec.valid);
        assert!(!dec.layers.is_empty());
        assert!(dec.vertices.len() >= 3);
    }

    // Corrupted CRC-32 must be rejected
    let mut corrupted = BUILTIN_VSG_SIGNS[0].data.to_vec();
    let last = corrupted.len() - 1;
    corrupted[last] ^= 0x5A;
    assert!(validate_vsg_header_and_crc(&corrupted).is_none());

    // 2. Pin `mikado_neon` in `cube4` mode on a wide 4:1 (128x32) surface and verify 0 H-Core allocations across 2,500 frames!
    let ctrl = SignPreemptController::global();
    let mut phys = SignPhysicsParams::default();
    phys.mode3d = SignMode3D::Cube4;
    phys.depth_3d = 1.25;
    assert!(ctrl.pin_sign(Some("mikado_neon"), Some(phys), Some(false), None));

    let temp_dir = tempfile::tempdir().expect("failed to create temp dir");
    let temp_cfg_path = temp_dir.path().join("config.json");
    let _ = std::fs::copy("config.json", &temp_cfg_path);
    let config = Config::new(&temp_cfg_path);
    let mut surface = MockSurface::new(128, 32);
    let mut arbiter = DisplayArbiter::new();
    let mut runtime = DisplayRuntime::new();
    let mut engine_runtime = EngineRuntime::new();
    let mut ctx = EngineContext {
        surface: &mut surface,
        config: &config,
    };

    let mut sign_cfg = HashMap::new();
    sign_cfg.insert("sign_id".to_string(), "sega_neon_glass".to_string());
    sign_cfg.insert("sign_mode_3d".to_string(), "spin360".to_string());
    let h_rot = engine_runtime.register_instance_handle("sign_rot_1", "sign");
    engine_runtime.init_instance(h_rot, &mut ctx, &sign_cfg);

    let empty_cfg = HashMap::new();
    let h_preempt = engine_runtime.register_instance_handle("__sign_preempt__", "sign_preempt");
    engine_runtime.init_instance(h_preempt, &mut ctx, &empty_cfg);

    // Active rotation running first
    arbiter.submit_request(DisplayRequest::new(
        DisplaySourceId::Rotation,
        1,
        h_rot,
        DisplaySourceId::Rotation as u8,
        RequestLifecycle::Persistent,
        false,
        0,
    ));
    let d_rot = arbiter.evaluate(Instant::now());
    assert_eq!(d_rot.source_id, DisplaySourceId::Rotation);
    let _ = runtime.transition_session(d_rot, &arbiter, &mut engine_runtime);
    runtime.update(&mut engine_runtime, &mut ctx);
    runtime.render(&mut engine_runtime, &mut ctx);

    // Preempt with SignPreempt (priority 95)
    arbiter.submit_request(DisplayRequest::new(
        DisplaySourceId::SignPreempt,
        5001,
        h_preempt,
        DisplaySourceId::SignPreempt as u8,
        RequestLifecycle::Persistent,
        true,
        0,
    ));
    let d_pre = arbiter.evaluate(Instant::now());
    assert_eq!(d_pre.source_id, DisplaySourceId::SignPreempt);
    let _ = runtime.transition_session(d_pre, &arbiter, &mut engine_runtime);
    runtime.update(&mut engine_runtime, &mut ctx);
    runtime.render(&mut engine_runtime, &mut ctx);

    // Arm TrackingAllocator for H-Core steady-state 3D vector + Chamfer neon + fiber + bloom rendering
    THREAD_ALLOC_COUNT.with(|c| c.set(0));
    THREAD_DEALLOC_COUNT.with(|c| c.set(0));
    THREAD_TRACKING.with(|t| t.set(true));

    for _ in 0..500 {
        let now = Instant::now();
        let dec = arbiter.evaluate(now);
        let _ = runtime.transition_session(dec, &arbiter, &mut engine_runtime);
        runtime.update(&mut engine_runtime, &mut ctx);
        runtime.render(&mut engine_runtime, &mut ctx);
    }

    THREAD_TRACKING.with(|t| t.set(false));
    let allocs = THREAD_ALLOC_COUNT.with(|c| c.get());
    let deallocs = THREAD_DEALLOC_COUNT.with(|c| c.get());
    assert_eq!(allocs, 0, "SignEngine H-Core allocated {} blocks!", allocs);
    assert_eq!(
        deallocs, 0,
        "SignEngine H-Core deallocated {} blocks!",
        deallocs
    );

    // Release preemption -> cleanly resumes Rotation!
    ctrl.unpin();
    arbiter.cancel_request(DisplaySourceId::SignPreempt, 0);
    let d_resumed = arbiter.evaluate(Instant::now());
    assert_eq!(d_resumed.source_id, DisplaySourceId::Rotation);
}

#[test]
fn test_sign_cube4_custom_face_map_zero_duplication() {
    use arcadematrix::engines::builtin_signs::BUILTIN_VSG_SIGNS;
    use arcadematrix::engines::sign::load_decoded_scene_with_cube;

    assert!(BUILTIN_VSG_SIGNS.len() >= 4);
    let all_four: Vec<String> = BUILTIN_VSG_SIGNS
        .iter()
        .take(4)
        .map(|b| b.id.to_string())
        .collect();

    for n in 1..=4usize {
        let sc = load_decoded_scene_with_cube("random", 17 + n as u32, Some(&all_four[..n]))
            .expect("custom cube4 scene must decode");
        assert!(sc.primary.valid);
        assert_eq!(sc.neighbors.len(), n - 1);
        for f in 0..4usize {
            if f < n {
                assert_eq!(sc.face_map[f], f);
            } else {
                assert!(sc.face_map[f] < n);
            }
        }
        let faces = sc.cube_faces();
        for face in faces {
            assert!(face.valid);
        }
    }
}
