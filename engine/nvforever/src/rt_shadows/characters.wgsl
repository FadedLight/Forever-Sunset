// The characters' shapes posed for the effects' structure (rt_shadows/characters.rs, slice S3)
// [design]: each triangle of a drawn shape written as three world positions, the vertices blended by
// the joints the drawn mesh is blended by (bevy_pbr skinning.wesl: the weighted sum of the joints'
// matrices), a rigid shape's by its one matrix. One dispatch a shape.

struct Shape {
    // In words of `vertices`: the shape's first vertex, a vertex's size, and where in one its position,
    // its joints (four u16) and its weights (four f32) lie.
    first_vertex: u32,
    stride: u32,
    position: u32,
    joints_at: u32,
    weights_at: u32,
    // In indices: the first. How wide they are: 0 none, 1 u16, 2 u32.
    first_index: u32,
    index_kind: u32,
    triangles: u32,
    // The shape's first matrix, and how many it has; 1 where `skinned` is 0.
    first_joint: u32,
    joint_count: u32,
    skinned: u32,
    // In triangles: where its own begin in `corners`.
    first_out: u32,
}

struct Rows {
    x: vec4<f32>,
    y: vec4<f32>,
    z: vec4<f32>,
}

@group(0) @binding(0) var<uniform> shape: Shape;
@group(0) @binding(1) var<storage, read> vertices: array<u32>;
@group(0) @binding(2) var<storage, read> indices: array<u32>;
@group(0) @binding(3) var<storage, read> joints: array<Rows>;
@group(0) @binding(4) var<storage, read_write> corners: array<f32>;

fn vertex_of(corner: u32) -> u32 {
    let i = shape.first_index + corner;
    if shape.index_kind == 1u {
        return (indices[i >> 1u] >> (16u * (i & 1u))) & 0xffffu;
    }
    if shape.index_kind == 2u {
        return indices[i];
    }
    return corner;
}

fn float_at(word: u32) -> f32 {
    return bitcast<f32>(vertices[word]);
}

fn joint(i: u32) -> Rows {
    return joints[shape.first_joint + min(i, shape.joint_count - 1u)];
}

fn posed(vertex: u32) -> vec3<f32> {
    let at = shape.first_vertex + vertex * shape.stride;
    let p = at + shape.position;
    let local = vec4<f32>(float_at(p), float_at(p + 1u), float_at(p + 2u), 1.0);
    if shape.skinned == 0u {
        let m = joint(0u);
        return vec3<f32>(dot(m.x, local), dot(m.y, local), dot(m.z, local));
    }
    var world = vec3<f32>(0.0);
    for (var k = 0u; k < 4u; k++) {
        let weight = float_at(at + shape.weights_at + k);
        if weight != 0.0 {
            let pair = vertices[at + shape.joints_at + (k >> 1u)];
            let m = joint((pair >> (16u * (k & 1u))) & 0xffffu);
            world += weight * vec3<f32>(dot(m.x, local), dot(m.y, local), dot(m.z, local));
        }
    }
    return world;
}

@compute @workgroup_size(64)
fn pose(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= shape.triangles {
        return;
    }
    for (var c = 0u; c < 3u; c++) {
        let world = posed(vertex_of(3u * id.x + c));
        let out = 9u * (shape.first_out + id.x) + 3u * c;
        corners[out] = world.x;
        corners[out + 1u] = world.y;
        corners[out + 2u] = world.z;
    }
}
