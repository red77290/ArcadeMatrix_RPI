//! Zero-Allocation Real-Time `VSG1` Vector Arcade Sign Renderer (`sign_vector.rs`).
//!
//! Strictly pure renderer (ADR-0004): zero I/O, zero `Mutex`, zero `HashMap`, zero `String`,
//! and **zero heap allocations** inside `render_vsg_vector_frame()` so the Raspberry Pi H-Core
//! `matrix-render` loop satisfies `TrackingAllocator == 0` across arbitrary resolutions
//! (`64x32`, `128x32`, `128x64`, `256x64`, `384x64`, YOKO & TATE).

use crate::core::matrix::IDrawingSurface;

pub const VSG_MAGIC: u32 = 0x3147_5356; // "VSG1" LE
pub const VSG_VERSION: u8 = 1;
pub const VSG_MAX_FILE_BYTES: usize = 262_144;
pub const VSG_MAX_LAYERS: usize = 255;
pub const VSG_MAX_TOTAL_VERTICES: usize = 65_535;
pub const VSG_MAX_CUSTOM_FIBERS: usize = 256;

pub const SIGN_LAYER_BODY: u8 = 1 << 0;
pub const SIGN_LAYER_BOX: u8 = 1 << 1;
pub const SIGN_LAYER_NEON: u8 = 1 << 2;
pub const SIGN_LAYER_FIBER: u8 = 1 << 3;
pub const SIGN_LAYER_SWEEP: u8 = 1 << 4;
pub const SIGN_LAYERS_ALL: u8 = 0x1F;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum SignMode3D {
    Front2D = 0,
    Spin360 = 1,
    Gimbal = 2,
    Cube4 = 3,
    Auto = 255,
}

impl SignMode3D {
    pub fn from_str_opt(s: &str) -> Self {
        let t = s.trim();
        if t.is_empty() || t.eq_ignore_ascii_case("auto") {
            Self::Auto
        } else if t.eq_ignore_ascii_case("2d") || t.eq_ignore_ascii_case("front") {
            Self::Front2D
        } else if t.eq_ignore_ascii_case("spin360") || t.eq_ignore_ascii_case("spin") {
            Self::Spin360
        } else if t.eq_ignore_ascii_case("gimbal") {
            Self::Gimbal
        } else if t.eq_ignore_ascii_case("cube4") || t.eq_ignore_ascii_case("cube") {
            Self::Cube4
        } else {
            Self::Auto
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Front2D => "2d",
            Self::Spin360 => "spin360",
            Self::Gimbal => "gimbal",
            Self::Cube4 => "cube4",
            Self::Auto => "auto",
        }
    }

    const fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Front2D,
            1 => Self::Spin360,
            2 => Self::Gimbal,
            3 => Self::Cube4,
            _ => Self::Front2D,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum SignFiberStyle {
    None = 0,
    Contour = 1,
    Starburst = 2,
    Stars = 3,
    Bulbs = 4,
    Custom = 5,
}

impl SignFiberStyle {
    const fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Contour,
            2 => Self::Starburst,
            3 => Self::Stars,
            4 => Self::Bulbs,
            5 => Self::Custom,
            _ => Self::None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum SignWheelMode {
    Rainbow = 0,
    Sega = 1,
    GoldCyan = 2,
    Danmaku = 3,
    Xbox = 4,
    Auto = 255,
}

impl SignWheelMode {
    pub fn from_str_opt(s: &str) -> Self {
        let t = s.trim();
        if t.is_empty() || t.eq_ignore_ascii_case("auto") {
            Self::Auto
        } else if t.eq_ignore_ascii_case("rainbow") {
            Self::Rainbow
        } else if t.eq_ignore_ascii_case("sega") {
            Self::Sega
        } else if t.eq_ignore_ascii_case("gold_cyan") {
            Self::GoldCyan
        } else if t.eq_ignore_ascii_case("danmaku") {
            Self::Danmaku
        } else if t.eq_ignore_ascii_case("xbox") {
            Self::Xbox
        } else {
            Self::Auto
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Rainbow => "rainbow",
            Self::Sega => "sega",
            Self::GoldCyan => "gold_cyan",
            Self::Danmaku => "danmaku",
            Self::Xbox => "xbox",
            Self::Auto => "auto",
        }
    }

    const fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Sega,
            2 => Self::GoldCyan,
            3 => Self::Danmaku,
            4 => Self::Xbox,
            _ => Self::Rainbow,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SignPhysicsParams {
    pub mode3d: SignMode3D,
    pub wheel_override: SignWheelMode,
    pub fiber_speed: f32,
    pub neon_glow: f32,
    pub speed_3d: f32,
    pub depth_3d: f32,
    pub gas_flicker: f32,
    pub led_bloom: f32,
    pub core_intensity: f32,
    pub yaw_offset: f32,
    pub pitch_offset: f32,
    pub layer_mask: u8,
    /// `false` = rigid 3D single-face (mirrored naturally when viewed from behind at 180°);
    /// `true` = double-sided sign legible on both front and back faces.
    pub double_sided: bool,
}

impl Default for SignPhysicsParams {
    fn default() -> Self {
        Self {
            mode3d: SignMode3D::Auto,
            wheel_override: SignWheelMode::Auto,
            fiber_speed: 1.10,
            neon_glow: 1.05,
            speed_3d: 1.00,
            depth_3d: 1.00,
            gas_flicker: 0.20,
            led_bloom: 0.25,
            core_intensity: 1.00,
            yaw_offset: 0.0,
            pitch_offset: 0.0,
            layer_mask: SIGN_LAYERS_ALL,
            double_sided: false,
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct VsgVertexIso {
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct VsgRingDesc {
    pub start_vertex: u16,
    pub vertex_count: u16,
    pub closed: bool,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct VsgLayerDesc {
    pub group: u8,
    pub even_odd: bool,
    pub stroke_only: bool,
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub stroke_width_iso: f32,
    pub start_ring: u16,
    pub ring_count: u16,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct VsgFiberEmitter {
    pub lx: f32,
    pub ly: f32,
    pub phase: f32,
    pub kind: u8, // 0=contour, 1=burst, 2=star, 3=bulb, 4=custom
}

#[derive(Debug, Clone)]
pub struct DecodedVsgSign {
    pub valid: bool,
    pub has_box: bool,
    pub chrome: bool,
    pub fiber_style: SignFiberStyle,
    pub wheel_mode: SignWheelMode,
    pub default_3d: SignMode3D,
    pub aspect: f32,
    pub sign_half_w: f32,
    pub sign_half_h: f32,
    pub neon_color_565: u16,
    pub box_fill_565: u16,
    pub box_edge_565: u16,
    pub box_border_565: u16,
    pub box_rim_565: u16,
    pub crc32: u32,
    pub layers: Vec<VsgLayerDesc>,
    pub rings: Vec<VsgRingDesc>,
    pub vertices: Vec<VsgVertexIso>,
    pub fibers: Vec<VsgFiberEmitter>,
}

impl Default for DecodedVsgSign {
    fn default() -> Self {
        Self {
            valid: false,
            has_box: false,
            chrome: false,
            fiber_style: SignFiberStyle::None,
            wheel_mode: SignWheelMode::Rainbow,
            default_3d: SignMode3D::Front2D,
            aspect: 2.0,
            sign_half_w: 1.0,
            sign_half_h: 0.8,
            neon_color_565: 0x05BF,
            box_fill_565: 0xE002,
            box_edge_565: 0x8001,
            box_border_565: 0xFFFF,
            box_rim_565: 0xFFFF,
            crc32: 0,
            layers: Vec::new(),
            rings: Vec::new(),
            vertices: Vec::new(),
            fibers: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Default)]
struct VsgProjPt {
    x: f32,
    y: f32,
}

#[derive(Clone, Copy, Default)]
struct VsgSideQuad {
    dist_sq: f32,
    ax_q4: i16,
    ay_q4: i16,
    bx_q4: i16,
    by_q4: i16,
    color_565: u16,
    half_stroke_px: u8,
    layer_idx: u8,
}

#[derive(Clone, Copy, Default)]
struct VsgProjFiber {
    px: i16,
    py: i16,
    phase_q12: u16,
    kind: u8,
    wheel_mode: u8,
}

#[derive(Clone, Copy, Default)]
struct VsgScanHit {
    x: f32,
    dir: i8,
}

const MAX_PROJ_PTS: usize = 4096;
const MAX_RING_SPANS: usize = 256;
const MAX_SIDE_QUADS: usize = 1536;
const MAX_PROJ_FIBERS: usize = 512;
const MAX_X_HITS: usize = 128;
const MAX_ROW_WIDTH: usize = 512;
const MAX_PANEL_HEIGHT: usize = 512;

struct VsgWorkScratch {
    proj_pts: [VsgProjPt; MAX_PROJ_PTS],
    ring_start: [u16; MAX_RING_SPANS],
    ring_count: [u16; MAX_RING_SPANS],
    ring_closed: [u8; MAX_RING_SPANS],
    side_quads: [VsgSideQuad; MAX_SIDE_QUADS],
    proj_fibers: [VsgProjFiber; MAX_PROJ_FIBERS],
    x_hits: [VsgScanHit; MAX_X_HITS],
    out_row: [u16; MAX_ROW_WIDTH],
}

impl Default for VsgWorkScratch {
    fn default() -> Self {
        Self {
            proj_pts: [VsgProjPt::default(); MAX_PROJ_PTS],
            ring_start: [0; MAX_RING_SPANS],
            ring_count: [0; MAX_RING_SPANS],
            ring_closed: [0; MAX_RING_SPANS],
            side_quads: [VsgSideQuad::default(); MAX_SIDE_QUADS],
            proj_fibers: [VsgProjFiber::default(); MAX_PROJ_FIBERS],
            x_hits: [VsgScanHit::default(); MAX_X_HITS],
            out_row: [0; MAX_ROW_WIDTH],
        }
    }
}

/// Pre-allocated rendering workspace owned by `SignEngine` (allocated in `activate()` /
/// `on_display_geometry_changed()`, ZERO allocations during `update()` or `render()`).
#[derive(Default)]
pub struct VsgFrameWorkspace {
    w: u16,
    h: u16,
    body_565: Vec<u16>,
    near_565: Vec<u16>,
    dist_q2: Vec<u8>,
    cov_8: Vec<u8>,
    scratch: Option<Box<VsgWorkScratch>>,
}

impl VsgFrameWorkspace {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn ensure(&mut self, w: u32, h: u32) -> bool {
        if w == 0 || h == 0 || w as usize > MAX_ROW_WIDTH || h as usize > MAX_PANEL_HEIGHT {
            return false;
        }
        let wu = w as u16;
        let hu = h as u16;
        if self.ready() && self.w == wu && self.h == hu {
            return true;
        }
        let px = (w as usize) * (h as usize);
        self.body_565.resize(px, 0);
        self.near_565.resize(px, 0);
        self.dist_q2.resize(px, 0);
        self.cov_8.resize(px, 0);
        if self.scratch.is_none() {
            self.scratch = Some(Box::default());
        }
        self.w = wu;
        self.h = hu;
        true
    }

    pub fn release(&mut self) {
        self.body_565 = Vec::new();
        self.near_565 = Vec::new();
        self.dist_q2 = Vec::new();
        self.cov_8 = Vec::new();
        self.scratch = None;
        self.w = 0;
        self.h = 0;
    }

    #[inline]
    pub fn ready(&self) -> bool {
        self.w > 0 && self.h > 0 && self.scratch.is_some()
    }

    #[inline]
    pub fn width(&self) -> u16 {
        self.w
    }

    #[inline]
    pub fn height(&self) -> u16 {
        self.h
    }
}

#[inline]
fn read_u16_le(data: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([data[off], data[off + 1]])
}

#[inline]
fn read_u32_le(data: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([data[off], data[off + 1], data[off + 2], data[off + 3]])
}

#[inline]
pub fn pack_565(r: i32, g: i32, b: i32) -> u16 {
    let rc = r.clamp(0, 255) as u16;
    let gc = g.clamp(0, 255) as u16;
    let bc = b.clamp(0, 255) as u16;
    ((rc & 0xF8) << 8) | ((gc & 0xFC) << 3) | (bc >> 3)
}

#[inline]
pub fn unpack_565(c: u16) -> (u8, u8, u8) {
    let r5 = ((c >> 11) & 0x1F) as u8;
    let g6 = ((c >> 5) & 0x3F) as u8;
    let b5 = (c & 0x1F) as u8;
    (
        (r5 << 3) | (r5 >> 2),
        (g6 << 2) | (g6 >> 4),
        (b5 << 3) | (b5 >> 2),
    )
}

#[inline]
fn scale_565(c: u16, gain: f32, add_all: i32) -> u16 {
    let (r, g, b) = unpack_565(c);
    pack_565(
        (r as f32 * gain) as i32 + add_all,
        (g as f32 * gain) as i32 + add_all,
        (b as f32 * gain) as i32 + add_all,
    )
}

pub fn compute_vsg_crc32(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

pub fn validate_vsg_header_and_crc(data: &[u8]) -> Option<u32> {
    if data.len() < 28 || data.len() > VSG_MAX_FILE_BYTES {
        return None;
    }
    if read_u32_le(data, 0) != VSG_MAGIC || data[4] != VSG_VERSION {
        return None;
    }
    let layer_count = data[7] as usize;
    if layer_count == 0 || layer_count > VSG_MAX_LAYERS {
        return None;
    }
    let expected = read_u32_le(data, data.len() - 4);
    let actual = compute_vsg_crc32(&data[..data.len() - 4]);
    if expected == actual {
        Some(actual)
    } else {
        None
    }
}

fn build_sign_fiber_emitters(sign: &mut DecodedVsgSign) {
    match sign.fiber_style {
        SignFiberStyle::Contour => {
            let mut emitted = 0usize;
            for r_idx in 0..sign.rings.len() {
                if emitted >= 140 {
                    break;
                }
                let rd = sign.rings[r_idx];
                if rd.vertex_count < 2 {
                    continue;
                }
                let step = (rd.vertex_count / 18).max(1) as usize;
                let mut i = 0usize;
                while i < rd.vertex_count as usize && emitted < 140 {
                    let v = sign.vertices[rd.start_vertex as usize + i];
                    sign.fibers.push(VsgFiberEmitter {
                        lx: v.x,
                        ly: v.y,
                        phase: ((emitted * 37) % 100) as f32 * 0.01,
                        kind: 0,
                    });
                    emitted += 1;
                    i += step;
                }
            }
        }
        SignFiberStyle::Starburst => {
            for ray in 0..12 {
                let ang = (ray as f32 / 12.0) * std::f32::consts::TAU;
                for s in 1..=7 {
                    let rad = 0.16 + s as f32 * 0.14;
                    sign.fibers.push(VsgFiberEmitter {
                        lx: ang.cos() * rad * sign.sign_half_w.max(1.0),
                        ly: ang.sin() * rad * 0.85,
                        phase: s as f32 * 0.12 + ray as f32 * 0.04,
                        kind: 1,
                    });
                }
            }
        }
        SignFiberStyle::Stars => {
            let mut seed: u32 = 0x9E37_79B9 ^ sign.crc32;
            for i in 0..64 {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let rx = (((seed >> 8) & 0xFFFF) as f32 / 32768.0) - 1.0;
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let ry = (((seed >> 8) & 0xFFFF) as f32 / 32768.0) - 1.0;
                sign.fibers.push(VsgFiberEmitter {
                    lx: rx * (sign.sign_half_w * 1.15).max(1.1),
                    ly: ry * 0.88,
                    phase: (i % 19) as f32 / 19.0,
                    kind: 2,
                });
            }
        }
        SignFiberStyle::Bulbs => {
            let bw = (sign.sign_half_w * 1.10 + 0.04).min(1.85);
            let bh = (sign.sign_half_h * 1.12 + 0.04).min(0.92);
            let nx = 14i32;
            let ny = 6i32;
            let mut idx = 0i32;
            for i in 0..=nx {
                let x = -bw + (2.0 * bw * i as f32) / nx as f32;
                sign.fibers.push(VsgFiberEmitter {
                    lx: x,
                    ly: -bh,
                    phase: (idx % 3) as f32 / 3.0,
                    kind: 3,
                });
                idx += 1;
            }
            for i in 1..ny {
                let y = -bh + (2.0 * bh * i as f32) / ny as f32;
                sign.fibers.push(VsgFiberEmitter {
                    lx: bw,
                    ly: y,
                    phase: (idx % 3) as f32 / 3.0,
                    kind: 3,
                });
                idx += 1;
            }
            for i in (0..=nx).rev() {
                let x = -bw + (2.0 * bw * i as f32) / nx as f32;
                sign.fibers.push(VsgFiberEmitter {
                    lx: x,
                    ly: bh,
                    phase: (idx % 3) as f32 / 3.0,
                    kind: 3,
                });
                idx += 1;
            }
            for i in (1..ny).rev() {
                let y = -bh + (2.0 * bh * i as f32) / ny as f32;
                sign.fibers.push(VsgFiberEmitter {
                    lx: -bw,
                    ly: y,
                    phase: (idx % 3) as f32 / 3.0,
                    kind: 3,
                });
                idx += 1;
            }
        }
        SignFiberStyle::None | SignFiberStyle::Custom => {}
    }
}

pub fn decode_vsg_binary(data: &[u8]) -> Option<DecodedVsgSign> {
    let crc = validate_vsg_header_and_crc(data)?;
    let flags = data[5];
    let has_box = (flags & 0x01) != 0;
    let chrome = (flags & 0x02) != 0;
    let fiber_style = SignFiberStyle::from_u8((flags >> 2) & 0x07);
    let wheel_mode = SignWheelMode::from_u8((flags >> 5) & 0x07);
    let default_3d = SignMode3D::from_u8(data[6]);
    let layer_count = data[7] as usize;
    let aspect = ((read_u16_le(data, 8) as f32) / 256.0).clamp(0.35, 6.0);
    let custom_fiber_count = read_u16_le(data, 10) as usize;
    if custom_fiber_count > VSG_MAX_CUSTOM_FIBERS {
        return None;
    }

    let max_half_h = if has_box { 0.76 } else { 0.82 };
    let max_half_w = 1.72;
    let (sign_half_w, sign_half_h) = if max_half_h * aspect <= max_half_w {
        (max_half_h * aspect, max_half_h)
    } else {
        (max_half_w, max_half_w / aspect)
    };

    let mut out = DecodedVsgSign {
        valid: false,
        has_box,
        chrome,
        fiber_style,
        wheel_mode,
        default_3d,
        aspect,
        sign_half_w,
        sign_half_h,
        neon_color_565: read_u16_le(data, 12),
        box_fill_565: read_u16_le(data, 14),
        box_edge_565: read_u16_le(data, 16),
        box_border_565: read_u16_le(data, 18),
        box_rim_565: read_u16_le(data, 20),
        crc32: crc,
        layers: Vec::with_capacity(layer_count),
        rings: Vec::new(),
        vertices: Vec::new(),
        fibers: Vec::new(),
    };

    let mut off = 24usize;
    let limit_off = data.len() - 4;
    let mut total_verts = 0usize;
    let max_span = sign_half_w.max(sign_half_h) * 2.0;

    for _ in 0..layer_count {
        if off + 8 > limit_off {
            return None;
        }
        let lf = data[off];
        let sw_q4 = read_u16_le(data, off + 4);
        let ring_count = read_u16_le(data, off + 6);
        let layer = VsgLayerDesc {
            group: lf & 0x03,
            even_odd: (lf & 0x04) != 0,
            stroke_only: (lf & 0x08) != 0,
            r: data[off + 1],
            g: data[off + 2],
            b: data[off + 3],
            stroke_width_iso: (sw_q4 as f32 / (16.0 * 4096.0)) * max_span,
            start_ring: out.rings.len() as u16,
            ring_count,
        };
        off += 8;

        for _ in 0..ring_count {
            if off + 2 > limit_off {
                return None;
            }
            let rh = read_u16_le(data, off);
            off += 2;
            let v_count = (rh & 0x7FFF) as usize;
            let closed = (rh & 0x8000) != 0;
            if v_count == 0
                || total_verts + v_count > VSG_MAX_TOTAL_VERTICES
                || off + v_count * 4 > limit_off
            {
                return None;
            }
            out.rings.push(VsgRingDesc {
                start_vertex: out.vertices.len() as u16,
                vertex_count: v_count as u16,
                closed,
            });
            for _ in 0..v_count {
                let qx = read_u16_le(data, off);
                let qy = read_u16_le(data, off + 2);
                off += 4;
                out.vertices.push(VsgVertexIso {
                    x: ((qx as f32 / 2048.0) - 1.0) * sign_half_w,
                    y: ((qy as f32 / 2048.0) - 1.0) * sign_half_h,
                });
            }
            total_verts += v_count;
        }
        out.layers.push(layer);
    }

    if off + custom_fiber_count * 6 > limit_off {
        return None;
    }

    build_sign_fiber_emitters(&mut out);
    for _ in 0..custom_fiber_count {
        let qx = read_u16_le(data, off);
        let qy = read_u16_le(data, off + 2);
        let ph = read_u16_le(data, off + 4);
        off += 6;
        out.fibers.push(VsgFiberEmitter {
            lx: ((qx as f32 / 2048.0) - 1.0) * sign_half_w,
            ly: ((qy as f32 / 2048.0) - 1.0) * sign_half_h,
            phase: (ph & 0x0FFF) as f32 / 4095.0,
            kind: 4,
        });
    }

    out.valid = true;
    Some(out)
}

#[derive(Clone, Copy)]
struct Camera3D {
    half_w: f32,
    half_h: f32,
    f_scale: f32,
    cam_dist: f32,
    ex0: f32,
    ex1: f32,
    ex2: f32,
    ey0: f32,
    ey1: f32,
    ey2: f32,
    ez0: f32,
    ez1: f32,
    ez2: f32,
    ox: f32,
    oy: f32,
    oz: f32,
}

impl Camera3D {
    fn make(w: u16, h: u16, yaw: f32, pitch: f32, dist: f32, zoom: f32) -> Self {
        let half_w = w as f32 * 0.5;
        let half_h = h as f32 * 0.5;
        let f_scale = half_h * zoom;
        let (sy, cy) = yaw.sin_cos();
        let (sp, cp) = pitch.sin_cos();

        let ex0 = cy;
        let ex1 = 0.0;
        let ex2 = sy;
        let ey0 = sy * sp;
        let ey1 = cp;
        let ey2 = -cy * sp;
        let ez0 = -sy * cp;
        let ez1 = sp;
        let ez2 = cy * cp;

        Self {
            half_w,
            half_h,
            f_scale,
            cam_dist: dist,
            ex0,
            ex1,
            ex2,
            ey0,
            ey1,
            ey2,
            ez0,
            ez1,
            ez2,
            ox: -dist * ex2,
            oy: -dist * ey2,
            oz: -dist * ez2,
        }
    }

    #[inline]
    fn project(&self, lx: f32, ly: f32, lz: f32) -> (f32, f32, f32) {
        let wx = lx * self.ex0 + ly * self.ey0 + lz * self.ez0;
        let wy = lx * self.ex1 + ly * self.ey1 + lz * self.ez1;
        let wz = lx * self.ex2 + ly * self.ey2 + lz * self.ez2;
        let zc = (wz + self.cam_dist).max(0.18);
        let persp = self.cam_dist / zc;
        (
            self.half_w + wx * self.f_scale * persp,
            self.half_h + wy * self.f_scale * persp,
            persp,
        )
    }
}

fn fill_compound_polygon(
    ws: &mut VsgFrameWorkspace,
    ring_offset: usize,
    ring_count: usize,
    even_odd: bool,
    color_565: u16,
) {
    let w = ws.w as i32;
    let h = ws.h as i32;
    let sc = match ws.scratch.as_mut() {
        Some(s) => s.as_mut(),
        None => return,
    };

    let mut min_yf = 1e9_f32;
    let mut max_yf = -1e9_f32;
    for r in 0..ring_count {
        let idx = ring_offset + r;
        let n = sc.ring_count[idx] as usize;
        if n < 3 {
            continue;
        }
        let st = sc.ring_start[idx] as usize;
        for i in 0..n {
            let py = sc.proj_pts[st + i].y;
            if py < min_yf {
                min_yf = py;
            }
            if py > max_yf {
                max_yf = py;
            }
        }
    }
    if min_yf > max_yf {
        return;
    }

    let y0 = (min_yf.floor() as i32).max(0);
    let y1 = (max_yf.ceil() as i32).min(h - 1);

    for y in y0..=y1 {
        let sy = y as f32 + 0.5;
        let mut hit_count = 0usize;

        for r in 0..ring_count {
            let idx = ring_offset + r;
            let n = sc.ring_count[idx] as usize;
            if n < 3 {
                continue;
            }
            let st = sc.ring_start[idx] as usize;
            for i in 0..n {
                let a = sc.proj_pts[st + i];
                let b = sc.proj_pts[st + ((i + 1) % n)];
                if (a.y <= sy && b.y > sy) || (b.y <= sy && a.y > sy) {
                    if hit_count < MAX_X_HITS {
                        sc.x_hits[hit_count] = VsgScanHit {
                            x: a.x + ((sy - a.y) / (b.y - a.y)) * (b.x - a.x),
                            dir: if b.y > a.y { 1 } else { -1 },
                        };
                        hit_count += 1;
                    }
                }
            }
        }

        if hit_count < 2 {
            continue;
        }
        for i in 1..hit_count {
            let key = sc.x_hits[i];
            let mut j = i;
            while j > 0 && sc.x_hits[j - 1].x > key.x {
                sc.x_hits[j] = sc.x_hits[j - 1];
                j -= 1;
            }
            sc.x_hits[j] = key;
        }

        let row_off = (y as usize) * (w as usize);
        if even_odd {
            let pairs = hit_count & !1;
            let mut k = 0;
            while k < pairs {
                let xa = ((sc.x_hits[k].x - 0.5).ceil() as i32).max(0);
                let xb = ((sc.x_hits[k + 1].x - 0.5).floor() as i32).min(w - 1);
                for x in xa..=xb {
                    let p = row_off + x as usize;
                    ws.body_565[p] = color_565;
                    ws.cov_8[p] = 255;
                }
                k += 2;
            }
        } else {
            let mut winding = 0i32;
            let mut span_start = 0.0f32;
            for k in 0..hit_count {
                let prev = winding;
                winding += sc.x_hits[k].dir as i32;
                if prev == 0 && winding != 0 {
                    span_start = sc.x_hits[k].x;
                } else if prev != 0 && winding == 0 {
                    let xa = ((span_start - 0.5).ceil() as i32).max(0);
                    let xb = ((sc.x_hits[k].x - 0.5).floor() as i32).min(w - 1);
                    for x in xa..=xb {
                        let p = row_off + x as usize;
                        ws.body_565[p] = color_565;
                        ws.cov_8[p] = 255;
                    }
                }
            }
        }
    }
}

fn draw_capsule_segment(
    ws: &mut VsgFrameWorkspace,
    ax: f32,
    ay: f32,
    bx: f32,
    by: f32,
    radius_px: f32,
    color_565: u16,
) {
    let w = ws.w as i32;
    let h = ws.h as i32;
    let r = radius_px.max(0.55);
    let r_sq = r * r;
    let x0 = ((ax.min(bx) - r).floor() as i32).max(0);
    let x1 = ((ax.max(bx) + r).ceil() as i32).min(w - 1);
    let y0 = ((ay.min(by) - r).floor() as i32).max(0);
    let y1 = ((ay.max(by) + r).ceil() as i32).min(h - 1);
    if x0 > x1 || y0 > y1 {
        return;
    }

    let vx = bx - ax;
    let vy = by - ay;
    let len_sq = vx * vx + vy * vy;

    for y in y0..=y1 {
        let py = y as f32 + 0.5;
        let row_off = (y as usize) * (w as usize);
        for x in x0..=x1 {
            let px = x as f32 + 0.5;
            let t = if len_sq > 1e-5 {
                (((px - ax) * vx + (py - ay) * vy) / len_sq).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let dx = px - (ax + t * vx);
            let dy = py - (ay + t * vy);
            if dx * dx + dy * dy <= r_sq {
                let p = row_off + x as usize;
                ws.body_565[p] = color_565;
                ws.cov_8[p] = 255;
            }
        }
    }
}

fn fill_quad_projected(ws: &mut VsgFrameWorkspace, q: &[VsgProjPt; 4], color_565: u16) {
    if let Some(sc) = ws.scratch.as_mut() {
        sc.proj_pts[0] = q[0];
        sc.proj_pts[1] = q[1];
        sc.proj_pts[2] = q[2];
        sc.proj_pts[3] = q[3];
        sc.ring_start[0] = 0;
        sc.ring_count[0] = 4;
        sc.ring_closed[0] = 1;
    }
    fill_compound_polygon(ws, 0, 1, true, color_565);
}

fn fill_radial_acrylic_quad(
    ws: &mut VsgFrameWorkspace,
    q: &[VsgProjPt; 4],
    cx: f32,
    cy: f32,
    radius_px: f32,
    center_565: u16,
    edge_565: u16,
) {
    fill_quad_projected(ws, q, edge_565);
    let (cr, cg, cb) = unpack_565(center_565);
    let (er, eg, eb) = unpack_565(edge_565);
    let w = ws.w as i32;
    let h = ws.h as i32;

    let mut min_x = 1e9_f32;
    let mut max_x = -1e9_f32;
    let mut min_y = 1e9_f32;
    let mut max_y = -1e9_f32;
    for pt in q {
        min_x = min_x.min(pt.x);
        max_x = max_x.max(pt.x);
        min_y = min_y.min(pt.y);
        max_y = max_y.max(pt.y);
    }
    let x0 = (min_x.floor() as i32).max(0);
    let x1 = (max_x.ceil() as i32).min(w - 1);
    let y0 = (min_y.floor() as i32).max(0);
    let y1 = (max_y.ceil() as i32).min(h - 1);
    let inv_r = 1.0 / radius_px.max(4.0);

    for y in y0..=y1 {
        let py = y as f32 + 0.5;
        let row_off = (y as usize) * (w as usize);
        for x in x0..=x1 {
            let p = row_off + x as usize;
            if ws.body_565[p] != edge_565 {
                continue;
            }
            let px = x as f32 + 0.5;
            let d = (((px - cx) * (px - cx) + (py - cy) * (py - cy)).sqrt() * inv_r).min(1.0);
            let w_center = 1.0 - d * d * (3.0 - 2.0 * d);
            ws.body_565[p] = pack_565(
                (er as f32 + (cr as f32 - er as f32) * w_center) as i32,
                (eg as f32 + (cg as f32 - eg as f32) * w_center) as i32,
                (eb as f32 + (cb as f32 - eb as f32) * w_center) as i32,
            );
        }
    }
}

fn compute_ballast_gain(elapsed_ms: u32, now_sec: f32, group: u8, gas_flicker: f32) -> f32 {
    let delay_ms = (group as u32) * 105;
    if elapsed_ms < delay_ms {
        return 0.03;
    }
    let t = elapsed_ms - delay_ms;
    let mut env = 1.0_f32;
    if t < 680 {
        let p = t as f32 / 680.0;
        let strike = (t as f32 * 0.088 + group as f32 * 1.9).sin() * (t as f32 * 0.037).cos();
        env = if p < 0.25 {
            if strike > 0.12 {
                0.96
            } else {
                0.04
            }
        } else if p < 0.58 {
            if strike > -0.18 {
                0.88
            } else {
                0.08
            }
        } else {
            0.78 + 0.22 * p + 0.08 * strike
        };
    }

    if gas_flicker > 0.005 {
        let hum = 1.0 - gas_flicker * 0.14
            + gas_flicker * 0.14 * (now_sec * 37.0 + group as f32 * 1.7).sin();
        let glitch = (now_sec * 19.3 + group as f32 * 2.3).sin()
            * (now_sec * 43.7 + group as f32 * 0.9).cos();
        let drop = if glitch > (1.0 - gas_flicker * 0.26) {
            1.0 - gas_flicker * 0.52
        } else {
            1.0
        };
        env *= hum * drop;
    }
    env.max(0.02)
}

fn sample_dichroic_wheel_rgb(mode: SignWheelMode, phase01: f32) -> (u8, u8, u8) {
    const PAL_RAINBOW: [[u8; 3]; 6] = [
        [255, 45, 95],
        [255, 195, 25],
        [65, 255, 110],
        [0, 225, 255],
        [95, 110, 255],
        [255, 65, 235],
    ];
    const PAL_SEGA: [[u8; 3]; 4] = [
        [0, 180, 255],
        [255, 255, 255],
        [0, 245, 255],
        [40, 110, 255],
    ];
    const PAL_GOLD: [[u8; 3]; 4] = [
        [255, 210, 45],
        [255, 255, 240],
        [0, 230, 255],
        [255, 130, 20],
    ];
    const PAL_DANMAKU: [[u8; 3]; 4] = [
        [255, 40, 160],
        [255, 240, 255],
        [175, 50, 255],
        [0, 235, 255],
    ];
    const PAL_XBOX: [[u8; 3]; 4] = [
        [80, 255, 30],
        [230, 255, 190],
        [16, 200, 40],
        [165, 255, 60],
    ];

    let p = phase01.rem_euclid(1.0);
    let pal: &[[u8; 3]] = match mode {
        SignWheelMode::Sega => &PAL_SEGA,
        SignWheelMode::GoldCyan => &PAL_GOLD,
        SignWheelMode::Danmaku => &PAL_DANMAKU,
        SignWheelMode::Xbox => &PAL_XBOX,
        _ => &PAL_RAINBOW,
    };
    let count = pal.len();
    let scaled = p * count as f32;
    let idx0 = (scaled as usize) % count;
    let idx1 = (idx0 + 1) % count;
    let f = scaled - scaled.floor();
    (
        (pal[idx0][0] as f32 + (pal[idx1][0] as f32 - pal[idx0][0] as f32) * f) as u8,
        (pal[idx0][1] as f32 + (pal[idx1][1] as f32 - pal[idx0][1] as f32) * f) as u8,
        (pal[idx0][2] as f32 + (pal[idx1][2] as f32 - pal[idx0][2] as f32) * f) as u8,
    )
}

#[allow(clippy::too_many_arguments)]
fn draw_vector_face_3d<F>(
    ws: &mut VsgFrameWorkspace,
    cam: &Camera3D,
    sign: &DecodedVsgSign,
    map_3d: F,
    gains: &[f32; 4],
    shade_gain: f32,
    glint_add: i32,
    draw_box: bool,
    draw_body: bool,
) where
    F: Fn(f32, f32) -> (f32, f32, f32),
{
    if sign.has_box && draw_box {
        let bw = (sign.sign_half_w * 1.11 + 0.04).min(1.85);
        let bh = (sign.sign_half_h * 1.14 + 0.04).min(0.94);
        let b_env = (0.30 + 0.70 * gains[0]) * shade_gain;

        let corners = [(-bw, -bh), (bw, -bh), (bw, bh), (-bw, bh)];
        let mut outer_q = [VsgProjPt::default(); 4];
        for i in 0..4 {
            let (x3, y3, z3) = map_3d(corners[i].0, corners[i].1);
            let (px, py, _) = cam.project(x3, y3, z3);
            outer_q[i] = VsgProjPt { x: px, y: py };
        }
        fill_quad_projected(
            ws,
            &outer_q,
            scale_565(sign.box_border_565, b_env, glint_add),
        );

        let pad_w = (bw * 0.036).max(0.03);
        let pad_h = (bh * 0.052).max(0.03);
        let in_corners = [
            (-bw + pad_w, -bh + pad_h),
            (bw - pad_w, -bh + pad_h),
            (bw - pad_w, bh - pad_h),
            (-bw + pad_w, bh - pad_h),
        ];
        let mut inner_q = [VsgProjPt::default(); 4];
        for i in 0..4 {
            let (x3, y3, z3) = map_3d(in_corners[i].0, in_corners[i].1);
            let (px, py, _) = cam.project(x3, y3, z3);
            inner_q[i] = VsgProjPt { x: px, y: py };
        }
        let (cx3, cy3, cz3) = map_3d(0.0, 0.0);
        let (cpx, cpy, _) = cam.project(cx3, cy3, cz3);
        let r_px = (inner_q[1].x - inner_q[0].x).hypot(inner_q[2].y - inner_q[1].y) * 0.58;
        fill_radial_acrylic_quad(
            ws,
            &inner_q,
            cpx,
            cpy,
            r_px,
            scale_565(sign.box_fill_565, b_env, glint_add),
            scale_565(sign.box_edge_565, b_env, glint_add / 2),
        );
    }

    if !draw_body {
        return;
    }

    for ly in &sign.layers {
        let g_env = (if sign.has_box {
            1.0
        } else {
            gains[(ly.group & 3) as usize]
        }) * shade_gain;
        let gl = if (ly.r as i32 + ly.g as i32 + ly.b as i32) > 90 {
            glint_add
        } else {
            0
        };
        let col_565 = pack_565(
            (ly.r as f32 * g_env) as i32 + gl,
            (ly.g as f32 * g_env) as i32 + gl,
            (ly.b as f32 * g_env) as i32 + gl,
        );

        let mut pt_cursor = 0usize;
        let mut ring_cursor = 0usize;
        let mut avg_scale = 1.0_f32;

        if let Some(sc) = ws.scratch.as_mut() {
            for r in 0..(ly.ring_count as usize) {
                if ring_cursor >= MAX_RING_SPANS {
                    break;
                }
                let rd = sign.rings[ly.start_ring as usize + r];
                let vc = rd.vertex_count as usize;
                if pt_cursor + vc > MAX_PROJ_PTS {
                    break;
                }
                sc.ring_start[ring_cursor] = pt_cursor as u16;
                sc.ring_count[ring_cursor] = rd.vertex_count;
                sc.ring_closed[ring_cursor] = u8::from(rd.closed);

                for i in 0..vc {
                    let v = sign.vertices[rd.start_vertex as usize + i];
                    let (x3, y3, z3) = map_3d(v.x, v.y);
                    let (px, py, p_scale) = cam.project(x3, y3, z3);
                    sc.proj_pts[pt_cursor] = VsgProjPt { x: px, y: py };
                    if i == 0 {
                        avg_scale = p_scale;
                    }
                    pt_cursor += 1;
                }
                ring_cursor += 1;
            }
        }

        if ring_cursor == 0 {
            continue;
        }

        if ly.stroke_only {
            let radius_px = (ly.stroke_width_iso * cam.f_scale * avg_scale * 0.5).max(0.60);
            for r in 0..ring_cursor {
                let (n, st, closed) = match ws.scratch.as_ref() {
                    Some(sc) => (
                        sc.ring_count[r] as usize,
                        sc.ring_start[r] as usize,
                        sc.ring_closed[r] != 0,
                    ),
                    None => break,
                };
                if n < 2 {
                    continue;
                }
                let segs = if closed { n } else { n - 1 };
                for i in 0..segs {
                    let (a, b) = match ws.scratch.as_ref() {
                        Some(sc) => (sc.proj_pts[st + i], sc.proj_pts[st + ((i + 1) % n)]),
                        None => break,
                    };
                    draw_capsule_segment(ws, a.x, a.y, b.x, b.y, radius_px, col_565);
                }
            }
        } else {
            fill_compound_polygon(ws, 0, ring_cursor, ly.even_odd, col_565);
        }
    }
}

fn compute_chamfer_distance_transform(ws: &mut VsgFrameWorkspace, fallback_neon_565: u16) {
    let w = ws.w as usize;
    let h = ws.h as usize;
    let total = w * h;

    for i in 0..total {
        if ws.cov_8[i] >= 110 {
            ws.dist_q2[i] = 0;
            let (r, g, b) = unpack_565(ws.body_565[i]);
            ws.near_565[i] = if (r as u16 + g as u16 + b as u16) < 75 {
                fallback_neon_565
            } else {
                ws.body_565[i]
            };
        } else {
            ws.dist_q2[i] = 255;
            ws.near_565[i] = fallback_neon_565;
        }
    }

    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            let idx = row + x;
            let mut best = ws.dist_q2[idx];
            if best == 0 {
                continue;
            }
            let mut best_col = ws.near_565[idx];

            if x > 0 && ws.dist_q2[idx - 1] < 250 {
                let cand = ws.dist_q2[idx - 1] + 4;
                if cand < best {
                    best = cand;
                    best_col = ws.near_565[idx - 1];
                }
            }
            if y > 0 {
                let up = idx - w;
                if ws.dist_q2[up] < 250 {
                    let cand = ws.dist_q2[up] + 4;
                    if cand < best {
                        best = cand;
                        best_col = ws.near_565[up];
                    }
                }
                if x > 0 && ws.dist_q2[up - 1] < 248 {
                    let cand = ws.dist_q2[up - 1] + 6;
                    if cand < best {
                        best = cand;
                        best_col = ws.near_565[up - 1];
                    }
                }
                if x + 1 < w && ws.dist_q2[up + 1] < 248 {
                    let cand = ws.dist_q2[up + 1] + 6;
                    if cand < best {
                        best = cand;
                        best_col = ws.near_565[up + 1];
                    }
                }
            }
            ws.dist_q2[idx] = best;
            ws.near_565[idx] = best_col;
        }
    }

    for y in (0..h).rev() {
        let row = y * w;
        for x in (0..w).rev() {
            let idx = row + x;
            let mut best = ws.dist_q2[idx];
            if best == 0 {
                continue;
            }
            let mut best_col = ws.near_565[idx];

            if x + 1 < w && ws.dist_q2[idx + 1] < 250 {
                let cand = ws.dist_q2[idx + 1] + 4;
                if cand < best {
                    best = cand;
                    best_col = ws.near_565[idx + 1];
                }
            }
            if y + 1 < h {
                let dn = idx + w;
                if ws.dist_q2[dn] < 250 {
                    let cand = ws.dist_q2[dn] + 4;
                    if cand < best {
                        best = cand;
                        best_col = ws.near_565[dn];
                    }
                }
                if x + 1 < w && ws.dist_q2[dn + 1] < 248 {
                    let cand = ws.dist_q2[dn + 1] + 6;
                    if cand < best {
                        best = cand;
                        best_col = ws.near_565[dn + 1];
                    }
                }
                if x > 0 && ws.dist_q2[dn - 1] < 248 {
                    let cand = ws.dist_q2[dn - 1] + 6;
                    if cand < best {
                        best = cand;
                        best_col = ws.near_565[dn - 1];
                    }
                }
            }
            ws.dist_q2[idx] = best;
            ws.near_565[idx] = best_col;
        }
    }
}

/// Renders one complete 60 FPS `VSG1` vector sign frame directly onto `surface` with
/// **zero heap allocations**.
#[allow(clippy::too_many_arguments)]
pub fn render_vsg_vector_frame(
    surface: &mut dyn IDrawingSurface,
    ws: &mut VsgFrameWorkspace,
    primary_sign: &DecodedVsgSign,
    cube_faces: &[&DecodedVsgSign; 4],
    params: &SignPhysicsParams,
    auto_phase_sec: f32,
    now_sec: f32,
    elapsed_ignition_ms: u32,
) {
    if !ws.ready() || !primary_sign.valid {
        return;
    }

    let w = ws.w;
    let h = ws.h;
    let px_count = (w as usize) * (h as usize);
    ws.body_565[..px_count].fill(0);
    ws.cov_8[..px_count].fill(0);

    let mut proj_fiber_count = 0usize;

    let eff_mode = if params.mode3d == SignMode3D::Auto {
        primary_sign.default_3d
    } else {
        params.mode3d
    };
    let draw_body = (params.layer_mask & SIGN_LAYER_BODY) != 0;
    let draw_box = (params.layer_mask & SIGN_LAYER_BOX) != 0;
    let draw_neon = (params.layer_mask & SIGN_LAYER_NEON) != 0;
    let draw_fiber = (params.layer_mask & SIGN_LAYER_FIBER) != 0;
    let draw_sweep = (params.layer_mask & SIGN_LAYER_SWEEP) != 0;

    let gains = [
        compute_ballast_gain(elapsed_ignition_ms, now_sec, 0, params.gas_flicker),
        compute_ballast_gain(elapsed_ignition_ms, now_sec, 1, params.gas_flicker),
        compute_ballast_gain(elapsed_ignition_ms, now_sec, 2, params.gas_flicker),
        compute_ballast_gain(elapsed_ignition_ms, now_sec, 3, params.gas_flicker),
    ];

    let panel_ratio = w as f32 / h as f32;
    let fit_scale = ((panel_ratio * 0.90) / primary_sign.sign_half_w.max(0.20))
        .min(0.88 / primary_sign.sign_half_h.max(0.20));

    let mut yaw = params.yaw_offset;
    let mut pitch = params.pitch_offset;
    match eff_mode {
        SignMode3D::Spin360 => {
            yaw += auto_phase_sec * 1.05;
            pitch += (auto_phase_sec * 0.65).sin() * 0.13;
        }
        SignMode3D::Gimbal => {
            yaw += (auto_phase_sec * 1.25).sin() * 0.58;
            pitch += (auto_phase_sec * 0.88).cos() * 0.27;
        }
        SignMode3D::Cube4 => {
            yaw += auto_phase_sec * 0.78;
            pitch += -0.22;
        }
        SignMode3D::Front2D | SignMode3D::Auto => {}
    }

    if eff_mode == SignMode3D::Cube4 {
        let sy = 0.70_f32;
        let s = (panel_ratio * 0.68).clamp(0.56, 2.85);
        let cam_dist = 2.8 + s * 3.4;
        let eff_pitch = if panel_ratio > 2.3 {
            pitch * 0.42
        } else {
            pitch
        };
        let cam = Camera3D::make(w, h, yaw, eff_pitch, cam_dist, 0.96);

        if cam.oy < -sy {
            let c0 = cam.project(-s, -sy, -s);
            let c1 = cam.project(s, -sy, -s);
            let c2 = cam.project(s, -sy, s);
            let c3 = cam.project(-s, -sy, s);
            let roof = [
                VsgProjPt { x: c0.0, y: c0.1 },
                VsgProjPt { x: c1.0, y: c1.1 },
                VsgProjPt { x: c2.0, y: c2.1 },
                VsgProjPt { x: c3.0, y: c3.1 },
            ];
            fill_quad_projected(ws, &roof, pack_565(20, 26, 38));
        } else if cam.oy > sy {
            let c0 = cam.project(-s, sy, s);
            let c1 = cam.project(s, sy, s);
            let c2 = cam.project(s, sy, -s);
            let c3 = cam.project(-s, sy, -s);
            let floor_q = [
                VsgProjPt { x: c0.0, y: c0.1 },
                VsgProjPt { x: c1.0, y: c1.1 },
                VsgProjPt { x: c2.0, y: c2.1 },
                VsgProjPt { x: c3.0, y: c3.1 },
            ];
            fill_quad_projected(ws, &floor_q, pack_565(12, 16, 24));
        }

        for (face_idx, fb_ref) in cube_faces.iter().enumerate() {
            let (vis, shade) = match face_idx {
                0 => (cam.oz < -s, 1.00_f32),
                1 => (cam.ox > s, 0.88_f32),
                2 => (cam.oz > s, 0.80_f32),
                _ => (cam.ox < -s, 0.88_f32),
            };
            if !vis {
                continue;
            }
            let fb = if fb_ref.valid { *fb_ref } else { primary_sign };
            let map_face = |u: f32, v: f32| -> (f32, f32, f32) {
                match face_idx {
                    0 => (u, v, -s),
                    1 => (s, v, u),
                    2 => (-u, v, s),
                    _ => (-s, v, -u),
                }
            };

            let f_in_w = s * 0.94;
            let f_in_h = sy * 0.90;
            let oc = [(-s, -sy), (s, -sy), (s, sy), (-s, sy)];
            let ic = [
                (-f_in_w, -f_in_h),
                (f_in_w, -f_in_h),
                (f_in_w, f_in_h),
                (-f_in_w, f_in_h),
            ];
            let mut f_outer = [VsgProjPt::default(); 4];
            let mut f_inner = [VsgProjPt::default(); 4];
            for c in 0..4 {
                let p_out = map_face(oc[c].0, oc[c].1);
                let pr_out = cam.project(p_out.0, p_out.1, p_out.2);
                f_outer[c] = VsgProjPt {
                    x: pr_out.0,
                    y: pr_out.1,
                };
                let p_in = map_face(ic[c].0, ic[c].1);
                let pr_in = cam.project(p_in.0, p_in.1, p_in.2);
                f_inner[c] = VsgProjPt {
                    x: pr_in.0,
                    y: pr_in.1,
                };
            }
            fill_quad_projected(
                ws,
                &f_outer,
                pack_565(
                    (24.0 * shade) as i32,
                    (95.0 * shade) as i32,
                    (155.0 * shade) as i32,
                ),
            );

            if fb.has_box && draw_box {
                let b_env = (0.30 + 0.70 * gains[0]) * shade;
                fill_quad_projected(ws, &f_inner, scale_565(fb.box_border_565, b_env, 0));
                let ac_w = f_in_w * 0.95;
                let ac_h = f_in_h * 0.91;
                let ac = [(-ac_w, -ac_h), (ac_w, -ac_h), (ac_w, ac_h), (-ac_w, ac_h)];
                let mut ac_q = [VsgProjPt::default(); 4];
                for c in 0..4 {
                    let p_ac = map_face(ac[c].0, ac[c].1);
                    let pr_ac = cam.project(p_ac.0, p_ac.1, p_ac.2);
                    ac_q[c] = VsgProjPt {
                        x: pr_ac.0,
                        y: pr_ac.1,
                    };
                }
                let pc = map_face(0.0, 0.0);
                let (cpx, cpy, _) = cam.project(pc.0, pc.1, pc.2);
                let r_px = (ac_q[1].x - ac_q[0].x).hypot(ac_q[2].y - ac_q[1].y) * 0.58;
                fill_radial_acrylic_quad(
                    ws,
                    &ac_q,
                    cpx,
                    cpy,
                    r_px,
                    scale_565(fb.box_fill_565, b_env, 0),
                    scale_565(fb.box_edge_565, b_env, 0),
                );
            } else {
                fill_quad_projected(ws, &f_inner, pack_565(8, 11, 18));
            }

            let pad_ratio = if fb.has_box { 0.82 } else { 0.87 };
            let logo_scale = ((s * pad_ratio) / fb.sign_half_w.max(0.05))
                .min((sy * pad_ratio) / fb.sign_half_h.max(0.05));

            if draw_body {
                draw_vector_face_3d(
                    ws,
                    &cam,
                    fb,
                    |lx, ly| map_face(lx * logo_scale, ly * logo_scale),
                    &gains,
                    shade,
                    0,
                    false,
                    true,
                );
            }

            if draw_fiber {
                let wm = fb.wheel_mode as u8;
                if let Some(sc) = ws.scratch.as_mut() {
                    for vf in &fb.fibers {
                        if proj_fiber_count >= MAX_PROJ_FIBERS {
                            break;
                        }
                        let fu = vf.lx * logo_scale;
                        let fv = vf.ly * logo_scale;
                        if fu.abs() > f_in_w || fv.abs() > f_in_h {
                            continue;
                        }
                        let p3 = map_face(fu, fv);
                        let (fpx, fpy, _) = cam.project(p3.0, p3.1, p3.2);
                        let ix = fpx.floor() as i16;
                        let iy = fpy.floor() as i16;
                        if ix >= 0 && ix < w as i16 && iy >= 0 && iy < h as i16 {
                            sc.proj_fibers[proj_fiber_count] = VsgProjFiber {
                                px: ix,
                                py: iy,
                                phase_q12: (vf.phase * 4095.0) as u16,
                                kind: vf.kind,
                                wheel_mode: wm,
                            };
                            proj_fiber_count += 1;
                        }
                    }
                }
            }
        }
    } else if eff_mode == SignMode3D::Front2D && yaw.abs() < 0.005 && pitch.abs() < 0.005 {
        let cam = Camera3D::make(w, h, 0.0, 0.0, 3.2, 1.0);
        draw_vector_face_3d(
            ws,
            &cam,
            primary_sign,
            |lx, ly| (lx * fit_scale, ly * fit_scale, 0.0),
            &gains,
            1.0,
            0,
            draw_box,
            draw_body,
        );

        if draw_fiber {
            let wm = primary_sign.wheel_mode as u8;
            if let Some(sc) = ws.scratch.as_mut() {
                for vf in &primary_sign.fibers {
                    if proj_fiber_count >= MAX_PROJ_FIBERS {
                        break;
                    }
                    let (fpx, fpy, _) = cam.project(vf.lx * fit_scale, vf.ly * fit_scale, 0.0);
                    let ix = fpx.floor() as i16;
                    let iy = fpy.floor() as i16;
                    if ix >= 0 && ix < w as i16 && iy >= 0 && iy < h as i16 {
                        sc.proj_fibers[proj_fiber_count] = VsgProjFiber {
                            px: ix,
                            py: iy,
                            phase_q12: (vf.phase * 4095.0) as u16,
                            kind: vf.kind,
                            wheel_mode: wm,
                        };
                        proj_fiber_count += 1;
                    }
                }
            }
        }
    } else {
        let view_half_w = panel_ratio.max(1.0);
        let cam_dist = (view_half_w * 2.05).max(3.1);
        let cam = Camera3D::make(w, h, yaw, pitch, cam_dist, 0.96);
        let has_box = primary_sign.has_box && draw_box;
        let depth_scale = params.depth_3d.clamp(0.15, 2.4);
        let half_thick = (if has_box { 0.125 } else { 0.062 }) * depth_scale;
        let front_visible = cam.oz <= 0.0;
        // User-selectable 3D back-face mode: false = single rigid 3D face (mirrored naturally at 180°),
        // true = double-sided sign legible on both front and back faces.
        let u_flip = if params.double_sided && !front_visible {
            -1.0
        } else {
            1.0
        };
        let near_z = if front_visible {
            -half_thick
        } else {
            half_thick
        };
        let far_z = -near_z;

        let spec_dot = (cam.ez2.abs() * 0.85 + 0.15).max(0.32);
        let glint_wave = (1.0 - (cam.ez2.abs() - 0.90).abs() * 4.5).max(0.0);
        let glint_add = (glint_wave * glint_wave * 36.0) as i32;

        if has_box {
            let bw = (primary_sign.sign_half_w * 1.11 + 0.04).min(1.85) * fit_scale;
            let bh = (primary_sign.sign_half_h * 1.14 + 0.04).min(0.94) * fit_scale;
            let (er, eg, eb) = unpack_565(primary_sign.box_edge_565);
            let (br, bg, bb) = unpack_565(primary_sign.box_border_565);
            let mr = er as f32 * 0.65 + br as f32 * 0.22;
            let mg = eg as f32 * 0.65 + bg as f32 * 0.22;
            let mb = eb as f32 * 0.65 + bb as f32 * 0.22;

            let walls: [(bool, f32, [(f32, f32, f32); 4]); 4] = [
                (
                    cam.ox < -bw,
                    0.72,
                    [
                        (-bw, -bh, near_z),
                        (-bw, bh, near_z),
                        (-bw, bh, far_z),
                        (-bw, -bh, far_z),
                    ],
                ),
                (
                    cam.ox > bw,
                    0.78,
                    [
                        (bw, -bh, near_z),
                        (bw, bh, near_z),
                        (bw, bh, far_z),
                        (bw, -bh, far_z),
                    ],
                ),
                (
                    cam.oy < -bh,
                    0.86,
                    [
                        (-bw, -bh, near_z),
                        (bw, -bh, near_z),
                        (bw, -bh, far_z),
                        (-bw, -bh, far_z),
                    ],
                ),
                (
                    cam.oy > bh,
                    0.56,
                    [
                        (-bw, bh, near_z),
                        (bw, bh, near_z),
                        (bw, bh, far_z),
                        (-bw, bh, far_z),
                    ],
                ),
            ];

            for (vis, sh, corners) in &walls {
                if !*vis {
                    continue;
                }
                let mut wq = [VsgProjPt::default(); 4];
                for c in 0..4 {
                    let (px, py, _) = cam.project(corners[c].0, corners[c].1, corners[c].2);
                    wq[c] = VsgProjPt { x: px, y: py };
                }
                fill_quad_projected(
                    ws,
                    &wq,
                    pack_565((mr * sh) as i32, (mg * sh) as i32, (mb * sh) as i32),
                );
            }

            if cam.oz.abs() > half_thick {
                draw_vector_face_3d(
                    ws,
                    &cam,
                    primary_sign,
                    |lx, ly| (lx * fit_scale * u_flip, ly * fit_scale, near_z),
                    &gains,
                    spec_dot,
                    glint_add,
                    true,
                    draw_body,
                );
            }
        } else if draw_body {
            draw_vector_face_3d(
                ws,
                &cam,
                primary_sign,
                |lx, ly| (lx * fit_scale * u_flip, ly * fit_scale, far_z),
                &gains,
                0.30,
                0,
                false,
                true,
            );

            let mut quad_count = 0usize;
            if let Some(sc) = ws.scratch.as_mut() {
                let total_verts = primary_sign.vertices.len();
                let global_step = total_verts.div_ceil(MAX_SIDE_QUADS).max(1);
                for (l_idx, ly) in primary_sign.layers.iter().enumerate() {
                    let g_env = gains[(ly.group & 3) as usize];
                    for r in 0..(ly.ring_count as usize) {
                        let rd = primary_sign.rings[ly.start_ring as usize + r];
                        let vc = rd.vertex_count as usize;
                        if vc < 2 {
                            continue;
                        }
                        let segs = if rd.closed { vc } else { vc - 1 };
                        let step = global_step;
                        let mut i = 0usize;
                        while i < segs && quad_count < MAX_SIDE_QUADS {
                            let next_idx = if i + step < segs {
                                i + step
                            } else if rd.closed {
                                0
                            } else {
                                vc - 1
                            };
                            let va = primary_sign.vertices[rd.start_vertex as usize + i];
                            let vb = primary_sign.vertices[rd.start_vertex as usize + next_idx];
                            let ax = va.x * fit_scale * u_flip;
                            let ay = va.y * fit_scale;
                            let bx = vb.x * fit_scale * u_flip;
                            let by = vb.y * fit_scale;
                            let dx = bx - ax;
                            let dy = by - ay;
                            let seg_len = dx.hypot(dy);
                            if seg_len >= 1e-4 {
                                let nx = -dy / seg_len;
                                let ny = dx / seg_len;
                                let mx = (ax + bx) * 0.5;
                                let my = (ay + by) * 0.5;
                                let dist_sq =
                                    (mx - cam.ox) * (mx - cam.ox) + (my - cam.oy) * (my - cam.oy);
                                let w_nx = nx * cam.ex0 + ny * cam.ey0;
                                let w_ny = nx * cam.ex1 + ny * cam.ey1;
                                let lambert =
                                    (0.36 + 0.24 * (w_nx * 0.7 - w_ny * 0.5 + 0.35).abs()) * g_env;

                                sc.side_quads[quad_count] = VsgSideQuad {
                                    dist_sq,
                                    ax_q4: (ax * 256.0) as i16,
                                    ay_q4: (ay * 256.0) as i16,
                                    bx_q4: (bx * 256.0) as i16,
                                    by_q4: (by * 256.0) as i16,
                                    color_565: pack_565(
                                        (ly.r as f32 * lambert) as i32 + 10,
                                        (ly.g as f32 * lambert) as i32 + 12,
                                        (ly.b as f32 * lambert) as i32 + 16,
                                    ),
                                    half_stroke_px: if ly.stroke_only {
                                        (ly.stroke_width_iso * fit_scale * cam.f_scale * 0.45)
                                            .clamp(1.0, 8.0)
                                            as u8
                                    } else {
                                        0
                                    },
                                    layer_idx: l_idx as u8,
                                };
                                quad_count += 1;
                            }
                            i += step;
                        }
                    }
                }
                // Far-to-near painter's order; break coincident depth ties deterministically by ascending layer_idx.
                sc.side_quads[..quad_count].sort_unstable_by(|a, b| {
                    let aq = (a.dist_sq * 2048.0).round() as i64;
                    let bq = (b.dist_sq * 2048.0).round() as i64;
                    bq.cmp(&aq).then_with(|| a.layer_idx.cmp(&b.layer_idx))
                });
            }

            for q_idx in 0..quad_count {
                let it = match ws.scratch.as_ref() {
                    Some(sc) => sc.side_quads[q_idx],
                    None => break,
                };
                let ax = it.ax_q4 as f32 / 256.0;
                let ay = it.ay_q4 as f32 / 256.0;
                let bx = it.bx_q4 as f32 / 256.0;
                let by = it.by_q4 as f32 / 256.0;
                let p0 = cam.project(ax, ay, near_z);
                let p1 = cam.project(bx, by, near_z);
                let p2 = cam.project(bx, by, far_z);
                let p3 = cam.project(ax, ay, far_z);
                let qp = [
                    VsgProjPt { x: p0.0, y: p0.1 },
                    VsgProjPt { x: p1.0, y: p1.1 },
                    VsgProjPt { x: p2.0, y: p2.1 },
                    VsgProjPt { x: p3.0, y: p3.1 },
                ];
                fill_quad_projected(ws, &qp, it.color_565);
                if it.half_stroke_px > 0 {
                    let r_px = it.half_stroke_px as f32 * p3.2;
                    draw_capsule_segment(
                        ws,
                        qp[0].x,
                        qp[0].y,
                        qp[1].x,
                        qp[1].y,
                        r_px,
                        it.color_565,
                    );
                    draw_capsule_segment(
                        ws,
                        qp[1].x,
                        qp[1].y,
                        qp[2].x,
                        qp[2].y,
                        r_px,
                        it.color_565,
                    );
                }
            }

            draw_vector_face_3d(
                ws,
                &cam,
                primary_sign,
                |lx, ly| (lx * fit_scale * u_flip, ly * fit_scale, near_z),
                &gains,
                spec_dot,
                glint_add,
                false,
                true,
            );
        }

        if draw_fiber && cam.oz.abs() > half_thick * 0.35 {
            let wm = primary_sign.wheel_mode as u8;
            if let Some(sc) = ws.scratch.as_mut() {
                for vf in &primary_sign.fibers {
                    if proj_fiber_count >= MAX_PROJ_FIBERS {
                        break;
                    }
                    let (fpx, fpy, _) =
                        cam.project(vf.lx * fit_scale * u_flip, vf.ly * fit_scale, near_z);
                    let ix = fpx.floor() as i16;
                    let iy = fpy.floor() as i16;
                    if ix >= 0 && ix < w as i16 && iy >= 0 && iy < h as i16 {
                        sc.proj_fibers[proj_fiber_count] = VsgProjFiber {
                            px: ix,
                            py: iy,
                            phase_q12: (vf.phase * 4095.0) as u16,
                            kind: vf.kind,
                            wheel_mode: wm,
                        };
                        proj_fiber_count += 1;
                    }
                }
            }
        }
    }

    if draw_neon && params.neon_glow > 0.01 {
        compute_chamfer_distance_transform(ws, primary_sign.neon_color_565);
    }

    let core_gain = params.core_intensity.clamp(0.50, 1.65);
    let neon_gain = if draw_neon {
        params.neon_glow * gains[0]
    } else {
        0.0
    };
    let do_sweep = draw_sweep && primary_sign.chrome;
    let sweep_pos = (now_sec * 0.55).rem_euclid(1.7) - 0.35;

    for y in 0..(h as usize) {
        let row_off = y * (w as usize);
        let ny_norm = y as f32 / h as f32;
        for x in 0..(w as usize) {
            let idx = row_off + x;
            let (mut r, mut g, mut b) = (0i32, 0i32, 0i32);

            if ws.cov_8[idx] > 0 {
                let (br, bg, bb) = unpack_565(ws.body_565[idx]);
                let lum = br as i32 + bg as i32 + bb as i32;
                let hot_boost = if !primary_sign.has_box && lum > 110 {
                    (26.0 * core_gain) as i32
                } else {
                    0
                };
                r = (br as f32 * core_gain) as i32 + hot_boost;
                g = (bg as f32 * core_gain) as i32 + hot_boost;
                b = (bb as f32 * core_gain) as i32 + hot_boost;

                if do_sweep {
                    let nx_norm = x as f32 / w as f32;
                    let band = ((nx_norm * 0.85 + ny_norm * 0.35) - sweep_pos).abs();
                    if band < 0.11 {
                        let sheen = ((1.0 - band / 0.11) * 95.0 * core_gain) as i32;
                        r += sheen;
                        g += sheen;
                        b += (sheen as f32 * 1.1) as i32;
                    }
                }
            } else if neon_gain > 0.01 && ws.dist_q2[idx] < 112 {
                let d_px = ws.dist_q2[idx] as f32 * 0.25;
                let halo = ((-d_px * 0.42).exp() * 0.72 + (-d_px * 0.16).exp() * 0.34) * neon_gain;
                let (nr, ng, nb) = unpack_565(ws.near_565[idx]);
                r = (nr as f32 * halo) as i32;
                g = (ng as f32 * halo) as i32;
                b = (nb as f32 * halo) as i32;
            }

            ws.body_565[idx] = pack_565(r, g, b);
        }
    }

    if draw_fiber && proj_fiber_count > 0 {
        let wheel_rot = now_sec * 0.42 * params.fiber_speed;
        for fi in 0..proj_fiber_count {
            let pf = match ws.scratch.as_ref() {
                Some(sc) => sc.proj_fibers[fi],
                None => break,
            };
            let ph = pf.phase_q12 as f32 / 4095.0;
            let wm = if params.wheel_override != SignWheelMode::Auto {
                params.wheel_override
            } else {
                SignWheelMode::from_u8(pf.wheel_mode)
            };

            let ((wr, wg, wb), sparkle) = if pf.kind == 3 {
                let chase_slot =
                    ((now_sec * 6.0 * params.fiber_speed.max(0.25)).floor() as i32).rem_euclid(3);
                let my_slot = ((ph * 3.0).round() as i32).rem_euclid(3);
                let sp = if chase_slot == my_slot { 1.35 } else { 0.28 };
                ((255u8, 215u8, 115u8), sp)
            } else {
                let rgb = sample_dichroic_wheel_rgb(wm, ph + wheel_rot);
                let tw =
                    0.55 + 0.45 * (now_sec * 9.5 * params.fiber_speed.max(0.3) + ph * 25.1).sin();
                (rgb, tw * tw * 1.45)
            };

            let c_idx = (pf.py as usize) * (w as usize) + (pf.px as usize);
            let (br, bg, bb) = unpack_565(ws.body_565[c_idx]);
            let hot_core = if sparkle > 0.95 { 75 } else { 0 };
            ws.body_565[c_idx] = pack_565(
                br as i32 + (wr as f32 * sparkle) as i32 + hot_core,
                bg as i32 + (wg as f32 * sparkle) as i32 + hot_core,
                bb as i32 + (wb as f32 * sparkle) as i32 + hot_core,
            );

            if sparkle > 0.65 {
                let flare = sparkle * 0.34;
                for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                    let nx = pf.px as i32 + dx;
                    let ny = pf.py as i32 + dy;
                    if nx >= 0 && nx < w as i32 && ny >= 0 && ny < h as i32 {
                        let n_idx = (ny as usize) * (w as usize) + (nx as usize);
                        let (nr, ng, nb) = unpack_565(ws.body_565[n_idx]);
                        ws.body_565[n_idx] = pack_565(
                            nr as i32 + (wr as f32 * flare) as i32,
                            ng as i32 + (wg as f32 * flare) as i32,
                            nb as i32 + (wb as f32 * flare) as i32,
                        );
                    }
                }
            }
        }
    }

    let bleed_q8 = (params.led_bloom.clamp(0.0, 1.0) * 36.0) as i32;
    if bleed_q8 <= 1 {
        surface.blit565(&ws.body_565[..px_count], 0, 0, w as u32, h as u32, None);
    } else if let Some(sc) = ws.scratch.as_mut() {
        let wu = w as usize;
        let hu = h as usize;
        for y in 0..hu {
            let row_cur = y * wu;
            let row_up = if y > 0 { (y - 1) * wu } else { row_cur };
            let row_dn = if y + 1 < hu { (y + 1) * wu } else { row_cur };
            for x in 0..wu {
                let (cr, cg, cb) = unpack_565(ws.body_565[row_cur + x]);
                let (lr, lg, lb) = unpack_565(ws.body_565[row_cur + x.saturating_sub(1)]);
                let (rr, rg, rb) = unpack_565(ws.body_565[row_cur + (x + 1).min(wu - 1)]);
                let (ur, ug, ub) = unpack_565(ws.body_565[row_up + x]);
                let (dr, dg, db) = unpack_565(ws.body_565[row_dn + x]);

                let sum_r = lr as i32 + rr as i32 + ur as i32 + dr as i32;
                let sum_g = lg as i32 + rg as i32 + ug as i32 + dg as i32;
                let sum_b = lb as i32 + rb as i32 + ub as i32 + db as i32;
                sc.out_row[x] = pack_565(
                    cr as i32 + ((sum_r * bleed_q8) >> 9),
                    cg as i32 + ((sum_g * bleed_q8) >> 9),
                    cb as i32 + ((sum_b * bleed_q8) >> 9),
                );
            }
            surface.blit565(&sc.out_row[..wu], 0, y as i32, w as u32, 1, None);
        }
    }
}
