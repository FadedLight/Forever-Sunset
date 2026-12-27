// The motion check (motion_check.rs): what the upscaler is told about each render pixel's
// movement, held against the picture. `measure` runs before the upscaler, on the pictures it
// reads; `show` draws the answer over the finished frame.

struct Check {
    // xy: this frame's jitter, zw: the last frame's (render pixels, AMD's sign, as
    // fsr_reactive.wgsl `jitter`).
    jitter: vec4<f32>,
    // xy: the render rectangle in pixels, z: the near plane, w: 1 while the last frame's
    // picture is there to compare with.
    frame: vec4<f32>,
}

// `measure`: this frame's picture and Bevy's motion vectors (the render rectangle at the top
// left; current minus previous position in UV of the rectangle), the depth prepass, and the
// last frame's picture and depth as `measure` kept them.
@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var motion: texture_2d<f32>;
@group(0) @binding(2) var depth: texture_depth_2d;
@group(0) @binding(3) var last_picture: texture_2d<f32>;
@group(0) @binding(4) var last_distance: texture_2d<f32>;
@group(0) @binding(5) var linear_clamp: sampler;
@group(0) @binding(6) var<uniform> check: Check;

// nvf_assets first_person_depth.wesl's share, as in fsr_depth.wgsl; motion_check.rs
// `the_first_person_share_is_the_materials` fails if the copies differ.
const FIRST_PERSON_DEPTH_SHARE: f32 = 0.015625;
// Farther than anything drawn: the distance of a pixel with no depth.
const NOTHING: f32 = 1.0e9;
// How far outside its neighbours' colours the found colour may lie before it counts, and
// where it counts in full (display-like values, 0 to 1) [engineering choice].
const CLEAR: f32 = 0.06;
const FULL: f32 = 0.25;
// Under this many render pixels a frame the upscaler is told "it stands still".
const STILL: f32 = 0.02;

struct Measured {
    // rgb: the answer's colour, 0 where all is well; a: the picture in grey.
    @location(0) answer: vec4<f32>,
    // This frame's picture and distance, for the next frame.
    @location(1) picture: vec4<f32>,
    @location(2) distance: f32,
}

@vertex fn vertex(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

// Light squeezed to 0..1, so bright and dark parts are held to one measure.
fn squeezed(c: vec3<f32>) -> vec3<f32> {
    let v = max(c, vec3<f32>(0.0));
    return sqrt(v / (1.0 + max(v.r, max(v.g, v.b))));
}

fn distance_at(at: vec2<i32>) -> f32 {
    var z = textureLoad(depth, at, 0);
    if z > 1.0 - FIRST_PERSON_DEPTH_SHARE { z = 1.0 - (1.0 - z) / FIRST_PERSON_DEPTH_SHARE; }
    return select(NOTHING, check.frame.z / z, z > 0.0);
}

@fragment fn measure(@builtin(position) p: vec4<f32>) -> Measured {
    let at = vec2<i32>(p.xy);
    let last = vec2<i32>(check.frame.xy) - 1;
    let here = squeezed(textureLoad(picture, at, 0).rgb);
    var out: Measured;
    out.picture = vec4<f32>(here, 1.0);
    out.distance = distance_at(at);
    let grey = dot(here, vec3<f32>(0.2126, 0.7152, 0.0722));
    out.answer = vec4<f32>(0.0, 0.0, 0.0, grey);
    if check.frame.w < 0.5 { return out; }

    // Where the surface point this pixel shows was drawn last frame.
    let moved = textureLoad(motion, at, 0).xy * check.frame.xy;
    let from_px = p.xy - check.jitter.xy - moved + check.jitter.zw;
    if any(from_px < vec2<f32>(0.5)) || any(from_px > check.frame.xy - 0.5) {
        // It was off the screen: nothing to compare.
        return out;
    }
    let found = textureSampleLevel(last_picture, linear_clamp, from_px / check.frame.xy, 0.0).rgb;
    var lo = here;
    var hi = here;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let c = squeezed(textureLoad(picture, clamp(at + vec2<i32>(x, y), vec2<i32>(0), last), 0).rgb);
            lo = min(lo, c);
            hi = max(hi, c);
        }
    }
    let outside = max(max(lo - found, found - hi), vec3<f32>(0.0));
    let wrong = smoothstep(CLEAR, FULL, max(outside.r, max(outside.g, outside.b)));
    if wrong <= 0.0 { return out; }

    // Was the same thing drawn there? The nearest match in distance among the texels around it.
    var gap = NOTHING;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let then = textureLoad(last_distance, clamp(vec2<i32>(from_px) + vec2<i32>(x, y), vec2<i32>(0), last), 0).r;
            gap = min(gap, abs(then - out.distance));
        }
    }
    var colour = vec3<f32>(1.0, 0.1, 0.05);
    if gap > max(0.1 * out.distance, 20.0) {
        // Hidden behind something last frame: no upscaler can know it, so this is no fault.
        colour = vec3<f32>(0.05, 0.25, 1.0);
    } else if length(moved) < STILL {
        // Said to stand still, yet the picture changed.
        colour = vec3<f32>(1.0, 0.85, 0.0);
    }
    out.answer = vec4<f32>(colour * wrong, grey);
    return out;
}

// `show`: the answer over the whole screen.
@group(0) @binding(7) var answer: texture_2d<f32>;

@fragment fn show(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let size = vec2<f32>(textureDimensions(answer));
    let a = textureLoad(answer, min(vec2<i32>(p.xy / shown.xy * size), vec2<i32>(size) - 1), 0);
    let strength = max(a.r, max(a.g, a.b));
    return vec4<f32>(mix(vec3<f32>(a.a * a.a * 0.4), a.rgb / max(strength, 1.0e-3), strength), 1.0);
}

// xy: the finished frame's size in pixels.
@group(0) @binding(8) var<uniform> shown: vec4<f32>;
