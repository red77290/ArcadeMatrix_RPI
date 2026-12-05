//! Mathematical zero-regression framebuffer hash verification for base 4:1 panels (`128x32` and
//! `256x64`) alongside custom aspect-ratio (`192x32`, `256x32`, `192x64`, `384x64`) coverage tests
//! across all animated clock faces.

use arcadematrix::core::matrix::MockSurface;
use arcadematrix::core::theme::is_theme_compatible;
use arcadematrix::engines::clocks::{
    BinaryClock, CastleClock, MarioClock, MegamanClock, MetalSlugClock, PokedexClock, PongClock,
    SlotMachineClock, SonicClock, TetrisClock, VersusClock, WordClock, WordsClock, WorldMapClock,
};
use arcadematrix::engines::renderers::BaseRenderer;

fn fnv1a_surface(surface: &MockSurface) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in surface.canvas.as_raw() {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn count_lit_in_x_range(surface: &MockSurface, x0: u32, x1: u32) -> usize {
    let mut lit = 0usize;
    for y in 0..surface.canvas.height() {
        for x in x0..x1.min(surface.canvas.width()) {
            let p = surface.canvas.get_pixel(x, y);
            if p[0] > 0 || p[1] > 0 || p[2] > 0 {
                lit += 1;
            }
        }
    }
    lit
}

fn capture_clock_hashes(w: u32, h: u32) -> Vec<(&'static str, u64)> {
    let renderer = BaseRenderer::new();
    let font = renderer.font();
    let mut out = Vec::new();

    {
        let mut s = MockSurface::new(w, h);
        let c = BinaryClock::new();
        c.render(&mut s, 14, 37, 45, &font, 1);
        out.push(("binary", fnv1a_surface(&s)));
    }
    {
        let mut s = MockSurface::new(w, h);
        let mut c = MarioClock::new();
        c.draw(&mut s, 14, 37, 0.016);
        out.push(("mario_idle", fnv1a_surface(&s)));
        for _ in 0..35 {
            s.canvas.fill(0);
            c.draw(&mut s, 14, 38, 0.025);
        }
        out.push(("mario_action", fnv1a_surface(&s)));
    }
    {
        let mut s = MockSurface::new(w, h);
        let mut c = CastleClock::new();
        c.draw(&mut s, 14, 37, 45, 0.016);
        out.push(("castle_idle", fnv1a_surface(&s)));
        for _ in 0..30 {
            s.canvas.fill(0);
            c.draw(&mut s, 14, 38, 0, 0.025);
        }
        out.push(("castle_action", fnv1a_surface(&s)));
    }
    {
        let mut s = MockSurface::new(w, h);
        let mut c = MegamanClock::new();
        c.draw(&mut s, 14, 37, 45, 0.016);
        out.push(("megaman_idle", fnv1a_surface(&s)));
        for _ in 0..30 {
            s.canvas.fill(0);
            c.draw(&mut s, 14, 38, 0, 0.025);
        }
        out.push(("megaman_action", fnv1a_surface(&s)));
    }
    {
        let mut s = MockSurface::new(w, h);
        let mut c = SonicClock::new();
        c.draw(&mut s, 14, 37, 45, 0.016);
        out.push(("sonic_idle", fnv1a_surface(&s)));
        for _ in 0..25 {
            s.canvas.fill(0);
            c.draw(&mut s, 14, 38, 0, 0.025);
        }
        out.push(("sonic_action", fnv1a_surface(&s)));
    }
    if w >= 192 && h >= 64 {
        let mut s = MockSurface::new(w, h);
        let mut c = MetalSlugClock::new();
        c.draw(&mut s, 14, 37, 45, 0.033);
        out.push(("metal_slug_idle", fnv1a_surface(&s)));
        for _ in 0..40 {
            s.canvas.fill(0);
            c.draw(&mut s, 14, 38, 0, 0.033);
        }
        out.push(("metal_slug_action", fnv1a_surface(&s)));
    }
    {
        let mut s = MockSurface::new(w, h);
        let mut c = VersusClock::new();
        c.render(&mut s, 14, 37, &font, 1);
        out.push(("versus", fnv1a_surface(&s)));
    }
    {
        let mut s = MockSurface::new(w, h);
        let mut c = SlotMachineClock::new();
        c.render(&mut s, "14:37", 14, 37, &font, 1);
        out.push(("slot_machine", fnv1a_surface(&s)));
    }
    {
        let mut s = MockSurface::new(w, h);
        let c = WordClock::new();
        c.render(&mut s, 14, 35, &font, 1, "en");
        out.push(("word_en", fnv1a_surface(&s)));
    }

    out
}

#[test]
fn test_base_128x32_and_256x64_bit_exact_zero_regression() {
    let expected_128x32: &[(&str, u64)] = &[
        ("binary", 0x8c0e7f41bffcc84a),
        ("mario_idle", 0x11b3ef3e3a3fff86),
        ("mario_action", 0xcf40af9263b0de72),
        ("castle_idle", 0x488f98566a4ad997),
        ("castle_action", 0xe0789957bbcf9446),
        ("megaman_idle", 0xc276f6afab875f0d),
        ("megaman_action", 0xf030573d52a0958d),
        ("sonic_idle", 0xeac99ab66ecf628b),
        ("sonic_action", 0xe3e55111c87d0add),
        ("versus", 0x31f02bce82974ef4),
        ("slot_machine", 0x6f49940b6e293e36),
        ("word_en", 0xe801df8a88db90ac),
    ];

    let expected_256x64: &[(&str, u64)] = &[
        ("binary", 0x0eaa362d766694ba),
        ("mario_idle", 0x6f8c58740cdeb7f9),
        ("mario_action", 0xda1ace27b0952966),
        ("castle_idle", 0xe58f43911c70696b),
        ("castle_action", 0x03cbb4c0fda96fe5),
        ("megaman_idle", 0xe2453533bfb28cbd),
        ("megaman_action", 0x98689dd183ea64d3),
        ("sonic_idle", 0xbaa0d02f22df6ac3),
        ("sonic_action", 0xe398c26c7aa4e6ed),
        ("metal_slug_idle", 0x56571018fbf90064),
        ("metal_slug_action", 0x70ef48a3b04b0103),
        ("versus", 0xbbca94e51c981971),
        ("slot_machine", 0x409edc84a1875f36),
        ("word_en", 0xaaff1b7f59d883ac),
    ];

    let actual_128 = capture_clock_hashes(128, 32);
    assert_eq!(actual_128.len(), expected_128x32.len());
    for ((name, got), (exp_name, exp)) in actual_128.iter().zip(expected_128x32.iter()) {
        assert_eq!(name, exp_name);
        assert_eq!(
            got, exp,
            "128x32 pixel regression on '{}': got 0x{:016x}, expected 0x{:016x}",
            name, got, exp
        );
    }

    let actual_256 = capture_clock_hashes(256, 64);
    assert_eq!(actual_256.len(), expected_256x64.len());
    for ((name, got), (exp_name, exp)) in actual_256.iter().zip(expected_256x64.iter()) {
        assert_eq!(name, exp_name);
        assert_eq!(
            got, exp,
            "256x64 pixel regression on '{}': got 0x{:016x}, expected 0x{:016x}",
            name, got, exp
        );
    }

    // Theme compatibility on 128x32 and 256x64 must also remain 100% unchanged
    for id in [32, 33, 37, 41] {
        assert!(!is_theme_compatible(id, 128, 32));
        assert!(is_theme_compatible(id, 256, 64));
        assert!(is_theme_compatible(id, 192, 32));
    }
}

#[test]
fn test_custom_192x32_and_ultrawide_clocks_balanced_coverage() {
    let renderer = BaseRenderer::new();
    let font = renderer.font();

    for &(w, h) in &[(192u32, 32u32), (256, 32), (192, 64), (384, 64)] {
        // BinaryClock: symmetrical left/right halves
        let mut s_bin = MockSurface::new(w, h);
        BinaryClock::new().render(&mut s_bin, 23, 59, 58, &font, 1);
        assert!(count_lit_in_x_range(&s_bin, 0, w / 2) > 20);
        assert!(count_lit_in_x_range(&s_bin, w / 2, w) > 20);

        // MarioClock: scenery + blocks populate left, middle, and right thirds
        let mut s_mario = MockSurface::new(w, h);
        let mut mario = MarioClock::new();
        mario.draw(&mut s_mario, 14, 37, 0.016);
        assert!(count_lit_in_x_range(&s_mario, 0, w / 3) > 30);
        assert!(count_lit_in_x_range(&s_mario, w / 3, 2 * w / 3) > 30);
        assert!(count_lit_in_x_range(&s_mario, 2 * w / 3, w) > 30);

        // CastleClock, MegamanClock, SonicClock, MetalSlugClock, Pokedex, WorldMap, Words, Pong, Tetris
        let mut s_castle = MockSurface::new(w, h);
        CastleClock::new().draw(&mut s_castle, 14, 37, 45, 0.016);
        assert!(count_lit_in_x_range(&s_castle, w / 3, 2 * w / 3) > 40);
        assert!(count_lit_in_x_range(&s_castle, 2 * w / 3, w) > 20);

        let mut s_mm = MockSurface::new(w, h);
        MegamanClock::new().draw(&mut s_mm, 14, 37, 45, 0.016);
        assert!(count_lit_in_x_range(&s_mm, w / 3, 2 * w / 3) > 40);
        assert!(count_lit_in_x_range(&s_mm, 2 * w / 3, w) > 40);

        let mut s_sonic = MockSurface::new(w, h);
        SonicClock::new().draw(&mut s_sonic, 14, 37, 45, 0.016);
        assert!(count_lit_in_x_range(&s_sonic, w / 3, 2 * w / 3) > 40);
        assert!(count_lit_in_x_range(&s_sonic, 2 * w / 3, w) > 40);

        let mut s_ms = MockSurface::new(w, h);
        let mut ms = MetalSlugClock::new();
        ms.draw(&mut s_ms, 14, 37, 45, 0.033);
        for _ in 0..35 {
            ms.draw(&mut s_ms, 14, 38, 0, 0.033);
        }
        assert!(count_lit_in_x_range(&s_ms, 0, w / 3) > 50);
        assert!(count_lit_in_x_range(&s_ms, w / 3, 2 * w / 3) > 50);
        assert!(count_lit_in_x_range(&s_ms, 2 * w / 3, w) > 50);

        let mut s_pdx = MockSurface::new(w, h);
        PokedexClock::new().render(&mut s_pdx, 14, 37, 45, &font, 1);
        assert!(count_lit_in_x_range(&s_pdx, 0, w / 3) > 40);
        assert!(count_lit_in_x_range(&s_pdx, w / 3, 2 * w / 3) > 40);
        assert!(count_lit_in_x_range(&s_pdx, 2 * w / 3, w) > 40);

        let mut s_wm = MockSurface::new(w, h);
        WorldMapClock::new().render(&mut s_wm, 14, 37, &font, 1);
        assert!(count_lit_in_x_range(&s_wm, 0, w / 2) > 40);
        assert!(count_lit_in_x_range(&s_wm, w / 2, w) > 40);

        let mut s_words = MockSurface::new(w, h);
        WordsClock::new().render(&mut s_words, 14, 35, &font, 1, "en");
        assert!(count_lit_in_x_range(&s_words, w / 4, 3 * w / 4) > 30);

        let mut s_pong = MockSurface::new(w, h);
        PongClock::new(w, h).update_and_render(&mut s_pong, 14, 37, &font, 1);
        assert!(count_lit_in_x_range(&s_pong, 0, w / 2) > 15);
        assert!(count_lit_in_x_range(&s_pong, w / 2, w) > 15);

        let mut s_tet = MockSurface::new(w, h);
        TetrisClock::new(false).render(&mut s_tet, "14:37", &font, 2);
    }
}

fn count_lit_in_y_range(surface: &MockSurface, y0: u32, y1: u32) -> usize {
    let mut lit = 0usize;
    for y in y0..y1.min(surface.canvas.height()) {
        for x in 0..surface.canvas.width() {
            let p = surface.canvas.get_pixel(x, y);
            if p[0] > 0 || p[1] > 0 || p[2] > 0 {
                lit += 1;
            }
        }
    }
    lit
}

#[test]
fn test_4x3_aspect_ratio_and_multiples_coverage() {
    use arcadematrix::core::types::DisplayGeometry;

    // 1. Exact isolation of 4:3 landscape family vs all standard widescreens, squares, and TATE
    for &(w, h) in &[
        (64u32, 48u32),
        (96, 72),
        (128, 96),
        (192, 144),
        (256, 192),
        (384, 288),
        (512, 384),
    ] {
        assert!(
            DisplayGeometry::is_landscape_4x3_family(w, h),
            "{}x{} must be classified as 4:3 family",
            w,
            h
        );
    }
    for &(w, h) in &[
        (64u32, 32u32),
        (128, 32),
        (192, 32),
        (256, 32),
        (128, 64),
        (192, 64),
        (256, 64),
        (384, 64),
        (64, 64),
        (128, 128),
        (32, 64),
        (64, 128),
        (64, 256),
        (96, 128),
    ] {
        assert!(
            !DisplayGeometry::is_landscape_4x3_family(w, h),
            "{}x{} must NOT be classified as 4:3 family",
            w,
            h
        );
    }

    // 2. All 4 wide clock themes (32, 33, 37, 41) unlocked on 96x72, 128x96, 192x144, 256x192, 384x288
    let renderer = BaseRenderer::new();
    let font = renderer.font();
    for &(w, h) in &[
        (96u32, 72u32),
        (128, 96),
        (192, 144),
        (256, 192),
        (384, 288),
    ] {
        for id in [32, 33, 37, 41] {
            assert!(
                is_theme_compatible(id, w, h),
                "theme {} must be compatible on {}x{}",
                id,
                w,
                h
            );
        }

        // Binary, Mario, Castle, MegaMan, Sonic, MetalSlug, Pokedex, WorldMap, Words populate top, middle, and bottom thirds
        let mut s_bin = MockSurface::new(w, h);
        BinaryClock::new().render(&mut s_bin, 23, 59, 58, &font, 1);
        assert!(count_lit_in_y_range(&s_bin, h / 6, (5 * h) / 6) > 30);

        let mut s_mario = MockSurface::new(w, h);
        let mut mario = MarioClock::new();
        mario.draw(&mut s_mario, 14, 37, 0.016);
        assert!(count_lit_in_y_range(&s_mario, 0, h / 3) > 40);
        assert!(count_lit_in_y_range(&s_mario, h / 3, (2 * h) / 3) > 40);
        assert!(count_lit_in_y_range(&s_mario, (2 * h) / 3, h) > 40);

        let mut s_castle = MockSurface::new(w, h);
        let mut castle = CastleClock::new();
        castle.draw(&mut s_castle, 14, 37, 45, 0.016);
        for _ in 0..25 {
            s_castle.canvas.fill(0);
            castle.draw(&mut s_castle, 14, 38, 0, 0.03);
        }
        assert!(count_lit_in_y_range(&s_castle, h / 4, (3 * h) / 4) > 40);
        assert!(count_lit_in_y_range(&s_castle, (2 * h) / 3, h) > 40);

        let mut s_sonic = MockSurface::new(w, h);
        let mut sonic = SonicClock::new();
        sonic.draw(&mut s_sonic, 14, 37, 45, 0.016);
        for _ in 0..20 {
            s_sonic.canvas.fill(0);
            sonic.draw(&mut s_sonic, 14, 38, 0, 0.03);
        }
        assert!(count_lit_in_y_range(&s_sonic, 0, h / 2) > 40);
        assert!(count_lit_in_y_range(&s_sonic, h / 2, h) > 40);

        let mut s_mm = MockSurface::new(w, h);
        MegamanClock::new().draw(&mut s_mm, 14, 37, 45, 0.016);
        assert!(count_lit_in_y_range(&s_mm, h / 5, (3 * h) / 5) > 40);
        assert!(count_lit_in_y_range(&s_mm, (3 * h) / 5, h) > 40);

        let mut s_ms = MockSurface::new(w, h);
        let mut ms = MetalSlugClock::new();
        ms.draw(&mut s_ms, 14, 37, 45, 0.033);
        assert!(count_lit_in_y_range(&s_ms, 0, h / 3) > 40);
        assert!(count_lit_in_y_range(&s_ms, (2 * h) / 3, h) > 40);

        let mut s_pdx = MockSurface::new(w, h);
        PokedexClock::new().render(&mut s_pdx, 14, 37, 45, &font, 1);
        assert!(count_lit_in_x_range(&s_pdx, 0, w / 4) > 40);
        assert!(count_lit_in_x_range(&s_pdx, (3 * w) / 4, w) > 40);
        assert!(count_lit_in_y_range(&s_pdx, 0, h / 4) > 40);
        assert!(count_lit_in_y_range(&s_pdx, (3 * h) / 4, h) > 40);

        let mut s_wm = MockSurface::new(w, h);
        WorldMapClock::new().render(&mut s_wm, 14, 37, &font, 1);
        assert!(count_lit_in_y_range(&s_wm, 0, h / 3) > 30);
        assert!(count_lit_in_y_range(&s_wm, (2 * h) / 3, h) > 30);

        let mut s_words = MockSurface::new(w, h);
        WordsClock::new().render(&mut s_words, 14, 35, &font, 1, "fr");
        assert!(count_lit_in_y_range(&s_words, 0, h / 2) > 20);
        assert!(count_lit_in_y_range(&s_words, h / 2, h) > 20);
    }
}
