// Orthographic entry and exit depths of the first shell along each ray.
struct Camera {
    // cos(yaw), sin(yaw), image size, cell count along one axis
    view: vec4f,
    albedo: vec4f,
}
@group(0) @binding(0) var<uniform> camera: Camera;
@group(0) @binding(1) var front: texture_depth_2d;
@group(0) @binding(2) var back: texture_depth_2d;
@group(0) @binding(3) var<storage, read> valid: array<u32>;
@group(0) @binding(9) var density: texture_3d<f32>;
@group(0) @binding(4) var<storage, read_write> points: array<vec4f>;
@group(0) @binding(5) var radiance: texture_3d<f32>;
@group(0) @binding(6) var linear_filter: sampler;
@group(0) @binding(7) var<storage, read_write> result: array<vec4f>;

fn rotate(p: vec3f, s: f32) -> vec3f {
    let c = camera.view.x;
    return vec3f(c*p.x + s*p.z, p.y, -s*p.x + c*p.z);
}

@vertex
fn vertex(@location(0) p: vec3f) -> @builtin(position) vec4f {
    let q = rotate(p, -camera.view.y);
    return vec4f(q.xy, (2.0 - q.z) * 0.25, 1.0);
}

// A preview of the scattered term only. Accumulate optical thickness
// along the straight chord and pick one interior point near optical
// depth ln(2), the median free path in an unbounded medium.
@compute @workgroup_size(8, 8)
fn prepare(@builtin(global_invocation_id) id: vec3u) {
    chord(id, false);
}

@compute @workgroup_size(8, 8)
fn prepare_surface(@builtin(global_invocation_id) id: vec3u) {
    chord(id, true);
}

fn chord(id: vec3u, surface_view: bool) {
    let size = u32(camera.view.z);
    if any(id.xy >= vec2u(size)) { return; }
    let i = id.y * size + id.x;
    let a = textureLoad(front, id.xy, 0);
    let b = textureLoad(back, id.xy, 0);
    points[i] = vec4f(0.0);
    if a >= 1.0 { return; }
    // Mark silhouettes without a usable interval separately from sky.
    points[i].w = select(-1.0, -1e-8, surface_view);
    if b <= a || b >= 1.0 { return; }
    let uv = (vec2f(id.xy) + 0.5) / camera.view.z;
    let n = u32(camera.view.w);
    let scale = camera.view.w * 0.5;
    let origin = rotate(vec3f(uv.x*2.0 - 1.0, 1.0 - uv.y*2.0, 2.0 - a*4.0), camera.view.y);
    let dir = rotate(vec3f(0.0, 0.0, -1.0), camera.view.y);
    let start = (origin + 1.0) * scale;
    let v = dir * scale;
    let step = vec3i(sign(v));
    var cell = clamp(vec3i(floor(start)), vec3i(0), vec3i(i32(n) - 1));
    let inv = 1.0 / select(v, vec3f(1.0), v == vec3f(0.0));
    let limit = (b - a) * 4.0;
    var distance = 0.0;
    var optical = 0.0;
    var supported = false;
    var best = 1e30;
    var median = limit;
    var point = vec3f(0.0);
    for (var k = 0u; k < n*3u; k++) {
        let edge = vec3f(cell + max(step, vec3i(0)));
        let times = select((edge-start)*inv, vec3f(1e30), step == vec3i(0));
        let end = min(limit, min(times.x, min(times.y, times.z)));
        if end > distance {
            let u = vec3u(cell);
            // Reconstruct the sampled density at the segment midpoint.
            // A constant per cell leaves horizontal steps across every view.
            let mid = (start + (0.5*(distance+end))*v) / camera.view.w;
            let rate = textureSampleLevel(density, linear_filter, mid, 0.0).x;
            let tau = (end - distance) * rate;
            // Keep the preview location continuous as a chord moves
            // between fully probed and partially probed cells.
            if surface_view && tau > 0.0 && optical < log(2.0) && optical+tau >= log(2.0) {
                median = distance + (log(2.0)-optical)/rate;
            }
            let probed = valid[(u.z*n + u.y)*n + u.x] != 0u && tau > 0.0;
            supported = supported || probed;
            if !surface_view && probed {
                // Stay off cell boundaries, including near edge ties.
                let f = clamp((log(2.0) - optical)/tau, 0.05, 0.95);
                let error = abs(optical + tau*f - log(2.0));
                let t = mix(distance, end, f);
                if error < best {
                    // Pin the stored point inside the selected voxel even
                    // if a fused multiply-add rounds an edge differently.
                    let local = start + t*v - vec3f(cell);
                    point = (vec3f(cell) + clamp(local, vec3f(0.0001), vec3f(0.9999))) / scale - 1.0;
                    best = error;
                }
            }
            optical += tau;
            distance = end;
        }
        if end >= limit { break; }
        cell += select(vec3i(0), step, times <= vec3f(end));
        if any(cell < vec3i(0)) || any(cell >= vec3i(i32(n))) { break; }
    }
    // Unprobed chords keep the same probability with a negative sign.
    points[i].w = -max(1e-8, 1.0 - exp(-optical));
    if surface_view {
        // For thin wedges use the midpoint instead of the exit face.
        points[i] = vec4f(origin + dir*min(median, 0.5*limit),
                          select(points[i].w, -points[i].w, supported));
    } else if best < 1e30 {
        points[i] = vec4f(point, 1.0 - exp(-optical));
    }
}

// One hardware trilinear sample at the centre-offset probe lattice.
// RGB is premultiplied by the approximate first collision probability.
@compute @workgroup_size(8, 8)
fn lookup(@builtin(global_invocation_id) id: vec3u) {
    let size = u32(camera.view.z);
    if any(id.xy >= vec2u(size)) { return; }
    let i = id.y*size + id.x;
    let p = points[i];
    var rgb = vec3f(0.0);
    if p.w > 0.0 {
        let uvw = ((p.xyz + 1.0) * (0.5*camera.view.w) + 0.5) / (camera.view.w + 1.0);
        rgb = textureSampleLevel(radiance, linear_filter, uvw, 0.0).rgb * camera.albedo.rgb * p.w;
    }
    result[i] = vec4f(rgb, p.w);
}
