// Frame warp (frame_warp.rs): the screen's part of the wider picture drawn, turned to the newest
// look direction. The arms and weapon, known by their share of the depth range, stay in place.

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

struct Warp {
    // A direction seen by the new camera, as the camera that drew the picture sees it.
    old_from_new: mat4x4<f32>,
    // xy: the drawn projection's scales. z: how much wider it is than the screen's.
    scale: vec4<f32>,
}

// nvf_assets first_person_depth.wesl's share; a test holds the copies together.
const FIRST_PERSON_DEPTH_SHARE: f32 = 0.015625;
// Looks taken for scenery beside the weapon.
const STEPS: i32 = 12;

@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var picture_sampler: sampler;
@group(0) @binding(2) var<uniform> warp: Warp;
@if(MULTISAMPLED) @group(0) @binding(3) var depth: texture_depth_multisampled_2d;
@if(!MULTISAMPLED) @group(0) @binding(3) var depth: texture_depth_2d;

fn first_person(uv: vec2<f32>) -> bool {
    let dims = vec2<i32>(textureDimensions(depth));
    let q = clamp(vec2<i32>(uv * vec2<f32>(dims)), vec2(0), dims - 1);
    return textureLoad(depth, q, 0) > 1.0 - FIRST_PERSON_DEPTH_SHARE;
}

fn look(uv: vec2<f32>) -> vec4<f32> {
    return textureSampleLevel(picture, picture_sampler, uv, 0.0);
}

// Catmull-Rom over 4 x 4 pixels in nine looks: sharper than blending four, which matters since
// every pixel is moved. Held to the four pixels round the place, so no bright or dark rims.
fn sharp(uv: vec2<f32>) -> vec4<f32> {
    let size = vec2<f32>(textureDimensions(picture));
    let at = uv * size;
    let mid = floor(at - 0.5) + 0.5;
    let f = at - mid;
    let w0 = f * (-0.5 + f * (1.0 - 0.5 * f));
    let w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
    let w2 = f * (0.5 + f * (2.0 - 1.5 * f));
    let w3 = f * f * (-0.5 + 0.5 * f);
    let w12 = w1 + w2;
    let a = (mid - 1.0) / size;
    let b = (mid + w2 / w12) / size;
    let c = (mid + 2.0) / size;
    var sum = look(vec2(a.x, a.y)) * w0.x * w0.y + look(vec2(b.x, a.y)) * w12.x * w0.y + look(vec2(c.x, a.y)) * w3.x * w0.y;
    sum += look(vec2(a.x, b.y)) * w0.x * w12.y + look(vec2(b.x, b.y)) * w12.x * w12.y + look(vec2(c.x, b.y)) * w3.x * w12.y;
    sum += look(vec2(a.x, c.y)) * w0.x * w3.y + look(vec2(b.x, c.y)) * w12.x * w3.y + look(vec2(c.x, c.y)) * w3.x * w3.y;
    let last = vec2<i32>(size) - 1;
    let p = vec2<i32>(mid);
    let p00 = textureLoad(picture, clamp(p, vec2(0), last), 0);
    let p10 = textureLoad(picture, clamp(p + vec2(1, 0), vec2(0), last), 0);
    let p01 = textureLoad(picture, clamp(p + vec2(0, 1), vec2(0), last), 0);
    let p11 = textureLoad(picture, clamp(p + vec2(1, 1), vec2(0), last), 0);
    return clamp(sum, min(min(p00, p10), min(p01, p11)), max(max(p00, p10), max(p01, p11)));
}

@fragment
fn composite(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let ndc = vec2(in.uv.x * 2.0 - 1.0, 1.0 - in.uv.y * 2.0);
    // This place without a turn: the screen's part of the wider picture.
    let still = (in.uv - 0.5) / warp.scale.z + 0.5;
    if first_person(still) {
        return sharp(still);
    }
    let v = (warp.old_from_new * vec4(ndc / (warp.scale.xy * warp.scale.z), -1.0, 0.0)).xyz;
    if v.z >= -1e-4 {
        return sharp(still);
    }
    let old = v.xy / -v.z * warp.scale.xy;
    let there = vec2(old.x * 0.5 + 0.5, 0.5 - old.y * 0.5);
    if !first_person(there) {
        return sharp(there);
    }
    // The weapon hid what belongs here: the nearest scenery on the way back. `still` itself is
    // scenery, so there always is some.
    for (var i = 1; i < STEPS; i++) {
        let at = mix(there, still, f32(i) / f32(STEPS));
        if !first_person(at) {
            return sharp(at);
        }
    }
    return sharp(still);
}
