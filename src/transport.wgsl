// Linear operations for premultiplied radiance. No bindings or entry point.
fn rayloom_pair(a: vec3<f32>, power_a: vec3<f32>, b: vec3<f32>, power_b: vec3<f32>) -> vec3<f32> {
    return a * power_a + b * power_b;
}

fn rayloom_over(emission: vec3<f32>, gain: vec3<f32>, background: vec3<f32>) -> vec3<f32> {
    return emission + gain * background;
}
