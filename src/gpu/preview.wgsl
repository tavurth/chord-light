// Appended to lookup.wgsl so projection and camera stay identical.
@group(0) @binding(8) var<storage, read> chords: array<vec4f>;

struct Surface {
    @builtin(position) pixel: vec4f,
    @location(0) normal: vec3f,
    @location(1) point: vec3f,
    @location(2) boundary: vec3f,
}

@vertex
fn surface(@location(0) p: vec3f, @location(1) n: vec3f, @location(2) light: vec3f) -> Surface {
    let q = rotate(p, -camera.view.y);
    return Surface(vec4f(q.xy, (2.0 - q.z) * 0.25, 1.0), n, p, light);
}

// Analytic reflection in the mesh studio. The voxel field stays fixed
// in object space while the eye moves, including at the back of the mesh.
fn studio(p: vec3f, d: vec3f) -> vec3f {
    let key = max(0.0, dot(d, normalize(vec3f(-0.65, 0.60, 0.47))));
    let rim = max(0.0, dot(d, normalize(vec3f(0.8, 0.35, -0.49))));
    var rgb = vec3f(1.5, 1.32, 1.12)*pow(key, 6.0) + vec3f(1.1, 1.55, 2.2)*pow(rim, 12.0);
    rgb += vec3f(0.016 + 0.12*max(0.0, d.y+0.35));
    if d.z < 0.0 {
        let xy = (p + d*((-1.2-p.z)/d.z)).xy;
        let delta = xy - vec2f(-0.4, 0.1);
        rgb = rgb*(1.0+d.z) + vec3f(0.019, 0.032, 0.052)/(1.0+dot(delta,delta));
        let strip = 1.0 - smoothstep(0.12, 0.20, abs(xy.x+1.5));
        rgb += vec3f(1.7,0.66,0.21)*strip*(1.0-smoothstep(1.7,1.9,abs(xy.y)));
    }
    return rgb;
}

fn shade(s: Surface) -> vec3f {
    let i = u32(s.pixel.y)*u32(camera.view.z) + u32(s.pixel.x);
    let chord_sample = chords[i];
    let n = normalize(s.normal);
    let eye = rotate(vec3f(0.0, 0.0, 1.0), camera.view.y);
    let f = (camera.albedo.w-1.0)/(camera.albedo.w+1.0);
    let fresnel = mix(f*f, 1.0, pow(1.0-clamp(dot(n,eye),0.0,1.0),5.0));
    let reflection = studio(s.point, reflect(-eye,n));
    let opacity = abs(chord_sample.w);
    // The lattice stores (light,1) at baked corners and (0,0) elsewhere.
    // Interpolate the missing fraction just like the light. Thin chords
    // keep their boundary estimate even if they pass close to a probe.
    let uvw = ((chord_sample.xyz + 1.0) * (0.5*camera.view.w) + 0.5) / (camera.view.w + 1.0);
    let probe = textureSampleLevel(radiance, linear_filter, uvw, 0.0);
    let filled = probe.rgb + (1.0-probe.a)*s.boundary;
    let body = mix(s.boundary, filled, smoothstep(0.0, 0.9, opacity)) * camera.albedo.rgb * opacity;
    let transmitted = vec3f(0.012,0.022,0.036) * (1.0-opacity);
    return mix(body + transmitted, reflection, fresnel);
}

@fragment fn linear(s: Surface) -> @location(0) vec4f {
    return vec4f(shade(s), 1.0);
}

@fragment fn display(s: Surface) -> @location(0) vec4f {
    return vec4f(1.0 - exp(-1.6*shade(s)), 1.0);
}
