// XYZ stores the premultiplied response to three independent sky patterns.
// With fixed extinction, we can mix them after integrating the entire ray.
struct Camera {
    view: vec4f, // cos, sin, output width, field width in voxel units
    low: vec4f,
    high: vec4f,
    sky: vec4f,
    sun0: vec4f,
    sun1: vec4f,
}
@group(0) @binding(0) var<uniform> camera: Camera;
@group(0) @binding(1) var volume: texture_3d<f32>;
@group(0) @binding(2) var linear_filter: sampler;
@group(0) @binding(3) var<storage, read> bounds: array<vec4f>;
@group(0) @binding(4) var<storage, read_write> pixels: array<vec4f>;

@compute @workgroup_size(8, 8)
fn draw(@builtin(global_invocation_id) id: vec3u) {
    let size = camera.view.z;
    if any(id.xy >= vec2u(u32(size))) { return; }
    let i = id.y * u32(size) + id.x;
    let uv = (vec2f(id.xy) + 0.5) / size;
    let background = mix(camera.high.xyz, camera.low.xyz, pow(uv.y, 1.8));
    let side = f32(textureDimensions(volume, 0).x);
    let mid = (side - 1.0) * 0.5;
    let y = mid + (0.5 - uv.y) * camera.view.w;
    pixels[i] = vec4f(background, 1.0);
    if y < 0.0 || y > side - 1.0 { return; }
    let slab = bounds[u32(y)];
    if any(slab.xy > slab.zw) { return; }
    let dir = camera.view.yx;
    let start = mid + vec2f(dir.y, -dir.x) * ((uv.x - 0.5) * camera.view.w);
    // Parallel axes place no limit on t when the origin lies in the slab.
    let parallel = abs(dir) < vec2f(1e-8);
    if any((dir == vec2f(0.0)) & ((start < slab.xy) | (start > slab.zw))) { return; }
    let inv = 1.0 / select(dir, vec2f(1.0), parallel);
    let a = (slab.xy - start) * inv;
    let b = (slab.zw - start) * inv;
    let lo = select(min(a, b), vec2f(-side), parallel);
    let hi = select(max(a, b), vec2f(side), parallel);
    // Round outwards, keeping the CPU half-integer sample lattice.
    let depth = ceil(side * 0.707107);
    let first = max(-depth + 0.5, floor(max(lo.x, lo.y)) - 0.5);
    let last = min(depth - 0.5, ceil(min(hi.x, hi.y)) + 0.5);
    var gain = 1.0;
    var light = vec3f(0.0);
    for (var t = first; t <= last; t += 1.0) {
        let p = start + dir * t;
        if any(p < vec2f(0.0)) || any(p > vec2f(side - 1.0)) { continue; }
        let sample = textureSampleLevel(volume, linear_filter, (vec3f(p.x, y, p.y) + 0.5) / side, 0.0);
        light += gain * sample.xyz;
        gain *= 1.0 - sample.w;
    }
    let rgb = rayloom_pair(vec3f(light.x), camera.sky.xyz, vec3f(light.y), camera.sun0.xyz)
        + light.z * camera.sun1.xyz;
    pixels[i] = vec4f(rayloom_over(rgb, vec3f(gain), background), 1.0);
}
