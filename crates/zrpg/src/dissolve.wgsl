// The last picture of the area left behind, over the first of the next,
// dithering away (`screen.rs`): on the canvas's own pixels, by the 4 x 4
// ordered matrix the rest of the art dithers by, a canvas pixel of the old
// picture kept where the matrix has not yet taken it. What is kept shows as
// it was, leaned a little toward the next place's colour mid-way.

#import bevy_ui::ui_vertex_output::UiVertexOutput

struct Dissolve {
    // The next place's colour (linear rgb) and how far the kept pixels lean
    // toward it (a).
    tint: vec4<f32>,
    // How many of the matrix's 16 places still keep the old picture (x).
    level: vec4<f32>,
}

@group(1) @binding(0)
var<uniform> dissolve: Dissolve;
@group(1) @binding(1)
var frozen: texture_2d<f32>;
@group(1) @binding(2)
var frozen_sampler: sampler;

// The ordered matrix's value at a pixel (`textures::BAYER`, row y, column x).
fn bayer(p: vec2<u32>) -> u32 {
    let x = p.x & 3u;
    let y = p.y & 3u;
    let xy = x ^ y;
    return ((xy & 1u) << 3u) | ((y & 1u) << 2u) | (xy & 2u) | ((y & 2u) >> 1u);
}

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let pixel = floor(in.position.xy);
    if f32(bayer(vec2<u32>(pixel))) >= dissolve.level.x {
        discard;
    }
    // By where on the layer, not by pixel: a picture held through a resize
    // is still the whole picture, stretched over the new canvas.
    let old = textureSampleLevel(frozen, frozen_sampler, in.uv, 0.0);
    return vec4<f32>(mix(old.rgb, dissolve.tint.rgb, dissolve.tint.a), 1.0);
}
