@vertex fn screen(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    let xy = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4f(2.0 * xy - 1.0, 0.0, 1.0);
}
