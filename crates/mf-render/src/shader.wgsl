struct Uniforms {
    view_proj: mat4x4<f32>,
    // xyz: direction towards the light in world axes, w: intensity.
    light0: vec4<f32>,
    light1: vec4<f32>,
    // xyz: viewing direction, w: 1 for parallel projection.
    forward: vec4<f32>,
    // x: ambient, y: selection tint, z: highlight tint, w: edge depth bias.
    params: vec4<f32>,
    selection: vec4<f32>,
    highlight: vec4<f32>,
    edge: vec4<f32>,
    background_top: vec4<f32>,
    background_bottom: vec4<f32>,
    // x: parallel view height.
    extra: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: Uniforms;

const SELECTED: u32 = 1u;
const HIGHLIGHTED: u32 = 2u;

struct Instance {
    // Rows of the camera-relative affine model matrix.
    @location(2) row0: vec4<f32>,
    @location(3) row1: vec4<f32>,
    @location(4) row2: vec4<f32>,
    @location(5) color: vec4<f32>,
    // x: pick id, y: flags.
    @location(6) ids: vec2<u32>,
};

fn place(i: Instance, p: vec3<f32>) -> vec3<f32> {
    let h = vec4<f32>(p, 1.0);
    return vec3<f32>(dot(i.row0, h), dot(i.row1, h), dot(i.row2, h));
}

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    let low = c / 12.92;
    let high = pow((c + 0.055) / 1.055, vec3<f32>(2.4));
    return select(high, low, c <= vec3<f32>(0.04045));
}

struct FaceOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) position: vec3<f32>,
    @location(2) color: vec3<f32>,
    @location(3) @interpolate(flat) flags: u32,
    @location(4) @interpolate(flat) pick_id: u32,
};

@vertex
fn vs_face(@location(0) position: vec3<f32>, @location(1) normal: vec3<f32>, i: Instance) -> FaceOut {
    // Cofactor matrix: correct normals under non-uniform scale and mirroring.
    let c0 = cross(i.row1.xyz, i.row2.xyz);
    let c1 = cross(i.row2.xyz, i.row0.xyz);
    let c2 = cross(i.row0.xyz, i.row1.xyz);
    let handed = select(1.0, -1.0, dot(i.row0.xyz, c0) < 0.0);
    var out: FaceOut;
    out.position = place(i, position);
    out.clip = u.view_proj * vec4<f32>(out.position, 1.0);
    out.normal = handed * vec3<f32>(dot(c0, normal), dot(c1, normal), dot(c2, normal));
    out.color = to_linear(i.color.rgb);
    out.flags = i.ids.y;
    out.pick_id = i.ids.x;
    return out;
}

@fragment
fn fs_face(in: FaceOut) -> @location(0) vec4<f32> {
    var n = normalize(in.normal);
    let towards_eye = select(-normalize(in.position), -u.forward.xyz, u.forward.w > 0.5);
    if dot(n, towards_eye) < 0.0 {
        n = -n;
    }
    var base = in.color;
    if (in.flags & SELECTED) != 0u {
        base = mix(base, u.selection.rgb, u.params.y);
    }
    if (in.flags & HIGHLIGHTED) != 0u {
        base = mix(base, u.highlight.rgb, u.params.z);
    }
    let light = u.params.x
        + u.light0.w * max(dot(n, u.light0.xyz), 0.0)
        + u.light1.w * max(dot(n, u.light1.xyz), 0.0);
    return vec4<f32>(base * light, 1.0);
}

@fragment
fn fs_pick(in: FaceOut) -> @location(0) u32 {
    return in.pick_id;
}

struct LineOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec3<f32>,
};

@vertex
fn vs_edge(@location(0) position: vec3<f32>, i: Instance) -> LineOut {
    // Move towards the viewer along the line of sight: same pixel, nearer depth.
    var p = place(i, position);
    if u.forward.w > 0.5 {
        p -= u.forward.xyz * (u.params.w * u.extra.x);
    } else {
        p *= 1.0 - u.params.w;
    }
    var out: LineOut;
    out.clip = u.view_proj * vec4<f32>(p, 1.0);
    out.color = u.edge.rgb;
    if (i.ids.y & SELECTED) != 0u {
        out.color = u.selection.rgb;
    }
    if (i.ids.y & HIGHLIGHTED) != 0u {
        out.color = u.highlight.rgb;
    }
    return out;
}

// Grid vertices are already camera-relative and carry linear colours.
@vertex
fn vs_grid(@location(0) position: vec3<f32>, @location(1) color: vec3<f32>) -> LineOut {
    var out: LineOut;
    out.clip = u.view_proj * vec4<f32>(position, 1.0);
    out.color = color;
    return out;
}

@fragment
fn fs_line(in: LineOut) -> @location(0) vec4<f32> {
    return vec4<f32>(in.color, 1.0);
}

struct BackgroundOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) height: f32,
};

@vertex
fn vs_background(@builtin(vertex_index) index: u32) -> BackgroundOut {
    // One triangle covering the screen.
    let uv = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    var out: BackgroundOut;
    out.clip = vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
    out.height = uv.y;
    return out;
}

@fragment
fn fs_background(in: BackgroundOut) -> @location(0) vec4<f32> {
    return mix(u.background_bottom, u.background_top, in.height);
}

struct QuadOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) @interpolate(flat) pick_id: u32,
};

// Quad vertices are camera-relative and carry linear colours.
@vertex
fn vs_quad(@location(0) position: vec3<f32>, @location(1) color: vec4<f32>, @location(2) id: u32) -> QuadOut {
    var out: QuadOut;
    out.clip = u.view_proj * vec4<f32>(position, 1.0);
    out.color = color;
    out.pick_id = id;
    return out;
}

@fragment
fn fs_quad(in: QuadOut) -> @location(0) vec4<f32> {
    return in.color;
}

@fragment
fn fs_quad_pick(in: QuadOut) -> @location(0) u32 {
    return in.pick_id;
}
