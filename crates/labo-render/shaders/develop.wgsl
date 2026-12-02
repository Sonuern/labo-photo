// Développement N&B : image latente (R32Float) -> épreuve visible.
// Miroir de develop::reflectance (Rust). Sortie LINÉAIRE : utiliser une surface sRGB.

struct Params {
    k: f32,
    log_e0: f32,
    dmax: f32,
    dmin: f32,
    fog: f32,
    wetness: f32,
    paper_white: f32,
    _pad: f32,
};

@group(0) @binding(0) var latent: texture_2d<f32>;
@group(0) @binding(1) var<uniform> p: Params;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> VsOut {
    // Triangle plein écran
    var xy = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    var out: VsOut;
    out.pos = vec4<f32>(xy * 2.0 - 1.0, 0.0, 1.0);
    out.uv = vec2<f32>(xy.x, 1.0 - xy.y);
    return out;
}

const LOG10_2: f32 = 0.30102999566;
const LOG2_10: f32 = 3.321928;
const WET_DARKEN: f32 = 0.30;

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let dims = vec2<f32>(textureDimensions(latent));
    let coord = vec2<i32>(clamp(in.uv * dims, vec2<f32>(0.0), dims - vec2<f32>(1.0)));
    let e = textureLoad(latent, coord, 0).r;

    let log_e = log2(e + 1e-6) * LOG10_2;
    let s = 1.0 / (1.0 + exp(-p.k * (log_e - p.log_e0)));
    let d = p.dmin + p.fog + p.dmax * s;
    var refl = p.paper_white * exp2(-d * LOG2_10);
    refl = refl * (1.0 - WET_DARKEN * p.wetness);
    return vec4<f32>(refl, refl, refl, 1.0);
}
