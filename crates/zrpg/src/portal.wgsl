// The next area under the picture (`screen.rs`, `beyond.rs`): the canvas
// the eye beyond the arch draws, laid under this one wherever the world
// left it clear (the window across the way on). The pipeline blends it
// as `beyond x (1 - alpha here) + here`, so a clear pixel shows the place
// beyond, an opaque one stays as it is, and what was drawn over the window
// with some alpha (a halo, a flame) lies over the place beyond as it lay
// over the window.

#import bevy_ui::ui_vertex_output::UiVertexOutput

@group(1) @binding(0)
var beyond: texture_2d<f32>;
@group(1) @binding(1)
var beyond_sampler: sampler;

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let there = textureSampleLevel(beyond, beyond_sampler, in.uv, 0.0);
    return vec4<f32>(there.rgb, 1.0);
}
