// The dream rooms' sky (`dream_sky.rs`): a dome round the eye, deep
// overhead and pale at the horizon in flat bands that meet in the 4 x 4
// ordered dither, specked with stars; and the wheel hung in it, a picture
// in values tinted with the room's light. Nothing of the scene's light,
// haze or tone falls on it: the colours given are the colours shown.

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

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    if (sky.params.w > 0.5) {
        // The wheel: its values, in the room's light, breathing.
        let c = textureSampleLevel(picture, picture_sampler, in.uv, 0.0);
        if (c.a < 0.5) {
            discard;
        }
        // What is set back in it takes the sky's own deep colour, what
        // burns brightest the wheel's light: one hue family with the sky.
        // Its light is the room's one accent, against the sky's hue, and
        // its core burns white.
        let v = sqrt(dot(c.rgb, vec3<f32>(0.2126, 0.7152, 0.0722)));
        let lit = mix(sky.zenith.rgb, sky.light.rgb, smoothstep(0.35, 0.9, v));
        let hot = mix(lit, vec3<f32>(1.0), smoothstep(0.93, 1.0, v));
        return vec4<f32>(hot * mix(1.0, sky.light.w, v), 1.0);
    }
    let dir = normalize(in.world_position.xyz - view.world_position.xyz);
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
    let level = floor(e) + step(bayer4(in.position.xy), up);
    var c = mix(sky.horizon.rgb, sky.zenith.rgb, clamp(level / sky.params.y, 0.0, 1.0));
    // The wheel is the sky's light: round it the sky takes its accent in
    // three flat rings, brighter inward, and long thin rays run out from
    // it, a pixel wide, thinning out (by the dither) toward their ends.
    let w = sky.wheel.xyz;
    let theta = acos(clamp(dot(dir, w), -1.0, 1.0));
    let ring = clamp(1.0 - theta / 0.62, 0.0, 1.0) * 3.0;
    let ring_up = smoothstep(0.8, 1.0, fract(ring));
    let rings = floor(ring) + step(bayer4(in.position.xy + vec2<f32>(2.0, 1.0)), ring_up);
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
    if (off < 0.55 * px && theta > 0.3 && theta < reach && bayer4(in.position.xy) > along) {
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
    return vec4<f32>(c, 1.0);
}
