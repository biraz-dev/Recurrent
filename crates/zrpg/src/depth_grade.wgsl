// Depth grading for lit surfaces: Bevy's standard PBR shading, then a split
// tone and two distance effects before the built-in fog and tonemapping run:
//
// - split tone: what the light barely reaches takes the place's shade tint,
//   what it lights takes its key tint (judged by light over paint);
// - desaturation: colours drain toward a tinted grey with distance;
// - darkness: brightness falls away with distance (on top of light falloff).
// Bright pixels resist both, so a lit room down a corridor keeps its colour.
// Low mist (blended) also fades out toward the eye.
//
// A place may also lay its light in steps: a pool of light then falls off
// in bands, a few to each halving, that meet in an ordered dither on the
// picture's own pixels, instead of a smooth gradient no brush would leave.
// Only the light is stepped (light over paint), never the paint.
//
// Mirrors bevy_pbr's own `pbr.wgsl` fragment entry point; see
// `atmosphere.rs` for the parameters.

#import bevy_pbr::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::alpha_discard,
    mesh_view_bindings::view,
}

#ifdef PREPASS_PIPELINE
#import bevy_pbr::{
    prepass_io::{VertexOutput, FragmentOutput},
    pbr_deferred_functions::deferred_output,
}
#else
#import bevy_pbr::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    pbr_types::STANDARD_MATERIAL_FLAGS_UNLIT_BIT,
}
#endif

struct DepthGrade {
    // x: distance where grading starts, y: distance where it is complete,
    // z: desaturation at full distance (0..1), w: brightness at full distance.
    params: vec4<f32>,
    // rgb: the tint far-away colours drain toward (multiplied into the grey).
    // w: how much of its light a wall or a ceiling right at the eye keeps
    // (1: all of it): what stands beside you is in your own shadow, a dark
    // frame round the view, and comes into the light over the first cell
    // and a half.
    tint: vec4<f32>,
    // x: how far it has dissolved (0..1), y: the pixel grid it breaks up on,
    // z: the force of a blow landing (0..1, already fading), w: seconds since.
    dream: vec4<f32>,
    // x: albedo saturation (1 = as painted); y, z: the illumination band
    // (light over paint) over which the split tone moves from shade to key;
    // w: how much bright pixels resist distance grading (0 = not at all).
    surface: vec4<f32>,
    // The split tone: rgb the tint (luminance 1) of what the light barely
    // reaches, w its strength; then the same for what it lights.
    shade: vec4<f32>,
    key: vec4<f32>,
    // Low mist: gone nearer the eye than x, whole from y on (y = 0: not
    // mist). z: how many steps the light falls through as it halves (0: it
    // is not stepped); w: the share of each step over which it is dithered
    // into the next.
    air: vec4<f32>,
}

// Where on a sprite blows land, in its quad's UVs: about the chest.
const IMPACT_AT: vec2<f32> = vec2<f32>(0.5, 0.45);

// A blow landing: a shockwave ring spreads out from the chest, bending the
// picture outward as it passes, while the whole body shudders side to
// side. Both scale with the force. Returns the bent UV and how bright the
// ring is here.
fn impact(uv: vec2<f32>, force: f32, age: f32) -> vec3<f32> {
    let d = uv - IMPACT_AT;
    let r = length(d);
    let radius = age * 1.8;
    let ring = exp(-pow((r - radius) / 0.07, 2.0));
    let push = d / max(r, 0.001) * ring * force * 0.04;
    let shudder = sin(uv.y * 48.0 + age * 95.0) * force * 0.012;
    // Stay inside this frame of the sheet.
    let bent = clamp(uv - push + vec2<f32>(shudder, 0.0), vec2<f32>(0.004), vec2<f32>(0.996));
    // Only the spreading ring catches the light, not the point it starts.
    return vec3<f32>(bent, ring * force * smoothstep(0.03, 0.15, radius));
}

// The dark frame nearest the eye (`DepthGrade::tint.w`): darkest nearer
// than x, gone from y on.
const NEAR_FRAME: vec2<f32> = vec2<f32>(0.5, 1.9);

// A 4 x 4 ordered dither: the threshold (0 to 1) of the picture's pixel at
// `p`.
fn bayer4(p: vec2<f32>) -> f32 {
    let q = vec2<u32>(floor(p)) & vec2<u32>(3u);
    let x = q.x;
    let y = q.y;
    // The 2 x 2 pattern (0 2 / 3 1), applied at two scales.
    let a = ((x ^ y) & 1u) * 2u + (y & 1u);
    let b = (((x >> 1u) ^ (y >> 1u)) & 1u) * 2u + ((y >> 1u) & 1u);
    return (f32(a * 4u + b) + 0.5) / 16.0;
}

@group(#{MATERIAL_BIND_GROUP}) @binding(100) var<uniform> grade: DepthGrade;

@fragment
fn fragment(
    in: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    // A blow bends the picture before it is sampled.
    var bent_in = in;
    var impact_glow = 0.0;
#ifdef VERTEX_UVS_A
    if (grade.dream.z > 0.0) {
        let hit = impact(in.uv, grade.dream.z, grade.dream.w);
        bent_in.uv = hit.xy;
        impact_glow = hit.z;
    }
#endif
    var pbr_input = pbr_input_from_standard_material(bent_in, is_front);
    pbr_input.material.base_color = alpha_discard(pbr_input.material, pbr_input.material.base_color);
    // How much of its painted colour a surface keeps before it is lit.
    let albedo = pbr_input.material.base_color.rgb;
    let albedo_luma = dot(albedo, vec3<f32>(0.2126, 0.7152, 0.0722));
    pbr_input.material.base_color = vec4<f32>(
        mix(vec3<f32>(albedo_luma), albedo, grade.surface.x),
        pbr_input.material.base_color.a,
    );
#ifndef PREPASS_PIPELINE
#ifdef VERTEX_COLORS
    // Bevy adds emission after the light and never shades it by vertex
    // colour; without this a glowing floor would ignore its baked corner
    // shading.
    pbr_input.material.emissive = vec4<f32>(
        pbr_input.material.emissive.rgb * in.color.rgb,
        pbr_input.material.emissive.a,
    );
#endif
#endif

    // Dissolving like a dream: pixels drop out in a fixed random order; the
    // ones about to go glow pale first.
    var dream_glow = 0.0;
#ifdef VERTEX_UVS_A
    if (grade.dream.x > 0.0) {
        let cell = floor(in.uv * grade.dream.y);
        let h = fract(sin(dot(cell, vec2<f32>(12.9898, 78.233))) * 43758.5453);
        if (h < grade.dream.x) {
            discard;
        }
        dream_glow = 1.0 - smoothstep(grade.dream.x, grade.dream.x + 0.18, h);
    }
#endif

#ifdef PREPASS_PIPELINE
    let out = deferred_output(in, pbr_input);
#else
    var out: FragmentOutput;
    let weights = vec3<f32>(0.2126, 0.7152, 0.0722);
    if (pbr_input.material.flags & STANDARD_MATERIAL_FLAGS_UNLIT_BIT) == 0u {
        out.color = apply_pbr_lighting(pbr_input);
        // How lit this pixel is, against its own paint: albedo and baked
        // shading cancel out, so dark paint is never taken for shadow.
        let paint = max(dot(pbr_input.material.base_color.rgb, weights), 1e-3);
        var illum = dot(out.color.rgb, weights) / paint;
        if (grade.air.z > 0.0) {
            // The light in steps: each pixel takes the step below or the
            // step above, by its place in the dither, near where they meet.
            let e = log2(max(illum, 1e-4)) * grade.air.z;
            let f = fract(e);
            let half_w = max(grade.air.w * 0.5, 1e-3);
            let up = smoothstep(0.5 - half_w, 0.5 + half_w, f);
            let level = floor(e) + step(bayer4(in.position.xy), up);
            let stepped = exp2(level / grade.air.z);
            out.color = vec4<f32>(out.color.rgb * (stepped / max(illum, 1e-4)), out.color.a);
            illum = stepped;
        }
        let k = smoothstep(grade.surface.y, grade.surface.z, illum);
        let shade = mix(vec3<f32>(1.0), grade.shade.rgb, grade.shade.w);
        let key = mix(vec3<f32>(1.0), grade.key.rgb, grade.key.w);
        out.color = vec4<f32>(out.color.rgb * mix(shade, key, k), out.color.a);
    } else {
        out.color = pbr_input.material.base_color;
    }

    let d = distance(in.world_position.xyz, view.world_position.xyz);
    // The frame nearest the eye stays dark: walls, members and the ceiling,
    // never the floor you are about to step on.
    let upward = smoothstep(0.3, 0.7, in.world_normal.y);
    let framed = mix(mix(grade.tint.w, 1.0, upward), 1.0, smoothstep(NEAR_FRAME.x, NEAR_FRAME.y, d));
    out.color = vec4<f32>(out.color.rgb * framed, out.color.a);
    let t = smoothstep(grade.params.x, grade.params.y, d);
    let luma = dot(out.color.rgb, weights);
    // Bright pixels resist the distance grade.
    let td = t * (1.0 - grade.surface.w * smoothstep(0.25, 0.9, luma));
    let drained = mix(out.color.rgb, vec3<f32>(luma) * grade.tint.rgb, td * grade.params.z);
    out.color = vec4<f32>(drained * mix(1.0, grade.params.w, td), out.color.a);
    out.color = vec4<f32>(out.color.rgb + vec3<f32>(0.7, 0.85, 1.0) * 1.6 * dream_glow, out.color.a);
    // The shockwave catches the light a little as it passes.
    out.color = vec4<f32>(out.color.rgb + vec3<f32>(1.0, 0.9, 0.8) * 0.35 * impact_glow, out.color.a);
    // Mist lies ahead of you, never around you.
    if (grade.air.y > 0.0) {
        out.color = vec4<f32>(out.color.rgb, out.color.a * smoothstep(grade.air.x, grade.air.y, d));
    }

    // Fog, alpha handling and in-shader tonemapping, as in the standard shader.
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
#endif

    return out;
}
