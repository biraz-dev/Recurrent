// Light added to the picture: the rune gauntlets' runes, lightning and
// sparks (`fist_view.rs`). A sheet holds light as `tools/make_fist_view.py`
// makes it: alpha the brightest channel, colour the light over alpha (sRGB
// values), so colour times alpha is the light. It is brought into linear
// light, recoloured as asked and scaled, and added to what is there (the
// pipeline blends one to one): light is never tinted by the place.

#import bevy_ui::ui_vertex_output::UiVertexOutput

struct FistLight {
    // Where the cut lies on the sheet, in UV: its corner (xy) and size (zw).
    cut: vec4<f32>,
    // How bright the light is drawn, channel by channel (rgb), and how far
    // it is recoloured (a: 0 as made, 1 wholly).
    gain: vec4<f32>,
    // The recoloured light's white and its colour (linear rgb; the colour's
    // brightest channel 1).
    white: vec4<f32>,
    hue: vec4<f32>,
}

@group(1) @binding(0)
var<uniform> light: FistLight;
@group(1) @binding(1)
var sheet: texture_2d<f32>;
@group(1) @binding(2)
var sheet_sampler: sampler;

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    let low = c / 12.92;
    let high = pow((c + vec3<f32>(0.055)) / 1.055, vec3<f32>(2.4));
    return select(high, low, c <= vec3<f32>(0.04045));
}

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let texel = textureSample(sheet, sheet_sampler, light.cut.xy + in.uv * light.cut.zw);
    let lit = to_linear(texel.rgb * texel.a);
    // Its white, and its colour over the white: the colour takes the new
    // hue at its own strength, the white the new white.
    let white = min(lit.r, min(lit.g, lit.b));
    let colour = lit - vec3<f32>(white);
    let strength = max(colour.r, max(colour.g, colour.b));
    let recoloured = white * light.white.rgb + strength * light.hue.rgb;
    let out = mix(lit, recoloured, light.gain.a) * light.gain.rgb;
    return vec4<f32>(out, 0.0);
}
