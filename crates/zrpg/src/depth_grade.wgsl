// Depth grading for lit surfaces: Bevy's standard PBR shading, then a split
// tone and two distance effects before the built-in fog and tonemapping run:
//
// - split tone: what the light barely reaches takes the place's shade tint,
//   what it lights takes its key tint (judged by light over paint);
// - desaturation: colours drain toward a tinted grey with distance;
// - darkness: brightness falls away with distance (on top of light falloff).
// Bright pixels resist both, so a lit room down a corridor keeps its colour.
// Low mist (blended) also fades out toward the eye. A creature's tells (a
// wind-up, a wound, a stagger) glow in its own picture, lights flaring and
// darks staying dark, and a wind-up runs a hot rim round its outline.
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
    pbr_bindings,
}

#ifdef PREPASS_PIPELINE
#import bevy_pbr::{
    prepass_io::{VertexOutput, FragmentOutput},
    pbr_deferred_functions::deferred_output,
}
#else
#import bevy_pbr::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::{fog, globals},
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    pbr_types::{STANDARD_MATERIAL_FLAGS_UNLIT_BIT, STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT},
}
// --- sprite relief (begin): its one import -------------------------------
#import bevy_pbr::pbr_types::STANDARD_MATERIAL_FLAGS_DOUBLE_SIDED_BIT
// --- sprite relief (end) --------------------------------------------------
// --- stone relief (begin): its one import --------------------------------
#import bevy_pbr::pbr_types::STANDARD_MATERIAL_FLAGS_METALLIC_ROUGHNESS_TEXTURE_BIT
// --- stone relief (end) ---------------------------------------------------
// AIR (`ZRPG_AIR`): the lights whose glow the air carries (Bevy's own
// clustered lights: the uniform path on WebGL2).
#import bevy_pbr::{
    mesh_view_bindings::clustered_lights,
    clustered_forward as clustering,
    pbr_types::{
        STANDARD_MATERIAL_FLAGS_ALPHA_MODE_RESERVED_BITS,
        STANDARD_MATERIAL_FLAGS_ALPHA_MODE_OPAQUE,
        STANDARD_MATERIAL_FLAGS_ALPHA_MODE_MASK,
    },
}
// --- shadows (begin): their imports (`ZRPG_SHADOWS`) ----------------------
#import bevy_pbr::{
    shadows as cast,
    mesh_types::MESH_FLAGS_SHADOW_RECEIVER_BIT,
    mesh_view_types::{POINT_LIGHT_FLAGS_SHADOWS_ENABLED_BIT, POINT_LIGHT_FLAGS_SPOT_LIGHT_Y_NEGATIVE},
}
// --- shadows (end) ---------------------------------------------------------
// AIR: the even fill (Bevy's own ambient term), which the dark takes back.
#import bevy_pbr::{
    ambient::ambient_light,
    pbr_functions::{calculate_diffuse_color, calculate_F0},
}
#endif

struct DepthGrade {
    // x: distance where grading starts, y: distance where it is complete,
    // z: desaturation at full distance (0..1), w: brightness at full distance.
    params: vec4<f32>,
    // rgb: the tint far-away colours drain toward (multiplied into the grey).
    // w: how much of its light a wall or a ceiling right at the eye keeps
    // (1: all of it): what stands beside you is in your own shadow, a dark
    // frame round the view, and comes into the light over the first
    // cell.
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
    // mist). A creature's tells: z how bright the rim round its outline is
    // (0 = none), w how far its emission follows its own picture (0 = a flat
    // glow, 1 = darks stay dark).
    air: vec4<f32>,
    // The light laid in steps: x how many steps it falls through as it
    // halves (0: it is not stepped); y the share of each step over which it
    // is dithered into the next. z: how far the dark frame nearest the eye
    // (`tint.w`) turns to the shade's hue (0: not at all). w: the most
    // light that frame shows, however much falls on it (0: no limit).
    light: vec4<f32>,
    // The darks fall to black: x the light about which they start to (0:
    // they do not). yzw: the colour (linear) of the light baked into a
    // surface's vertices (their alpha above 1: a flame's glow on the stone
    // round it), laid on the paint like any light (zero: none is).
    ink: vec4<f32>,
    // How far the dark frame nearest the eye (`tint.w`) reaches: darkest
    // nearer than x, gone from y on. Each place that frames its view has
    // its own: in the haunted halls the walls of the cell you stand in and
    // half the next are its dark near plane. z: the haze laid in this many
    // steps (0: Bevy's own smooth haze), on surfaces that leave Bevy's off.
    // w: how much a slow wave of light rolling across the floors lifts
    // them at its crest (0: none, as everywhere but the dreams).
    reach: vec4<f32>,
    // A prop drawn as a card: x how much of the light on its card's own
    // face it keeps where its rounded sides turn from that light (0: none).
    // y: how much light an open sky (the haze's colour) lets fall on a
    // room open to it (0: none, as everywhere but the dreams); z: how high
    // its walls stand, so their tops take the most and their feet the
    // least. w: the mean of a dream room's paint (linear luma), whose
    // drawing then stays in its far haze (0: none, as everywhere else).
    fill: vec4<f32>,
    // --- sprite relief (begin): its row ----------------------------------
    // A creature's or a prop's card with a sheet of painted normals: x how
    // far that relief counts (0: it has none, as everything else; 1: as its
    // sheet draws it): where it leans to the room's lamps the card takes
    // its light a step or two up, where it leans from them it falls toward
    // the dark. y: the share of what the room's lamps throw that it keeps
    // whatever way its card faces (0: none). z: its rim (above 0: the
    // lamps beside it draw a line of their light down that side of its
    // outline, this bright). w: by how many halvings its face falls when
    // the lamps stand behind it (0: not at all). A thing of the room (y
    // above 0) also takes no more of any light than `CARD_OVER_FLOOR`
    // times what the floor at its foot takes; a figure, and what lies
    // flat on its stone, are left as they are.
    relief: vec4<f32>,
    // --- sprite relief (end) ---------------------------------------------
    // AIR. Darkness: the even fill (the place's ambient light) keeps x of
    // itself far from the eye and y near it; what any light throws keeps
    // all of its own. `z`: the level a pool of light holds (light over
    // paint); far is from `w` on (world units; 0: the fill is whole, as it
    // always was), near up to `DARK_NEAR` of that.
    dark: vec4<f32>,
    // AIR. x: how much of a flame's light the air between it and the eye
    // scatters (0: none); y: how many times thicker than the air the low
    // mist is, z: how high it lies. w: how far the stone darkens in its
    // creases (0: not at all).
    glow: vec4<f32>,
    // AIR. The dark's own hue: rgb the filter (its strongest channel 1,
    // so no channel of a texel ever rises under it) the deepest bands of
    // light are seen through, w how far (0: not at all). Fire stays warm;
    // what it does not reach is the place's own cool dark, and darker.
    cool: vec4<f32>,
    // AIR. Nothing lit by nothing (`DARK_BESIDE`): x how far what stands
    // beside the eye in the hand's light alone is held to the place's
    // dark (0: not at all). y, z, w: spare.
    beside: vec4<f32>,
}

// ---- AIR: darkness and air (`ZRPG_AIR`; begin) ----
// The dark is at its shallowest (`dark.y`) nearer the eye than this share
// of the distance it is deepest from (`dark.w`).
const DARK_NEAR: f32 = 0.3;
// With its fill taken back a stone keeps this much of the hue it had with
// it, at the value it has without: the place's cold fill is the colour of
// its dark (the navy under an arch), and what is left when the fill goes
// is not the brown tail of a far torch.
const DARK_KEEPS_HUE: f32 = 0.85;
// A wall darkens toward its foot over this height and toward its top over
// this one (world units; the walls stand `CREASE_TOP` high), and where its
// corners are baked dark (its vertices' shade) by this much more.
const CREASE_FOOT: f32 = 0.2;
const CREASE_HEAD: f32 = 0.28;
const CREASE_TOP: f32 = 1.0;
const CREASE_BAKED: f32 = 0.7;
// A crease is a want of the fill: of what a light throws into it, it takes
// only this share of what it takes of the fill, so a flame's pool runs
// whole up its wall to the ceiling and down to the flags.
const CREASE_LIT: f32 = 0.3;
// The dark's own hue (`cool`) is whole where the light (over paint) is
// under the first share of the level a pool holds (`dark.z`), and gone
// from the second on (the pool and its skirt are all the fire's), by the
// light's own halvings: band by band the stone goes from the fire's
// colour to the dark's.
const COOL_BAND: vec2<f32> = vec2<f32>(0.09, 0.7);
// The air's glow round a flame: the flame's own core is this wide (so the
// glow has no hot point), the glow thins with the distance a sight line
// passes it by (per world unit), and a flame nearer the eye than the
// first distance has none (whole from the second on): the torch in your
// own hand is no glow ahead of you, you stand in it, and a sconce at your
// shoulder does not fog the wall it hangs on (a near flame's glow covers
// a wide angle of the view).
const AIR_CORE: f32 = 0.12;
const AIR_THINS: f32 = 4.2;
const AIR_HELD: vec2<f32> = vec2<f32>(1.8, 3.4);
// A bright flame's glow is not as many times a dim one's as its light is:
// each glows as the mean of its own power and this one (light at a unit's
// distance, as exposed), so a brazier does not fog its room and a ghost
// light still stands in a halo. And the glow is laid in at least this many
// steps to a halving, dithered, where a place's own light is smooth: air
// in the picture's own pixels, never an airbrushed haze.
const AIR_EVEN: f32 = 2.0;
const AIR_STEPS: f32 = 3.0;
// The faintest glow shown (linear): fainter, it is gone, never a veil over
// the dark (a dark room has no even wash: the air glows only close round
// a light that is there to scatter).
const AIR_FAINT: f32 = 0.011;
// The glow lies on the stone behind it as light does, over its paint:
// this share of it follows the paint (against a mid stone, within these
// bounds), so the joints and the courses of a lit wall far off still draw
// it through the glow, and it is never a flat plate of the flame's colour.
const AIR_OVER_PAINT: f32 = 0.85;
const AIR_PAINT: vec2<f32> = vec2<f32>(0.12, 1.0);
// The glow stands against what is behind its flame: a sight line that
// ends this far short of the flame carries none of it (whole from this
// far past it). The stone before a lamp is lit by the lamp itself; a glow
// laid on it as well was a pale wedge down the floor and the ceiling.
const AIR_PAST: f32 = 0.3;
// How far the colours distance drains turn to the place's own shade.
const AIR_DRAINS_TO_SHADE: f32 = 0.6;
// Nothing is lit by nothing: what stands right beside the eye (the dark
// frame's reach, `reach`: a pier you pass, the wall at your shoulder), and
// what stands at the edges of the view a little further off (the wall of
// the cell you stand in, at the side of the picture: whole where a sight
// line leaves the way you look by more than the first of `DARK_ASIDE`,
// the cosine between them, none within the second; as near as the first
// of `DARK_ASIDE_REACH`, gone from the second), takes no more of the torch
// in your own hand (light over paint) than `DARK_BESIDE_MOST` of the level
// a pool holds in the place (`dark.z`), however much of it falls there a
// hand's breadth away, and is seen through the dark's own hue by
// `DARK_BESIDE` of the hand's part of its light: no lamp in the picture
// lights it, so it is the place's dark, never a pale or an orange plate at
// the edge of the view. A lamp that stands outside the picture counts as
// the hand does: its flame is not seen, and what it throws on the edge of
// the view is lit by nothing. What a lamp in the picture throws there
// keeps all of its own, and so does the fill. (Which part that is: the
// stone relief's walk over the lights, `stone_hand`; without it, all.)
const DARK_BESIDE: f32 = 0.9;
const DARK_ASIDE: vec2<f32> = vec2<f32>(0.8, 0.9);
const DARK_ASIDE_REACH: vec2<f32> = vec2<f32>(1.1, 1.9);
const DARK_BESIDE_MOST: f32 = 0.2;
// ---- AIR (end) ----

// --- stone relief (begin): its measures (`ZRPG_NORMALS`) -----------------
// A stage's stone wears the height of its painting (`stage_normals.rs`: one
// channel, a joint's bed 0.4 under its face). Stone that falls away toward
// the light within the first of these (pixels of the picture, along the
// stone's own face) is a lip that catches it; stone that falls away from
// the light within the second is turned from it, in shade.
const STONE_REACH: vec2<f32> = vec2<f32>(2.0, 2.6);
// Neither is cut deeper into the stone than this (world units; a cell is
// 1): far off, or on a floor seen aslant, a lip is under its pixels' reach,
// and where it would be under the first of `STONE_SEEN` pixels deep there
// is none (whole from the second): no hairlines, no stripes on a far floor.
// (A floor's joints across the view keep theirs for two cells from the
// eye; at 0.03 they were gone at one and a half.)
const STONE_DEEP: f32 = 0.05;
const STONE_SEEN: vec2<f32> = vec2<f32>(0.7, 1.2);
// How far the stone must fall (of the height's whole range) before it
// shows at all, and from where it shows whole: a joint and a deep cut are
// whole, a crack a part, a pit and a block's shoulder nothing.
const STONE_DROP: vec2<f32> = vec2<f32>(0.05, 0.2);
// The step a lip turned to the light rises by and one turned from it falls
// by, in halvings of the light (a place that lays its light in two steps
// to a halving: one step up, two down).
const STONE_CAUGHT: f32 = 0.55;
const STONE_SHADED: f32 = 1.0;
// The lower the light, the deeper the shade: under a light that rakes the
// stone by no more than the first (as `STONE_RAKES` counts it) a shade
// falls by the third of these of `STONE_SHADED`, by all of it from the
// second on: a floor's joints under a torch's pool, a wall beside its own
// sconce.
const STONE_LOW: vec3<f32> = vec3<f32>(0.6, 0.95, 0.7);
// A lip rises no higher than this much light (over paint, as the steps
// count it): beside a flame, where the stone is at the top of what the
// picture holds, its joints are drawn by their shade alone and the lit
// side is held where its paint still shows.
const STONE_TOP: f32 = 2.4;
// No relief shows where no flame reaches the stone (the light of all of
// them at this spot, as exposed): none below the first, whole from the
// second.
const STONE_LIT: vec2<f32> = vec2<f32>(0.015, 0.1);
// Nor under a light that stands straight before the stone: the light must
// rake it (the sine of how far the flames' own way leans off the stone's
// face): none below the first, whole from the second.
const STONE_RAKES: vec2<f32> = vec2<f32>(0.2, 0.5);
// Nor far off: whole up to the first distance from the eye, gone from the
// second.
const STONE_FAR: vec2<f32> = vec2<f32>(3.5, 6.0);
// A light nearer the eye than this is the torch in your own hand (its
// hooded flame and its spill), and a lamp whose flame stands outside the
// picture (further off the middle of the view than the first of
// `STONE_IN_VIEW`, of the view's own half-width and half-height; wholly in
// it within the second) is no more seen than the hand's: the share of the
// light here that comes from neither a flame in the picture is kept
// (`stone_hand`) for the dark (`DARK_BESIDE`).
const STONE_HAND: f32 = 0.7;
const STONE_IN_VIEW: vec2<f32> = vec2<f32>(1.15, 0.95);
// --- stone relief (end) ---------------------------------------------------
// ---- FLAME: the fire drives its light (`ZRPG_FLAME`; begin) ----
// A living fire tells the stone how much it throws just now: its light's
// radius (which the engine reads only for the width of a highlight) is
// FLAME_TOLD.x when it throws what was planned and FLAME_TOLD.y more for
// each whole time over (`lighting::flicker`), and so over FLAME_TELLS;
// every other light keeps a radius under that and tells nothing. The light
// baked into the stone round a flame (a vertex's alpha above 1) follows the
// fires that reach it, each by how near it is (1 / (d^2 + FLAME_NEAR),
// fading out with the light's own reach, so nothing jumps where a light
// leaves a cluster), against FLAME_STILL of no fire at all: by a flame the
// baked glow swells and sinks with it, far from any it holds still. With
// the old flicker (`ZRPG_FLAME=0`) no light tells anything: exactly 1.
const FLAME_TOLD: vec2<f32> = vec2<f32>(0.056, 0.004);
const FLAME_TELLS: f32 = 0.0515;
const FLAME_NEAR: f32 = 0.08;
const FLAME_STILL: f32 = 0.15;

#ifndef PREPASS_PIPELINE
fn flame_breath(frag: vec2<f32>, world: vec4<f32>) -> f32 {
    let view_z = dot(vec4<f32>(
        view.view_from_world[0].z,
        view.view_from_world[1].z,
        view.view_from_world[2].z,
        view.view_from_world[3].z,
    ), world);
    let cluster = clustering::view_fragment_cluster_index(frag, view_z, false);
    let lit_by = clustering::unpack_clusterable_object_index_ranges(cluster);
    var told = FLAME_STILL;
    var heard = FLAME_STILL;
    for (var i: u32 = lit_by.first_point_light_index_offset;
            i < lit_by.first_reflection_probe_index_offset;
            i = i + 1u) {
        let id = clustering::get_clusterable_object_id(i);
        let light = clustered_lights.data[id].position_radius;
        if (light.w > FLAME_TELLS) {
            let off = world.xyz - light.xyz;
            let d2 = dot(off, off);
            let r2 = d2 * clustered_lights.data[id].color_inverse_square_range.w;
            let reach = clamp(1.0 - r2 * r2, 0.0, 1.0);
            let w = reach * reach / (d2 + FLAME_NEAR);
            told = told + w * (1.0 + (light.w - FLAME_TOLD.x) / FLAME_TOLD.y);
            heard = heard + w;
        }
    }
    return told / heard;
}
#endif
// ---- FLAME (end) ----
// ---- SHADOWS: cast shadows in the light's own steps (`ZRPG_SHADOWS`; begin) ----
// A cast shadow is a shape, not a gradient: a pixel is in a lamp's shadow
// or out of it (where the map's own soft edge passes a half), and in it
// the stone drops by whole steps of the light, never by more than this
// many (where a place's light is not stepped, never below `SHADOW_FLOOR`
// of its light). A whole step down is the same stone with the same grain
// of dither, a tone lower: one tone and one edge, no holes, and never
// black.
const SHADOW_BANDS: f32 = 5.0;
const SHADOW_FLOOR: f32 = 0.5;
// A shadow is a shape before it is a measure: where the lamp gives only a
// part of the light, its shadow still drops as this power of what is left
// (1: only what the lamp gave, a smudge where other lights fill it), down
// to the floor above, so its outline reads wherever the lamp reaches. The
// lamp's part is measured on the surface's own face, lamp against every
// light in reach, so it is even across a wall whatever is painted on it.
const SHADOW_DEEPENS: f32 = 6.0;
// The edge of that shape: this much of the map's soft edge either side of
// its half is laid in the picture's dither (a row of pixels, no more).
const SHADOW_EDGE: f32 = 0.12;
// Where a shadow runs out (the lamp gives next to nothing there), its
// first step comes on through the picture's dither: none below `x` of a
// step, whole from `x + y`. Past the first, steps meet in a clean line.
const SHADOW_FAINT: vec2<f32> = vec2<f32>(0.3, 0.5);
// How much of a shadow's drop the split tone follows: a shadow on warm
// stone stays that stone's colour, a little toward the place's shade.
const SHADOW_COOLS: f32 = 0.3;
// No shadow is drawn on a ceiling (a face turned down further than this):
// what reached it was a torn stain, never a shape.
const SHADOW_OVERHEAD: f32 = -0.5;
// ---- SHADOWS (end) ----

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
    var push = d / max(r, 0.001) * ring * force * 0.04;
    // Out to the sides and down, never up: a blow does not lift the top of
    // a head toward the ceiling (`enemies.rs` fits creatures under it).
    push.y = max(push.y, 0.0);
    let shudder = sin(uv.y * 48.0 + age * 95.0) * force * 0.012;
    // Stay inside this frame of the sheet.
    let bent = clamp(uv - push + vec2<f32>(shudder, 0.0), vec2<f32>(0.004), vec2<f32>(0.996));
    // Only the spreading ring catches the light, not the point it starts.
    return vec3<f32>(bent, ring * force * smoothstep(0.03, 0.15, radius));
}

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

// A tell's emission on paint this light (linear) is as given; lighter
// paint flares more (up to `OWN_MOST` times), darker less, down to nothing
// on black.
const OWN_MID: f32 = 0.3;
const OWN_MOST: f32 = 2.5;
// The rim round a winding creature's outline: its colour at full strength,
// and how many of the picture's own pixels wide it is.
const RIM_GLOW: vec3<f32> = vec3<f32>(1.5, 0.52, 0.07);
const RIM_PX: f32 = 1.5;

@group(#{MATERIAL_BIND_GROUP}) @binding(100) var<uniform> grade: DepthGrade;

// Far off in a dream room's stepped haze (`fill.w`): from this band on
// the mist lies thicker at a wall's foot than at its top, by `FAR_MIST`
// bands either way, and the stone keeps its drawing, `FAR_DRAWN` of it
// (as a power) where the haze begins, less with every band.
const FAR_BAND: f32 = 2.0;
const FAR_MIST: f32 = 1.5;
const FAR_DRAWN: f32 = 2.5;

#ifndef PREPASS_PIPELINE
#ifndef BINDLESS
// How opaque the picture is at `uv` (the quad's own), kept inside this
// frame of a sheet.
fn paint_at(uv: vec2<f32>) -> f32 {
    let at = clamp(uv, vec2<f32>(0.004), vec2<f32>(0.996));
    return textureSampleLevel(
        pbr_bindings::base_color_texture,
        pbr_bindings::base_color_sampler,
        (pbr_bindings::material.uv_transform * vec3<f32>(at, 1.0)).xy,
        0.0,
    ).a;
}
#endif

// Whether `uv` is on the rim of the picture's paint: clear within `RIM_PX`
// of its pixels on any side, or within a pixel of the screen (`screen` is
// how far `uv` moves across one), so the rim holds together far off.
fn on_rim(uv: vec2<f32>, screen: vec2<f32>) -> f32 {
#ifdef BINDLESS
    return 0.0;
#else
    let to_sheet = pbr_bindings::material.uv_transform;
    let frame = vec2<f32>(length(to_sheet[0].xy), length(to_sheet[1].xy));
    let size = vec2<f32>(textureDimensions(pbr_bindings::base_color_texture));
    let reach = max(RIM_PX / max(size * frame, vec2<f32>(1.0)), screen);
    let across = vec2<f32>(reach.x, 0.0);
    let up = vec2<f32>(0.0, reach.y);
    let least = min(
        min(paint_at(uv + across), paint_at(uv - across)),
        min(paint_at(uv + up), paint_at(uv - up)),
    );
    return 1.0 - step(0.5, least);
#endif
}

// --- sprite relief (begin): a card in the room's light --------------------
// A card's painted relief does not bend the light (in a light laid in
// steps a bent normal breaks into single texels where two steps meet). The
// card is lit on its own smooth face; where its relief leans to the room's
// lamps it takes its light this many halvings up, where it leans from them
// this many down (all of either from a lean of `CARD_LEANS` on), and the
// lamps count from this much light on, as they do for the stone's edges.
const CARD_CAUGHT: f32 = 0.8;
const CARD_SHADED: f32 = 1.4;
const CARD_LEANS: f32 = 0.45;
const CARD_LIT: vec2<f32> = vec2<f32>(0.015, 0.1);
// A light nearer the eye than this is the torch in your own hand: it
// stands before every card, and says where the room's light comes from
// only by this share of what it gives (a figure is shaded by the room).
const CARD_HAND: f32 = 0.7;
const CARD_HAND_COUNTS: f32 = 0.25;
// A thing of the room (`relief.y`) is turned to the eye, and so to every
// lamp behind you, which the stone you see ahead takes aslant or not at
// all: a pale bier at your knee stood two bands over its own floor. Of
// each light it takes no more than the first of these times what the
// floor at its foot takes of it (the floor is at 0), though never under
// the second share of what falls on its own face (it stands up, and a
// wall behind it takes your torch full on), on its face and in what it
// keeps whatever way it faces alike: one measure over the whole piece, so
// its own drawing stays. And it never loses more than this share of what
// it holds, whatever the measure says (a light the walk counts may be cut
// off by a shadow).
const CARD_OVER_FLOOR: vec2<f32> = vec2<f32>(1.4, 0.5);
const CARD_TAKEN_MOST: f32 = 0.85;
// What a thing of the room keeps of its lamps' light whatever way its card
// faces (`relief.y`: the stone round a flame holds far more of its glow
// than the flame's own light gives a card beside it) never lifts it above
// this share of the level a pool of light holds in the place (`dark.z`):
// it stands a band or two under the wall behind it, never over it.
const CARD_WRAP_MOST: f32 = 0.5;
// The rim the room's lamps draw down the side of a card's outline that is
// turned to them (its left or its right, whichever they stand toward: a
// run down the figure, never a scatter along its top): so many of the
// screen's own pixels deep nearer than the first distance (a cell is 1)
// and one pixel deep further off, fading from the second and gone from
// the third. It needs this share of the light to come from beside the card
// (none below the first, whole from the second; light from behind it
// counts for `CARD_RIM_BEHIND` of that, and with none at all from either
// side there is no rim), and it is never above this share of the level a
// pool of light holds in the place (`dark.z`), so it is never brighter
// than the lit wall behind the figure.
const CARD_RIM_DEEP: f32 = 2.0;
const CARD_RIM_FAR: vec3<f32> = vec3<f32>(2.5, 4.5, 6.0);
const CARD_RIM_BESIDE: vec2<f32> = vec2<f32>(0.15, 0.4);
const CARD_RIM_BEHIND: f32 = 0.5;
const CARD_RIM_SIDED: f32 = 0.04;
const CARD_RIM_MOST: f32 = 1.0;
// [form] A thing of the room shows its form in its lamps' light: what it keeps of
// it whatever way it faces is whole only on the forms that lean to the
// lamps; its flat faces hold it this many halvings lower where the light
// comes from beside or behind it (none where it comes from before it, as
// the torch in your own hand does), and the forms that lean from the lamps
// this many more; though never under what the floor at its foot takes (it
// is never dimmer than its floor). And its hue leans this far to the hue
// of its lamps, at the same value and by their share of the light on it
// (the torch in your hand turns no hue): a bench by a torch is the
// torch's colour on wood, as its wall is that colour on stone, and not a
// brighter orange of its own. Both only as far as it stands in a lamp's
// pool (what its lamps throw on a face turned to them, over the level a
// pool holds in the place: none below the first share, whole from the
// second), so what stands in the dark is left exactly as it was.
const CARD_FORM: vec2<f32> = vec2<f32>(0.4, 1.0);
const CARD_HUE: f32 = 0.5;
const CARD_POOL: vec2<f32> = vec2<f32>(0.1, 0.5);

// How opaque the picture is at `uv` (the quad's own) as the screen shows it
// there: read at the level of the sheet a pixel of the screen covers
// (`level`), so the rim follows the outline that is drawn.
fn paint_seen(uv: vec2<f32>, level: f32) -> f32 {
#ifdef BINDLESS
    return 1.0;
#else
    return textureSampleLevel(
        pbr_bindings::base_color_texture,
        pbr_bindings::base_color_sampler,
        (pbr_bindings::material.uv_transform * vec3<f32>(uv, 1.0)).xy,
        level,
    ).a;
#endif
}
// --- sprite relief (end) ----------------------------------------------------
#endif

@fragment
fn fragment(
    in: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    // A blow bends the picture before it is sampled.
    var bent_in = in;
    var impact_glow = 0.0;
#ifndef PREPASS_PIPELINE
    // Which way the surface itself faces, from how it runs across the
    // screen (asked before any pixel is discarded): for a prop, its card.
    let face = normalize(cross(dpdx(in.world_position.xyz), dpdy(in.world_position.xyz)));
#endif
#ifdef VERTEX_UVS_A
    // How far the quad's UVs move across one pixel of the screen (asked
    // before any pixel is discarded).
    let screen = fwidth(in.uv);
    // --- stone relief: the same, each way apart, and how far the surface
    // itself runs across one pixel ---
    let stone_across = dpdx(in.uv);
    let stone_down = dpdy(in.uv);
#ifndef PREPASS_PIPELINE
    let stone_runs_x = dpdx(in.world_position.xyz);
    let stone_runs_y = dpdy(in.world_position.xyz);
#endif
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
    // --- sprite relief (begin): the painted normals of a card -------------
    // A creature or a prop is a painting on a card, with a sheet of normals
    // drawn from that painting (`relief.x`: how far they count). The card
    // is lit on its own smooth face (a creature's is turned out toward its
    // sides, a prop's by its mesh); what the sheet leans a texel by, off
    // that face, is kept (`relief_lean`) and laid on further down as steps
    // of the room's own light.
    var relief_lean = vec3<f32>(0.0);
#ifndef PREPASS_PIPELINE
#ifdef VERTEX_TANGENTS
#ifdef STANDARD_MATERIAL_NORMAL_MAP
    if (grade.relief.x > 0.0) {
        var card_n = normalize(in.world_normal);
        var painted_n = pbr_input.N;
        if (!is_front && (pbr_input.material.flags & STANDARD_MATERIAL_FLAGS_DOUBLE_SIDED_BIT) != 0u) {
            // From behind, a card shows its picture mirrored, and its
            // relief is the front's in that mirror: still out toward the
            // eye, still leaning the way the picture does. (The engine
            // turns the painted normal right round instead, and leaves the
            // card's own facing away.)
            card_n = reflect(card_n, face);
            painted_n = reflect(-painted_n, face);
            pbr_input.world_normal = card_n;
        }
        relief_lean = (painted_n - card_n) * grade.relief.x;
        pbr_input.N = card_n;
    }
#endif
#endif
#endif
    // --- sprite relief (end) ----------------------------------------------
    // --- stone relief (begin): the stone's lips and shades (`ZRPG_NORMALS`) -
    // A stage's stone wears the height of its painting where the engine
    // looks for a normal map (`stage_normals.rs`, `level.rs` `kit_skin`).
    // The light here is laid in steps, and a normal turned a little never
    // crosses a step on a face and breaks into single texels where two
    // steps meet; so nothing bends the light: the stone is lit flat,
    // exactly as it is without its map, and its relief is drawn as a
    // painter draws it on every block, a lit lip on the side toward the
    // light and a shade on the side away, each a whole step of the light
    // and a couple of pixels deep, but turning with the light as you
    // walk. The height is read a pixel and two toward the flames that
    // light this spot and a pixel and two away from them, along the
    // stone's own face: where it falls away toward the light this texel
    // is a lip that catches it, where it falls away from the light it is
    // turned from it (`stone_turn`, -1 to 1; laid on after the light's own
    // steps, below). The flames are the place's own lights (the torch in
    // your hand, its fixtures), each by what of its light reaches here:
    // the glow baked into the stone round a sconce comes from that same
    // flame, so its lips turn with it too. Only a stage's painted kit: its
    // surfaces have this map and no roughness map. The classic set has
    // all three maps and is lit by its normals as it always was, and a
    // card's sheet of normals is the sprite relief's (`relief.x`).
    var stone_turn = 0.0;
    // The share of the light thrown on this texel that no flame in the
    // picture throws (the torch's in your own hand, a lamp's outside the
    // view; 1 where nothing has told: all of it).
    var stone_hand = 1.0;
#ifndef PREPASS_PIPELINE
#ifdef VERTEX_UVS_A
#ifdef VERTEX_TANGENTS
#ifdef STANDARD_MATERIAL_NORMAL_MAP
    if (grade.relief.x <= 0.0 && (pbr_input.material.flags & STANDARD_MATERIAL_FLAGS_METALLIC_ROUGHNESS_TEXTURE_BIT) == 0u) {
        let stone_flat = normalize(pbr_input.world_normal);
        pbr_input.N = stone_flat;
#ifndef BINDLESS
        let stone_near = 1.0 - smoothstep(STONE_FAR.x, STONE_FAR.y, distance(in.world_position.xyz, view.world_position.xyz));
        if (stone_near > 0.0) {
            let stone_z = dot(vec4<f32>(
                view.view_from_world[0].z,
                view.view_from_world[1].z,
                view.view_from_world[2].z,
                view.view_from_world[3].z,
            ), in.world_position);
            let stone_cluster = clustering::view_fragment_cluster_index(in.position.xy, stone_z, false);
            let stone_lit_by = clustering::unpack_clusterable_object_index_ranges(stone_cluster);
            // Which way the light comes from, and how much of it.
            var stone_from = vec3<f32>(0.0);
            var stone_falls = 0.0;
            var stone_held = vec2<f32>(0.0);
            for (var i: u32 = stone_lit_by.first_point_light_index_offset;
                    i < stone_lit_by.first_reflection_probe_index_offset;
                    i = i + 1u) {
                let id = clustering::get_clusterable_object_id(i);
                let colour = clustered_lights.data[id].color_inverse_square_range;
                let to_light = clustered_lights.data[id].position_radius.xyz - in.world_position.xyz;
                let apart2 = max(dot(to_light, to_light), 1e-4);
                let dir = to_light * inverseSqrt(apart2);
                let r2 = apart2 * colour.w;
                let reach = clamp(1.0 - r2 * r2, 0.0, 1.0);
                // Only a light before the stone's face lights it.
                let before = step(0.0, dot(stone_flat, dir));
                var falls = dot(colour.rgb, vec3<f32>(0.2126, 0.7152, 0.0722)) * reach * reach * before / apart2;
                if (i >= stone_lit_by.first_spot_light_index_offset) {
                    // A hooded light throws only within its hood.
                    let custom = clustered_lights.data[id].light_custom_data;
                    var hood = vec3<f32>(custom.x, 0.0, custom.y);
                    hood.y = sqrt(max(0.0, 1.0 - hood.x * hood.x - hood.z * hood.z));
                    if ((clustered_lights.data[id].flags & POINT_LIGHT_FLAGS_SPOT_LIGHT_Y_NEGATIVE) != 0u) {
                        hood.y = -hood.y;
                    }
                    let within = clamp(dot(-hood, dir) * custom.z + custom.w, 0.0, 1.0);
                    falls = falls * within * within;
                }
                stone_from = stone_from + dir * falls;
                stone_falls = stone_falls + falls;
                // On the face itself, and which of it is the hand's.
                let held = clustered_lights.data[id].position_radius.xyz - view.world_position.xyz;
                let flame = view.clip_from_world * vec4<f32>(clustered_lights.data[id].position_radius.xyz, 1.0);
                let off_middle = max(abs(flame.x), abs(flame.y)) / max(flame.w, 1e-4);
                let in_view = step(0.0, flame.w) * (1.0 - smoothstep(STONE_IN_VIEW.y, STONE_IN_VIEW.x, off_middle))
                    * (1.0 - step(dot(held, held), STONE_HAND * STONE_HAND));
                let on_face = falls * max(dot(stone_flat, dir), 0.0);
                stone_held = stone_held + vec2<f32>(on_face * (1.0 - in_view), on_face);
            }
            if (stone_held.y > 0.0) {
                stone_hand = stone_held.x / stone_held.y;
            }
            let stone_lit = smoothstep(STONE_LIT.x, STONE_LIT.y, stone_falls * view.exposure);
            if (stone_lit > 0.0) {
                // The way to the light along the stone's own face, and how
                // far the light rakes it.
                let to_light = stone_from / stone_falls;
                let along = to_light - stone_flat * dot(to_light, stone_flat);
                let rakes = length(along);
                // That way on the screen: the pixels a step of the stone
                // that way crosses (the surface runs `stone_runs_x` across
                // a pixel and `stone_runs_y` down one).
                let xx = dot(stone_runs_x, stone_runs_x);
                let yy = dot(stone_runs_y, stone_runs_y);
                let xy = dot(stone_runs_x, stone_runs_y);
                let ax = dot(stone_runs_x, along);
                let ay = dot(stone_runs_y, along);
                let px = vec2<f32>(yy * ax - xy * ay, xx * ay - xy * ax) / max(xx * yy - xy * xy, 1e-12);
                let px_long = max(length(px), 1e-6);
                // A lip is `STONE_REACH` pixels deep and never deeper in
                // the stone than `STONE_DEEP`.
                let deep = min(1.0, STONE_DEEP * px_long / max(rakes, 1e-4) / STONE_REACH.x);
                let shown = smoothstep(STONE_SEEN.x, STONE_SEEN.y, deep * STONE_REACH.x)
                    * smoothstep(STONE_RAKES.x, STONE_RAKES.y, rakes)
                    * stone_lit * stone_near;
                if (shown > 0.0) {
                    let sheet = pbr_bindings::material.uv_transform;
                    let at = (sheet * vec3<f32>(bent_in.uv, 1.0)).xy;
                    let across = (sheet * vec3<f32>(stone_across, 0.0)).xy;
                    let down = (sheet * vec3<f32>(stone_down, 0.0)).xy;
                    // One pixel toward the light, on the map.
                    let one = (across * px.x + down * px.y) * (deep / px_long);
                    let toward = min(
                        textureSampleGrad(pbr_bindings::normal_map_texture, pbr_bindings::normal_map_sampler, at + one * (0.5 * STONE_REACH.x), across, down).r,
                        textureSampleGrad(pbr_bindings::normal_map_texture, pbr_bindings::normal_map_sampler, at + one * STONE_REACH.x, across, down).r,
                    );
                    let away = min(
                        textureSampleGrad(pbr_bindings::normal_map_texture, pbr_bindings::normal_map_sampler, at - one * (0.5 * STONE_REACH.y), across, down).r,
                        textureSampleGrad(pbr_bindings::normal_map_texture, pbr_bindings::normal_map_sampler, at - one * STONE_REACH.y, across, down).r,
                    );
                    let low = mix(STONE_LOW.z, 1.0, smoothstep(STONE_LOW.x, STONE_LOW.y, rakes));
                    stone_turn = shown * (smoothstep(STONE_DROP.x, STONE_DROP.y, away - toward)
                        - low * smoothstep(STONE_DROP.x, STONE_DROP.y, toward - away));
                }
            }
        }
#endif
    }
#endif
#endif
#endif
#endif
    // --- stone relief (end) -----------------------------------------------
#ifndef PREPASS_PIPELINE
    // A creature's tells glow in its own picture: the light they add takes
    // the paint's colour and value, so highlights flare, mid-tones warm and
    // outlines stay dark.
    var rim_glow = 0.0;
    if (grade.air.w > 0.0) {
        pbr_input.material.emissive = vec4<f32>(
            pbr_input.material.emissive.rgb * mix(vec3<f32>(1.0), min(albedo / OWN_MID, vec3<f32>(OWN_MOST)), grade.air.w),
            pbr_input.material.emissive.a,
        );
    }
#ifdef VERTEX_UVS_A
    if (grade.air.z > 0.0) {
        rim_glow = on_rim(bent_in.uv, screen) * grade.air.z;
    }
#endif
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
        // ---- SHADOWS: the shape of each cast shadow (`ZRPG_SHADOWS`; begin) ----
        // The engine has already taken each casting lamp's light off by its
        // map's soft edge (a blur one texel of the map wide, which the
        // steps below would break into rings, holes and islands). Here
        // that light is given back (`lift`), and the pixels on the dark
        // side of the edge drop by whole steps of the light instead
        // (`shadow_keeps`, applied after the darkness below, so a shadow
        // is a drop from what the light shows and not a fall into the
        // dark). How many steps: by the lamp's part of all the light that
        // reaches this face (`on_face`: each light's plain fall on the
        // surface's own face, nothing of its paint or relief, so the
        // measure is even across the shape). One walk over the lights, one
        // look into a map for each lamp that casts; with no casting lamp
        // in reach nothing here changes anything.
        var shadow_keeps = 1.0;
        if ((pbr_input.flags & MESH_FLAGS_SHADOW_RECEIVER_BIT) != 0u) {
            let cast_view_z = dot(vec4<f32>(
                view.view_from_world[0].z,
                view.view_from_world[1].z,
                view.view_from_world[2].z,
                view.view_from_world[3].z,
            ), in.world_position);
            let cast_cluster = clustering::view_fragment_cluster_index(in.position.xy, cast_view_z, false);
            let cast_by = clustering::unpack_clusterable_object_index_ranges(cast_cluster);
            let dither = bayer4(in.position.xy);
            let edge = 0.5 + (dither - 0.5) * 2.0 * SHADOW_EDGE;
            let face = pbr_input.world_normal;
            var lift = vec3<f32>(0.0);
            var lit = 0.0;
            var taken = 0.0;
            for (var i: u32 = cast_by.first_point_light_index_offset;
                    i < cast_by.first_reflection_probe_index_offset;
                    i = i + 1u) {
                let id = clustering::get_clusterable_object_id(i);
                let lamp_flags = clustered_lights.data[id].flags;
                let colour = clustered_lights.data[id].color_inverse_square_range;
                let to_lamp = clustered_lights.data[id].position_radius.xyz - in.world_position.xyz;
                let hooded = i >= cast_by.first_spot_light_index_offset;
                // What the lamp gives this face.
                let d2 = max(dot(to_lamp, to_lamp), 1e-4);
                let far = d2 * colour.w;
                let reach = clamp(1.0 - far * far, 0.0, 1.0);
                var falls = reach * reach / d2;
                let lamp_way = to_lamp * inverseSqrt(d2);
                if (hooded) {
                    let custom = clustered_lights.data[id].light_custom_data;
                    var hood = vec3<f32>(custom.x, 0.0, custom.y);
                    hood.y = sqrt(max(0.0, 1.0 - hood.x * hood.x - hood.z * hood.z));
                    if ((lamp_flags & POINT_LIGHT_FLAGS_SPOT_LIGHT_Y_NEGATIVE) != 0u) {
                        hood.y = -hood.y;
                    }
                    let within = clamp(dot(-hood, lamp_way) * custom.z + custom.w, 0.0, 1.0);
                    falls = falls * within * within;
                }
                let on_face = dot(colour.rgb, weights) * falls * clamp(dot(face, lamp_way), 0.0, 1.0);
                lit = lit + on_face;
                if ((lamp_flags & POINT_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) == 0u) {
                    continue;
                }
                var seen = 1.0;
                if (hooded) {
                    seen = cast::fetch_spot_shadow(
                        id,
                        pbr_input.world_position,
                        pbr_input.world_normal,
                        clustered_lights.data[id].shadow_map_near_z,
                        pbr_input.frag_coord.xy,
                    );
                } else {
                    seen = cast::fetch_point_shadow(id, pbr_input.world_position, pbr_input.world_normal, pbr_input.frag_coord.xy);
                }
                if (seen >= 1.0) {
                    continue;
                }
                // Back comes what the engine took, on this texel's painted
                // relief (what the engine lit).
                let gives = pbr_input.material.base_color.rgb * colour.rgb
                    * (falls * view.exposure * 0.31830987 * clamp(dot(pbr_input.N, lamp_way), 0.0, 1.0));
                lift = lift + gives * (1.0 - seen);
                // In its shadow: on the dark side of the edge, and not a
                // ceiling.
                if (seen < edge && face.y > SHADOW_OVERHEAD) {
                    taken = taken + on_face;
                }
            }
            out.color = vec4<f32>(out.color.rgb + lift, out.color.a);
            if (taken > 0.0) {
                let left = clamp(1.0 - taken / max(lit, 1e-6), 0.0, 1.0);
                // How far down, in halvings of the light.
                let down = -SHADOW_DEEPENS * log2(max(left, 1e-3));
                if (grade.light.x > 0.0) {
                    let steps = down * grade.light.x;
                    let begun = step(SHADOW_FAINT.x + dither * SHADOW_FAINT.y, steps);
                    shadow_keeps = exp2(-begun * clamp(floor(steps + 0.5), 1.0, SHADOW_BANDS) / grade.light.x);
                } else {
                    shadow_keeps = max(exp2(-down), SHADOW_FLOOR);
                }
            }
        }
        // ---- SHADOWS (end) ----
        // A prop's card is modelled round by its normals, turned 45
        // degrees out to either side: a light beside it lights one flank
        // and turns the other from it, and with nothing to fill it that
        // flank went black by a fire. It keeps `fill.x` of the light its lit
        // flank takes (the stone round it, bounced). Light straight ahead
        // lights both flanks alike and models them as before; the flanks
        // look no further round than the card's own normals do, so no light
        // reaches it that its normals could not.
        if (grade.fill.x > 0.0) {
            let n = select(-face, face, dot(face, pbr_input.V) >= 0.0);
            let across = normalize(cross(vec3<f32>(0.0, 1.0, 0.0), n));
            var flank = pbr_input;
            flank.material.emissive = vec4<f32>(0.0, 0.0, 0.0, pbr_input.material.emissive.a);
            flank.N = normalize(n - across);
            flank.world_normal = flank.N;
            let one = apply_pbr_lighting(flank).rgb;
            flank.N = normalize(n + across);
            flank.world_normal = flank.N;
            let other = apply_pbr_lighting(flank).rgb;
            out.color = vec4<f32>(max(out.color.rgb, max(one, other) * grade.fill.x), out.color.a);
        }
        // --- sprite relief (begin): a card in the room's light -----------
        // One walk over the place's lights that reach the texel (Bevy's
        // clustered lights), for all a card takes of the room: where their
        // light comes from as one (`card_from`), how much of it there is
        // (`card_all`; the torch in your own hand counts little in both,
        // `CARD_HAND_COUNTS`), and what of the room's lamps a thing
        // standing in the room takes on every side (`card_thrown`: all of
        // a lamp before it, half of one beside it, none of one behind it).
        // Then, on the light, so the steps below band it:
        // - its relief: a form that leans to the lamps rises, one that
        //   leans from them falls toward the place's dark (the torch in
        //   your hand stands before the card and turns nothing);
        // - a lamp behind it (`relief.w`): its face falls by so many
        //   halvings, a dark shape against the lit stone;
        // - a thing of the room (`relief.y`): it keeps that share of what
        //   the lamps throw whatever way its card faces, warm by a fire;
        // - its rim (`relief.z`): down the side of its outline turned to
        //   the lamps, in their colour, one run on the paint as drawn.
        // And before those, for a thing of the room, from the same walk:
        // what every light throws on the card's face over the measure of
        // the floor at its foot (`card_over`), which it gives up. What it
        // gives off itself (a flame painted on it) is set apart first and
        // laid back whole at the end: what glows is never dimmed.
#ifdef VERTEX_UVS_A
#ifdef VERTEX_TANGENTS
        if (grade.relief.x > 0.0) {
            let flat = select(-face, face, dot(face, pbr_input.V) >= 0.0);
            let card_z = dot(vec4<f32>(
                view.view_from_world[0].z,
                view.view_from_world[1].z,
                view.view_from_world[2].z,
                view.view_from_world[3].z,
            ), in.world_position);
            let card_cluster = clustering::view_fragment_cluster_index(in.position.xy, card_z, false);
            let card_lights = clustering::unpack_clusterable_object_index_ranges(card_cluster);
            var card_from = vec3<f32>(0.0);
            var card_all = vec3<f32>(0.0);
            var card_thrown = vec3<f32>(0.0);
            var card_over = vec3<f32>(0.0);
            // [form] What the same walk gathers for a prop: what its floor
            // takes, and its lamps' own light and hue.
            var card_floor = vec3<f32>(0.0);
            var card_lamps = vec3<f32>(0.0);
            for (var i: u32 = card_lights.first_point_light_index_offset;
                    i < card_lights.first_reflection_probe_index_offset;
                    i = i + 1u) {
                let id = clustering::get_clusterable_object_id(i);
                let colour = clustered_lights.data[id].color_inverse_square_range;
                let to_light = clustered_lights.data[id].position_radius.xyz - in.world_position.xyz;
                let d2 = max(dot(to_light, to_light), 1e-4);
                let r2 = d2 * colour.w;
                let reach = clamp(1.0 - r2 * r2, 0.0, 1.0);
                let from_eye = clustered_lights.data[id].position_radius.xyz - view.world_position.xyz;
                let in_hand = dot(from_eye, from_eye) < CARD_HAND * CARD_HAND;
                let dir = to_light * inverseSqrt(d2);
                let got = colour.rgb * (reach * reach / d2);
                let counted = got * select(1.0, CARD_HAND_COUNTS, in_hand);
                card_from = card_from + dir * dot(counted, weights);
                card_all = card_all + counted;
                // Within its hood, where the light has one (the hooded
                // lights follow the bare ones).
                var hood = 1.0;
                if (i >= card_lights.first_spot_light_index_offset) {
                    let custom = clustered_lights.data[id].light_custom_data;
                    var axis = vec3<f32>(custom.x, 0.0, custom.y);
                    axis.y = sqrt(max(0.0, 1.0 - axis.x * axis.x - axis.z * axis.z));
                    if ((clustered_lights.data[id].flags & POINT_LIGHT_FLAGS_SPOT_LIGHT_Y_NEGATIVE) != 0u) {
                        axis.y = -axis.y;
                    }
                    let within = clamp(dot(-axis, dir) * custom.z + custom.w, 0.0, 1.0);
                    hood = within * within;
                }
                // What it throws on the card's own face, and on the floor
                // at the card's foot (each for a light of 1).
                let on_face = hood * (reach * reach / d2) * clamp(dot(pbr_input.N, dir), 0.0, 1.0);
                let to_floor = vec3<f32>(to_light.x, clustered_lights.data[id].position_radius.y, to_light.z);
                let f2 = max(dot(to_floor, to_floor), 1e-4);
                let fr2 = f2 * colour.w;
                let floor_reach = clamp(1.0 - fr2 * fr2, 0.0, 1.0);
                let on_floor = hood * (floor_reach * floor_reach / f2) * max(to_floor.y, 0.0) * inverseSqrt(f2);
                card_over = card_over + colour.rgb
                    * (on_face - max(min(on_face, CARD_OVER_FLOOR.x * on_floor), CARD_OVER_FLOOR.y * on_face));
                let all_round = (reach * reach / d2) * (0.5 + 0.5 * dot(flat, dir));
                card_thrown = card_thrown + colour.rgb
                    * select(max(min(all_round, CARD_OVER_FLOOR.x * on_floor), CARD_OVER_FLOOR.y * all_round), 0.0, in_hand);
                // [form]
                card_floor = card_floor + colour.rgb * on_floor;
                card_lamps = card_lamps + got * select(hood, 0.0, in_hand);
            }
            let paint_rgb = pbr_input.material.base_color.rgb;
            var card_rgb = out.color.rgb;
            var card_own = vec3<f32>(0.0);
            if (grade.relief.y > 0.0) {
                // A thing of the room: its own light apart (as the engine
                // added it), and no light counts for more on it than the
                // measure of its floor.
                card_own = pbr_input.material.emissive.rgb
                    * (out.color.a * mix(1.0, view.exposure, pbr_input.material.emissive.a));
                card_rgb = max(card_rgb - card_own, vec3<f32>(0.0));
                card_rgb = card_rgb
                    - min(paint_rgb * card_over * (view.exposure * 0.31830987), card_rgb * CARD_TAKEN_MOST);
            }
            let card_falls = dot(card_all, weights);
            let card_lit = smoothstep(CARD_LIT.x, CARD_LIT.y, card_falls * view.exposure);
            if (card_lit > 0.0) {
                let lit_by = card_from / card_falls;
                let behind = max(-dot(lit_by, flat), 0.0);
                let beside = lit_by - flat * dot(lit_by, flat);
                let turn = clamp(dot(relief_lean, beside) / CARD_LEANS, -1.0, 1.0);
                let halvings = turn * select(CARD_SHADED, CARD_CAUGHT, turn > 0.0) - grade.relief.w * behind;
                card_rgb = card_rgb * exp2(halvings * card_lit);
                let pool = select(1.0, grade.dark.z, grade.dark.z > 0.0);
                let thrown = card_thrown * (view.exposure * grade.relief.y * 0.31830987);
                let wrapped = min(1.0, CARD_WRAP_MOST * pool / max(dot(thrown, weights), 1e-5));
                // [form] A thing of the room shows its form (`CARD_FORM`,
                // `CARD_HUE`); nothing else is changed by it.
                if (grade.relief.y > 0.0) {
                    let kept = paint_rgb * thrown * wrapped;
                    let whole = max(card_rgb, kept);
                    let lamps = dot(card_lamps, weights);
                    let in_pool = card_lit
                        * smoothstep(CARD_POOL.x, CARD_POOL.y, lamps * (view.exposure * 0.31830987) / pool);
                    let aslant = clamp(1.0 - dot(lit_by, flat) / max(length(lit_by), 1e-4), 0.0, 1.0);
                    let faces = exp2(-CARD_FORM.x * aslant * (1.0 - max(turn, 0.0)) * in_pool);
                    let leans = exp2(-CARD_FORM.y * max(-turn, 0.0) * in_pool);
                    let floored = min(whole, paint_rgb * card_floor * (view.exposure * 0.31830987));
                    card_rgb = max(max(card_rgb * faces, kept * (faces * leans)), floored);
                    let hand = max(card_falls - lamps, 0.0) / CARD_HAND_COUNTS;
                    let theirs = lamps / max(lamps + hand, 1e-6);
                    let value = dot(card_rgb, weights);
                    card_rgb = mix(card_rgb, card_lamps * (value / max(lamps, 1e-6)), CARD_HUE * in_pool * theirs);
                } else {
                    card_rgb = max(card_rgb, paint_rgb * thrown * wrapped);
                }
                // Which side the lamps stand toward, across the picture
                // (u runs along the card's tangent), and how much of their
                // light comes from there.
                let along = normalize(in.world_tangent.xyz - flat * dot(in.world_tangent.xyz, flat));
                let across = dot(beside, along);
                let sided = abs(across) + CARD_RIM_BEHIND * behind;
                let far_off = distance(in.world_position.xyz, view.world_position.xyz);
                let rim = grade.relief.z * card_lit
                    * smoothstep(CARD_RIM_BESIDE.x, CARD_RIM_BESIDE.y, sided)
                    * step(CARD_RIM_SIDED, abs(across))
                    * (1.0 - smoothstep(CARD_RIM_FAR.y, CARD_RIM_FAR.z, far_off));
                if (rim > 0.0) {
                    // So many pixels of the screen toward that side: paint
                    // as far in again (a wisp has no rim), clear as far
                    // out. On the paint as it is: an outline drawn dark
                    // stays dark under it.
                    let deep = select(1.0, CARD_RIM_DEEP, far_off < CARD_RIM_FAR.x);
                    let out_by = vec2<f32>(sign(across) * screen.x * deep, 0.0);
                    var level = 0.0;
#ifndef BINDLESS
                    let to_sheet = pbr_bindings::material.uv_transform;
                    let texels = screen * vec2<f32>(length(to_sheet[0].xy), length(to_sheet[1].xy))
                        * vec2<f32>(textureDimensions(pbr_bindings::base_color_texture));
                    level = log2(max(max(texels.x, texels.y), 1.0));
#endif
                    let on_edge = step(0.5, paint_seen(in.uv - out_by, level))
                        * (1.0 - step(0.5, paint_seen(in.uv + out_by, level)));
                    let caught = card_all * (sided * view.exposure * 0.31830987);
                    let held = min(1.0, CARD_RIM_MOST * pool / max(dot(caught, weights), 1e-5));
                    card_rgb = max(card_rgb, paint_rgb * caught * (held * rim * on_edge));
                }
            }
            out.color = vec4<f32>(card_rgb + card_own, out.color.a);
        }
#endif
#endif
        // --- sprite relief (end) -----------------------------------------
#ifdef VERTEX_COLORS
        // Light baked into the surface (`ink.yzw`): it falls on the paint as
        // any light does, so its joints stay dark, and it is stepped with
        // the rest below.
        var baked = max(in.color.a - 1.0, 0.0) * grade.ink.yzw;
        // ---- FLAME: the baked glow follows its own fire (`ZRPG_FLAME`; begin) ----
        if (in.color.a > 1.0) {
            baked = baked * flame_breath(in.position.xy, in.world_position);
        }
        // ---- FLAME (end) ----
        out.color = vec4<f32>(out.color.rgb + pbr_input.material.base_color.rgb * baked, out.color.a);
#endif
        // Under an open sky (`fill.y`), its light falls on the room: the
        // floor takes it as much as the walls round it leave open (the
        // dream's shade map, `dreamscape::shade_map`, read as the
        // material's occlusion), a wall more toward its top, its foot
        // little, so the walls sit into the floor in their own shade; what
        // stands free in the open (its sides read the map too, under 1)
        // takes some on every side; the underside of a course almost none.
        // A wall reads exactly 1 (no occlusion: the map's first texel).
        if (grade.fill.y > 0.0) {
            let up_facing = clamp(in.world_normal.y, 0.0, 1.0);
            let down_facing = clamp(-in.world_normal.y, 0.0, 1.0);
            let high = clamp(in.world_position.y / max(grade.fill.z, 1e-3), 0.0, 1.0);
            let open = pbr_input.diffuse_occlusion.x;
            let free = select(0.45 * smoothstep(0.5, 0.95, open), 0.0, open > 0.995);
            let side = max(high * high, free);
            let sky_falls = mix(side, 0.32 * open * open, up_facing) * (1.0 - 0.9 * down_facing);
            out.color = vec4<f32>(
                out.color.rgb + pbr_input.material.base_color.rgb * fog.base_color.rgb * grade.fill.y * sky_falls,
                out.color.a,
            );
        }
        // In the dreams, slow waves of light roll across the floors
        // (`reach.w`): long crests a few cells apart, some seconds a wave,
        // lifting what faces up as they pass; the steps below lay them in
        // bands like any light.
        if (grade.reach.w > 0.0) {
            let up_facing = smoothstep(0.5, 0.9, in.world_normal.y);
            let along = dot(in.world_position.xz, vec2<f32>(0.6, 0.8));
            let crest = pow(0.5 + 0.5 * sin(along * 1.1 - globals.time * 0.7), 6.0);
            let open = pbr_input.diffuse_occlusion.x;
            out.color = vec4<f32>(out.color.rgb * (1.0 + grade.reach.w * crest * up_facing * open), out.color.a);
        }
        // ---- AIR: darkness and creases (`ZRPG_AIR`; begin) ----
        // Light comes in pools and the rest is dark on purpose, and the
        // dark is made by taking back the even fill, never by dimming a
        // source. The fill is the place's ambient light, the one term
        // here that falls on every stone alike (Bevy's own, worked out
        // again as `apply_pbr_lighting` added it): it keeps `dark.y` of
        // itself near the eye and `dark.x` far from it. What a flame, a
        // ghost light, a vent, the moon or the torch in your hand throws,
        // and the light baked round a flame, keeps every bit of its own
        // however faint: each light stands in its own pool, in its own
        // colour, falling off as its distance has it, with the place's
        // dark between. Done on the light, before the steps and the split
        // tone below, so the dark is stepped and tinted like any light.
        // Nothing lit by nothing (`DARK_BESIDE`): how far this stone
        // stands beside the eye or at the edge of the view. Stone only
        // (no card).
        var air_beside = 0.0;
        if (grade.cool.w > 0.0 && grade.relief.x <= 0.0 && grade.fill.x <= 0.0) {
            let off = in.world_position.xyz - view.world_position.xyz;
            let apart = max(length(off), 1e-4);
            let ahead = -normalize(view.world_from_view[2].xyz);
            let aside = 1.0 - smoothstep(DARK_ASIDE.x, DARK_ASIDE.y, dot(off, ahead) / apart);
            air_beside = max(
                (1.0 - smoothstep(grade.reach.x, grade.reach.y, apart)) * step(1e-6, grade.reach.y),
                aside * (1.0 - smoothstep(DARK_ASIDE_REACH.x, DARK_ASIDE_REACH.y, apart)),
            ) * (1.0 - smoothstep(0.3, 0.7, in.world_normal.y)) * grade.beside.x;
        }
        if (grade.dark.w > 0.0) {
            let from_eye = distance(in.world_position.xyz, view.world_position.xyz);
            let far = smoothstep(DARK_NEAR * grade.dark.w, grade.dark.w, from_eye);
            let stone = pbr_input.material;
            let even = ambient_light(
                in.world_position,
                pbr_input.N,
                pbr_input.V,
                max(dot(pbr_input.N, pbr_input.V), 0.0001),
                calculate_diffuse_color(stone.base_color.rgb, stone.metallic, stone.specular_transmission, stone.diffuse_transmission),
                calculate_F0(stone.base_color.rgb, stone.metallic, stone.reflectance),
                stone.perceptual_roughness,
                pbr_input.diffuse_occlusion,
            ) * view.exposure;
            let fill = min(max(even, vec3<f32>(0.0)), max(out.color.rgb, vec3<f32>(0.0)));
            var thrown = out.color.rgb - fill;
            var kept = mix(grade.dark.y, grade.dark.x, far);
            // Creases (`glow.w`): the stone darkens where a wall meets the
            // floor and where it meets the ceiling (the level is a grid of
            // cells, its floor at 0 and its ceiling at `CREASE_TOP`), and
            // more where its corners are already baked dark, so a room has
            // weight before any shadow is cast in it. A crease is a want
            // of the fill; a light's own pool crosses it nearly whole
            // (`CREASE_LIT`).
            if (grade.glow.w > 0.0) {
                let upright = 1.0 - smoothstep(0.3, 0.7, abs(in.world_normal.y));
                let y = in.world_position.y;
                let foot = (1.0 - smoothstep(0.0, CREASE_FOOT, y)) * step(-0.02, y);
                let head = (1.0 - smoothstep(0.0, CREASE_HEAD, CREASE_TOP - y)) * step(y, CREASE_TOP + 0.02);
                var crease = upright * max(foot, head);
#ifdef VERTEX_COLORS
                crease = max(crease, CREASE_BAKED * (1.0 - clamp(dot(in.color.rgb, weights), 0.0, 1.0)));
#endif
                kept = kept * (1.0 - grade.glow.w * crease);
                thrown = thrown * (1.0 - CREASE_LIT * grade.glow.w * crease);
            }
            // What the torch in your own hand (or a lamp outside the
            // picture) throws on the stone beside you is held
            // (`DARK_BESIDE_MOST`); a lamp in the picture keeps its own.
            if (air_beside > 0.0) {
                let all = max(dot(thrown, weights), 1e-6);
                let hand = all * stone_hand;
                let most = DARK_BESIDE_MOST * max(grade.dark.z, 1e-3) * max(dot(stone.base_color.rgb, weights), 1e-3);
                let held = most * (1.0 - exp(-hand / most));
                thrown = thrown * mix(1.0, (all - hand + held) / all, air_beside);
            }
            let dimmed = thrown + fill * kept;
            let was = max(out.color.rgb, vec3<f32>(0.0));
            let hue = was * (dot(dimmed, weights) / max(dot(was, weights), 1e-5));
            out.color = vec4<f32>(mix(dimmed, hue, DARK_KEEPS_HUE), out.color.a);
        }
        // ---- AIR: darkness and creases (end) ----
        // ---- SHADOWS: the drop itself (`ZRPG_SHADOWS`) ----
        out.color = vec4<f32>(out.color.rgb * shadow_keeps, out.color.a);
        // ---- SHADOWS (end) ----
        // How lit this pixel is, against its own paint: albedo and baked
        // shading cancel out, so dark paint is never taken for shadow.
        let paint = max(dot(pbr_input.material.base_color.rgb, weights), 1e-3);
        var illum = dot(out.color.rgb, weights) / paint;
        if (grade.light.x > 0.0) {
            // The light in steps: each pixel takes the step below or the
            // step above, by its place in the dither, near where they meet.
            let e = log2(max(illum, 1e-4)) * grade.light.x;
            let f = fract(e);
            let half_w = max(grade.light.y * 0.5, 1e-3);
            let up = smoothstep(0.5 - half_w, 0.5 + half_w, f);
            let level = floor(e) + step(bayer4(in.position.xy), up);
            let stepped = exp2(level / grade.light.x);
            out.color = vec4<f32>(out.color.rgb * (stepped / max(illum, 1e-4)), out.color.a);
            illum = stepped;
        }
        // --- stone relief (begin): its lips and shades take their own step -
        // After the light's steps, so a lip is a clean shape a step above
        // its face and a shade one below, never a scatter of the dither.
        // Only the value moves: the lip and the shade keep the hue their
        // face has in this light (the split tone and the dark's own hue
        // below read the face's light, not theirs), so a step up is the
        // stone's own colour brighter and a step down its own darker. A
        // lip rises no higher than `STONE_TOP`.
        if (stone_turn > 0.0) {
            let risen = min(exp2(stone_turn * STONE_CAUGHT), max(STONE_TOP / max(illum, 1e-4), 1.0));
            out.color = vec4<f32>(out.color.rgb * risen, out.color.a);
        } else if (stone_turn < 0.0) {
            out.color = vec4<f32>(out.color.rgb * exp2(stone_turn * STONE_SHADED), out.color.a);
        }
        // --- stone relief (end) -------------------------------------------
        // SHADOWS: a cast shadow keeps most of its stone's tone
        // (`SHADOW_COOLS`; `shadow_keeps` of 1: exactly as before).
        let k = smoothstep(grade.surface.y, grade.surface.z, illum * pow(shadow_keeps, SHADOW_COOLS - 1.0));
        let shade = mix(vec3<f32>(1.0), grade.shade.rgb, grade.shade.w);
        let key = mix(vec3<f32>(1.0), grade.key.rgb, grade.key.w);
        out.color = vec4<f32>(out.color.rgb * mix(shade, key, k), out.color.a);
        // ---- AIR: the dark's own hue (`ZRPG_AIR`; begin) ----
        // Two temperatures: what a fire lights stays the fire's colour,
        // and band by band below its pool the stone is seen through the
        // place's own cool dark (`cool`): a filter, never a wash. Each
        // texel keeps its own paint's colour under it (navy stays navy, a
        // joint a joint) and loses the warm of it; no channel rises, so
        // the dark is cooler and deeper, never lifted to grey. Read from
        // the stepped light, so each band has one hue and the two meet
        // in the same dither.
        if (grade.cool.w > 0.0) {
            let pool = max(grade.dark.z, 1e-3);
            // What stands beside the eye in the hand's light alone is in
            // the dark's hue (`DARK_BESIDE`).
            let deep = max(
                1.0 - smoothstep(log2(COOL_BAND.x * pool), log2(COOL_BAND.y * pool), log2(max(illum, 1e-4))),
                DARK_BESIDE * air_beside * stone_hand,
            );
            out.color = vec4<f32>(out.color.rgb * mix(vec3<f32>(1.0), grade.cool.rgb, grade.cool.w * deep), out.color.a);
        }
        // ---- AIR: the dark's own hue (end) ----
    } else {
        out.color = pbr_input.material.base_color;
    }

    let d = distance(in.world_position.xyz, view.world_position.xyz);
    // The frame nearest the eye stays dark: walls, members and the ceiling,
    // never the floor you are about to step on.
    if (grade.tint.w < 1.0 || grade.light.w > 0.0) {
        let upward = smoothstep(0.3, 0.7, in.world_normal.y);
        let framing = (1.0 - upward) * (1.0 - smoothstep(grade.reach.x, grade.reach.y, d));
        let frame_luma = dot(out.color.rgb, weights);
        // How much of its light it keeps: `tint.w` of it, and however
        // much falls on it (the hand torch, a hand's breadth away) never
        // more than would show a mid-grey stone at `light.w`: it nears
        // that as the light grows. The limit is on the light, not on the
        // picture, so every joint and chip of the stone keeps its value
        // against the next.
        var keep = grade.tint.w;
        if (grade.light.w > 0.0) {
            let most = grade.light.w / OWN_MID;
            let kept = max(frame_luma / max(albedo_luma, 0.02) * grade.tint.w, 1e-5);
            keep = keep * most * (1.0 - exp(-kept / most)) / kept;
        }
        // What it keeps turns to the shade's hue (`light.z`): a frame in
        // the place's own dark, not the hand torch's brown.
        let cold = mix(out.color.rgb, vec3<f32>(frame_luma) * grade.shade.rgb, grade.light.z * framing);
        out.color = vec4<f32>(cold * pow(keep, framing), out.color.a);
    }
    let t = smoothstep(grade.params.x, grade.params.y, d);
    let luma = dot(out.color.rgb, weights);
    // Bright pixels resist the distance grade.
    let td = t * (1.0 - grade.surface.w * smoothstep(0.25, 0.9, luma));
    // AIR: in the dark, what distance drains turns to the place's own
    // shade, not to a tinted grey (`dark.w` of 0: as it always did).
    let drain_to = mix(grade.tint.rgb, grade.shade.rgb, AIR_DRAINS_TO_SHADE * step(1e-6, grade.dark.w));
    let drained = mix(out.color.rgb, vec3<f32>(luma) * drain_to, td * grade.params.z);
    out.color = vec4<f32>(drained * mix(1.0, grade.params.w, td), out.color.a);
    // The darks fall to black (`ink.x`): a surface keeps l / (l + x) of its
    // light l, so a joint in the cold fill goes to ink while the faces
    // either side of it keep theirs, and what is lit keeps nearly all.
    if (grade.ink.x > 0.0) {
        let l = max(dot(out.color.rgb, weights), 0.0);
        out.color = vec4<f32>(out.color.rgb * (l / (l + grade.ink.x)), out.color.a);
    }
    out.color = vec4<f32>(out.color.rgb + vec3<f32>(0.7, 0.85, 1.0) * 1.6 * dream_glow, out.color.a);
    // The shockwave catches the light a little as it passes: on a creature,
    // on its paint more than on its outlines.
    let caught = mix(1.0, clamp(albedo_luma / OWN_MID, 0.25, 1.5), grade.air.w);
    out.color = vec4<f32>(out.color.rgb + vec3<f32>(1.0, 0.9, 0.8) * 0.35 * impact_glow * caught, out.color.a);
    // The rim of a wind-up burns over everything.
    out.color = vec4<f32>(out.color.rgb + RIM_GLOW * rim_glow, out.color.a);
    // ---- AIR: the air carries light (`ZRPG_AIR`; begin) ----
    // The air between the eye and this surface scatters the light of every
    // flame that reaches it (`glow.x`): for a point light the light
    // scattered along a sight line has a closed form, the integral of
    // 1 / r^2 along the line from the eye to the surface,
    //   (atan((len - b) / h) + atan(b / h)) / h,
    // with h how far the line passes the light by and b how far along it
    // that is. So a flame stands in a soft glow that the stone behind it
    // and the things before it cut to their own shapes (the line ends at
    // this surface's own world position: depth without a depth texture),
    // and the low mist (`glow.y`, below `glow.z`), thicker than the air,
    // lies lit on the floor round it. Laid in the light's own steps and
    // dither; the faintest of it is gone, so it is never a veil over the
    // dark. Solid surfaces only: what is blended over them (mist cards,
    // glows) already shows theirs.
    let solid = pbr_input.material.flags & STANDARD_MATERIAL_FLAGS_ALPHA_MODE_RESERVED_BITS;
    if (grade.glow.x > 0.0 && (solid == STANDARD_MATERIAL_FLAGS_ALPHA_MODE_OPAQUE || solid == STANDARD_MATERIAL_FLAGS_ALPHA_MODE_MASK)) {
        let eye = view.world_position.xyz;
        let sight = in.world_position.xyz - eye;
        let len = max(length(sight), 1e-3);
        let dir = sight / len;
        let view_z = dot(vec4<f32>(
            view.view_from_world[0].z,
            view.view_from_world[1].z,
            view.view_from_world[2].z,
            view.view_from_world[3].z,
        ), in.world_position);
        let cluster = clustering::view_fragment_cluster_index(in.position.xy, view_z, false);
        let lit_by = clustering::unpack_clusterable_object_index_ranges(cluster);
        var scattered = vec3<f32>(0.0);
        // Point lights, then spot lights (a hanging lantern's flame glows
        // all round, whatever its hood lights).
        for (var i: u32 = lit_by.first_point_light_index_offset;
                i < lit_by.first_reflection_probe_index_offset;
                i = i + 1u) {
            let id = clustering::get_clusterable_object_id(i);
            let colour = clustered_lights.data[id].color_inverse_square_range;
            let to_light = clustered_lights.data[id].position_radius.xyz - eye;
            let apart = length(to_light);
            let ahead = smoothstep(AIR_HELD.x, AIR_HELD.y, apart);
            let b = dot(to_light, dir);
            let h = sqrt(max(apart * apart - b * b, 0.0) + AIR_CORE * AIR_CORE);
            let through = (atan((len - b) / h) + atan(b / h)) / h * exp(-AIR_THINS * h)
                * smoothstep(-AIR_PAST, AIR_PAST, len - b);
            // As far as the light itself reaches this surface, by its own
            // falloff: no glow stands against stone the flame does not
            // light, and none is cut off at a cluster's edge.
            let off = in.world_position.xyz - eye - to_light;
            let r2 = dot(off, off) * colour.w;
            let reach = clamp(1.0 - r2 * r2, 0.0, 1.0);
            // The low mist: where the sight line passes nearest the light.
            let nearest = eye.y + dir.y * clamp(b, 0.0, len);
            let low = 1.0 - smoothstep(0.0, max(grade.glow.z, 1e-3), nearest);
            let even = sqrt(AIR_EVEN / max(dot(colour.rgb, weights) * view.exposure, 1e-3));
            scattered = scattered + colour.rgb * (even * through * ahead * reach * reach * (1.0 + grade.glow.y * low));
        }
        scattered = scattered * (grade.glow.x * view.exposure);
        let glow = dot(scattered, weights);
        if (glow > AIR_FAINT) {
            let steps = max(grade.light.x, AIR_STEPS);
            let e = log2(glow) * steps;
            let up = smoothstep(0.25, 0.75, fract(e));
            var shown = exp2((floor(e) + step(bayer4(in.position.xy), up)) / steps);
            shown = shown * smoothstep(AIR_FAINT, 2.0 * AIR_FAINT, shown);
            let drawn = mix(1.0, clamp(albedo_luma / OWN_MID, AIR_PAINT.x, AIR_PAINT.y), AIR_OVER_PAINT);
            out.color = vec4<f32>(out.color.rgb + scattered * (shown / glow * drawn), out.color.a);
        }
    }
    // ---- AIR: the air carries light (end) ----
    // Mist lies ahead of you, never around you.
    if (grade.air.y > 0.0) {
        out.color = vec4<f32>(out.color.rgb, out.color.a * smoothstep(grade.air.x, grade.air.y, d));
    }

    // The haze in steps (`reach.z` of them), on a surface that leaves
    // Bevy's smooth haze off: the dream rooms'. It thickens between the
    // view's linear haze start and end in flat bands, a quarter of each
    // dithered into the next, so far walls fall back plane by plane into
    // the glow, as a painter lays distance, never an airbrushed ramp.
    if (grade.reach.z > 0.0 && (pbr_input.material.flags & STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT) == 0u) {
        var haze = clamp((d - fog.be.x) / max(fog.be.y - fog.be.x, 1e-3), 0.0, 1.0) * grade.reach.z;
        // A room's stone (`fill.w`: the mean of its paint) stands back in
        // the glow plane by plane, as distant buildings stand in a
        // luminous ground mist: from the third band on, the mist lies
        // thicker at a wall's foot and thinner at its top (`FAR_MIST`),
        // so a far wall's top stands a step or two out of the glow its
        // foot dissolves in; and the haze falls on the stone as light
        // does, over its paint, so its courses and joints still draw it,
        // fainter with every band, and only the last band is the glow
        // alone. A far wall seen through a doorway reads as a place
        // standing back in the air, never a pale card. Nearer than the
        // third band the haze is as it always was.
        var far = 0.0;
        if (grade.fill.w > 0.0) {
            far = clamp(2.0 * (haze - FAR_BAND), 0.0, 1.0);
            let low = clamp(1.0 - in.world_position.y / max(grade.fill.z, 1e-3), 0.0, 1.0);
            haze = clamp(haze + far * FAR_MIST * (2.0 * low - 1.0), 0.0, grade.reach.z);
        }
        let up = smoothstep(0.75, 1.0, fract(haze));
        let band = min(floor(haze) + step(bayer4(in.position.xy), up), grade.reach.z);
        let k = band / grade.reach.z;
        var hazed = mix(out.color.rgb, fog.base_color.rgb, k);
        if (far > 0.0) {
            let painted = max(dot(pbr_input.material.base_color.rgb, weights), 1e-3);
            let drawing = clamp(painted / grade.fill.w, 0.2, 3.0);
            let kept = mix(1.0, FAR_DRAWN, far) * (1.0 - k);
            hazed = mix(out.color.rgb / drawing, fog.base_color.rgb, k) * pow(drawing, kept);
        }
        out.color = vec4<f32>(hazed, out.color.a);
    }

    // Fog, alpha handling and in-shader tonemapping, as in the standard shader.
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);

    // A window onto the next area (`fill.w` below -1, `beyond.rs`): only
    // its depth, and the picture cleared where it lies (alpha 0) for the
    // next area, drawn by another eye, to show through; on as many of the
    // dither's pixels as it has revealed (the rest leave be what lies
    // behind it). Last of all, so every sample and derivative above is
    // taken in step across the quad, as for any other surface.
    if (grade.fill.w <= -1.0) {
        if (bayer4(in.position.xy) >= -1.0 - grade.fill.w) {
            discard;
        }
        out.color = vec4<f32>(0.0);
    }
#endif

    return out;
}
