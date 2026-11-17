// The dream rooms' sky (`dream_sky.rs`): a dome round the eye, deep
// overhead and pale at the horizon in flat bands that meet in the 4 x 4
// ordered dither, specked with stars; and the wheel hung in it, a picture
// in values seen through the sky's own air, with a bank of cloud lying
// across it. Nothing of the scene's light, haze or tone falls on any of
// it: the colours given are the colours shown.

#import bevy_pbr::{
    forward_io::VertexOutput,
    mesh_view_bindings::view,
}

struct Sky {
    // Linear colours, as shown: overhead, at the horizon, and the wheel's
    // light (w: how brightly it burns now).
    zenith: vec4<f32>,
    horizon: vec4<f32>,
    light: vec4<f32>,
    // x: where the bands reach the zenith (radians over the horizon), y:
    // how many bands, z: how thick the stars are, w: 0 the dome, 1 the
    // wheel.
    params: vec4<f32>,
    // Which way the wheel stands, and (w) the cosine of how far round it
    // the sky glows.
    wheel: vec4<f32>,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> sky: Sky;
@group(#{MATERIAL_BIND_GROUP}) @binding(1) var picture: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(2) var picture_sampler: sampler;

// How much of the wheel shows through the sky's air: its set-back lines,
// and its brightest.
const WHEEL_DIM: f32 = 0.55;
const WHEEL_BRIGHT: f32 = 0.9;

// The 4 x 4 ordered dither's threshold (0 to 1) at a pixel, as
// `depth_grade.wgsl` has it.
fn bayer4(p: vec2<f32>) -> f32 {
    let q = vec2<u32>(floor(p)) & vec2<u32>(3u);
    let x = q.x;
    let y = q.y;
    let a = ((x ^ y) & 1u) * 2u + (y & 1u);
    let b = (((x >> 1u) ^ (y >> 1u)) & 1u) * 2u + ((y >> 1u) & 1u);
    return (f32(a * 4u + b) + 0.5) / 16.0;
}

fn hash(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453);
}

// The dome's colour toward `dir`, at the picture's pixel `p`: its bands,
// the wheel's glow and rays, and the stars.
fn dome(dir: vec3<f32>, p: vec2<f32>) -> vec3<f32> {
    let el = asin(clamp(dir.y, -1.0, 1.0));
    // How far up the bands (0 at the horizon, 1 overhead), laid closer
    // near the horizon, where the glow is.
    var t = sqrt(clamp(el / sky.params.x, 0.0, 1.0));
    // Round the wheel the sky glows: its bands bend into rings, paler
    // nearer it.
    let near = smoothstep(sky.wheel.w, 1.0, dot(dir, sky.wheel.xyz));
    t = t * (1.0 - 0.85 * near);
    let e = t * sky.params.y;
    let f = fract(e);
    // Flat bands; a sliver of each, where it meets the next, dithered.
    let up = smoothstep(0.82, 1.0, f);
    let level = floor(e) + step(bayer4(p), up);
    var c = mix(sky.horizon.rgb, sky.zenith.rgb, clamp(level / sky.params.y, 0.0, 1.0));
    // The wheel is the sky's light: round it the sky takes its accent in
    // three flat rings, brighter inward, and long thin rays run out from
    // it, a pixel wide, thinning out (by the dither) toward their ends.
    let w = sky.wheel.xyz;
    let theta = acos(clamp(dot(dir, w), -1.0, 1.0));
    let ring = clamp(1.0 - theta / 0.62, 0.0, 1.0) * 3.0;
    let ring_up = smoothstep(0.8, 1.0, fract(ring));
    let rings = floor(ring) + step(bayer4(p + vec2<f32>(2.0, 1.0)), ring_up);
    c = mix(c, sky.light.rgb * sky.light.w, rings * 0.16);
    let side = normalize(cross(w, vec3<f32>(0.0, 1.0, 0.0)));
    let upward = cross(side, w);
    let phi = atan2(dot(dir, upward), dot(dir, side));
    let px = max(length(fwidth(dir)), 1e-5);
    let rays = 18.0;
    let k = floor(phi / 6.2831853 * rays + 0.5);
    let ray_at = (k + (hash(vec2<f32>(k, 3.0)) - 0.5) * 0.3) * 6.2831853 / rays;
    let off = abs(theta * sin(phi - ray_at));
    let reach = 0.42 + 0.55 * hash(vec2<f32>(k, 9.0));
    let along = clamp((theta - 0.3) / max(reach - 0.3, 1e-3), 0.0, 1.0);
    if (off < 0.55 * px && theta > 0.3 && theta < reach && bayer4(p) > along) {
        c = mix(c, sky.light.rgb, 0.55 * (1.0 - along * 0.5));
    }
    // Stars: a speck in some cells of the sky, about two pixels across,
    // fixed to the sky and thicker higher up; one in eight bright.
    let az = atan2(dir.x, dir.z);
    let at = vec2<f32>(az, el) / 0.0085;
    let cell = floor(at);
    let h = hash(cell);
    // Only in the deep sky, overhead, never in the glow.
    let thick = sky.params.z * smoothstep(0.5, 0.95, t) * (1.0 - smoothstep(0.0, 0.25, rings));
    // A speck is the middle of its cell, about a pixel; one in four bright.
    let mid = all(abs(fract(at) - vec2<f32>(0.5)) < vec2<f32>(0.27));
    if (h < thick && mid) {
        let bright = select(0.45, 0.9, hash(cell + vec2<f32>(7.0, 3.0)) < 0.25);
        c = mix(c, sky.light.rgb, bright);
    }
    return c;
}

// Smooth value noise along a line, and over the sky's face.
fn noise1(x: f32) -> f32 {
    let i = floor(x);
    let f = fract(x);
    return mix(hash(vec2<f32>(i, 17.0)), hash(vec2<f32>(i + 1.0, 17.0)), f * f * (3.0 - 2.0 * f));
}

fn noise2(q: vec2<f32>) -> f32 {
    let i = floor(q);
    let f = fract(q);
    let s = f * f * (3.0 - 2.0 * f);
    let a = mix(hash(i), hash(i + vec2<f32>(1.0, 0.0)), s.x);
    let b = mix(hash(i + vec2<f32>(0.0, 1.0)), hash(i + vec2<f32>(1.0, 1.0)), s.x);
    return mix(a, b, s.y);
}

// A point of the sky as (how far round from the wheel, how high), in
// radians.
fn bank_at(dir: vec3<f32>) -> vec2<f32> {
    let w = sky.wheel.xyz;
    var da = atan2(dir.x, dir.z) - atan2(w.x, w.z);
    da = da - 6.2831853 * round(da / 6.2831853);
    return vec2<f32>(da, asin(clamp(dir.y, -1.0, 1.0)));
}

// How thick the cloud is at `q` (`bank_at`): a bank of long strata in the
// wheel's quarter of the sky, one low across its foot and a thinner one
// over its crown, each wavering in height and breaking along its length;
// none elsewhere.
fn cloud(q: vec2<f32>) -> f32 {
    let w_el = asin(clamp(sky.wheel.y, -1.0, 1.0));
    // Each floor's wheel stands at its own bearing; its clouds lie their
    // own way with it.
    let o = sky.wheel.x * 37.0;
    let lumps = noise2(vec2<f32>(q.x * 9.0 + o, q.y * 26.0)) - 0.5;
    let low_mid = w_el - 0.06 + 0.03 * (noise1(q.x * 3.0 + o) - 0.5);
    let low_thick = 0.045 * (0.45 + noise1(q.x * 2.2 + o + 5.0));
    let low = 1.0 - abs(q.y - low_mid) / max(low_thick, 1e-3);
    let high_mid = w_el + 0.075 + 0.025 * (noise1(q.x * 2.5 + o + 11.0) - 0.5);
    let high_thick = 0.016 * (0.2 + 1.2 * noise1(q.x * 3.4 + o + 23.0));
    let high = 1.0 - abs(q.y - high_mid) / max(high_thick, 1e-3);
    let bank = 1.0 - smoothstep(0.9, 1.5, abs(q.x));
    return (max(low, high * 0.8) + 0.45 * lumps) * bank;
}

// Cloud over `c`, the sky's colour behind it toward `dir`: flat, in two
// strengths (a veil a third over the sky, its body two thirds), met in the
// dither. Its body is a step deeper than the sky it crosses, so the wheel
// sinks behind it; the edge it turns to the horizon's glow below takes
// that glow, and near the wheel the edge it turns to the wheel takes the
// wheel's light: one light over sky, wheel and cloud. (`pixel`: how far
// apart two of the picture's pixels are, in radians.)
fn clouded(c: vec3<f32>, dir: vec3<f32>, p: vec2<f32>, pixel: f32) -> vec3<f32> {
    let q = bank_at(dir);
    let d = cloud(q);
    let veil = step(bayer4(p + vec2<f32>(1.0, 3.0)), smoothstep(0.08, 0.16, d));
    let body = step(bayer4(p + vec2<f32>(3.0, 2.0)), smoothstep(0.4, 0.48, d));
    if (veil + body < 0.5) {
        return c;
    }
    // The rims: what lies a few pixels below, and a few toward the wheel.
    let px = pixel * 3.0;
    let w_el = asin(clamp(sky.wheel.y, -1.0, 1.0));
    let to_wheel = normalize(vec2<f32>(-q.x, w_el - q.y) + vec2<f32>(1e-5, 0.0));
    let under = cloud(q - vec2<f32>(0.0, px)) < 0.44;
    let theta = acos(clamp(dot(dir, sky.wheel.xyz), -1.0, 1.0));
    let facing = cloud(q + to_wheel * px) < 0.44 && theta < 0.62;
    var tone = mix(c, sky.zenith.rgb, 0.3);
    if (under) {
        tone = mix(c, sky.horizon.rgb, 0.55);
    }
    if (facing) {
        tone = mix(c, sky.light.rgb, 0.4);
    }
    return mix(c, tone, select(1.0 / 3.0, 2.0 / 3.0, body > 0.5));
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let dir = normalize(in.world_position.xyz - view.world_position.xyz);
    let p = in.position.xy;
    let pixel = max(length(fwidth(dir)), 1e-5);
    let behind = dome(dir, p);
    if (sky.params.w > 0.5) {
        // The wheel: its values, in the room's light, breathing.
        let c = textureSampleLevel(picture, picture_sampler, in.uv, 0.0);
        if (c.a < 0.5) {
            discard;
        }
        // It hangs far off in the sky's own air: what is set back in it is
        // the sky a step deeper, what burns brightest the wheel's light
        // seen through that air, and the air lies over all of it, so it
        // keeps the sky's value and only leans to its accent (from across
        // the hue wheel from the sky's); its core burns pale, not white.
        // Cloud passes in front of it.
        let v = sqrt(dot(c.rgb, vec3<f32>(0.2126, 0.7152, 0.0722)));
        let tone = smoothstep(0.35, 0.9, v);
        let set_back = mix(behind, sky.zenith.rgb, 0.35);
        let burning = mix(behind, sky.light.rgb, 0.75);
        let lit = mix(set_back, burning, tone);
        let core = mix(sky.light.rgb, vec3<f32>(1.0), 0.5);
        let hot = mix(lit, core, 0.6 * smoothstep(0.93, 1.0, v)) * mix(1.0, sky.light.w, v);
        let seen = mix(behind, hot, mix(WHEEL_DIM, WHEEL_BRIGHT, tone));
        return vec4<f32>(clouded(seen, dir, p, pixel), 1.0);
    }
    return vec4<f32>(clouded(behind, dir, p, pixel), 1.0);
}
