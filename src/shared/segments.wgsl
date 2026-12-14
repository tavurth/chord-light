// Same endpoint bins and row order as shared/segments.rs. One lookup
// per axis and endpoint for each block of 128 object IDs.
fn segment_candidates(a: vec3f, b: vec3f, half: vec3f, group: u32) -> vec4u {
    let mid = f32(AXIS_BINS)*0.5;
    let scale = mid/half;
    let last = vec3f(f32(AXIS_BINS-1u));
    let lo = vec3u(clamp(mid+min(a,b)*scale,vec3f(0),last));
    let hi = vec3u(clamp(mid+max(a,b)*scale,vec3f(0),last));
    let span = 2u*AXIS_BINS;
    return game.bins[hi.x*MASK_GROUPS+group] & game.bins[(span-1u-lo.x)*MASK_GROUPS+group]
         & game.bins[(span+hi.y)*MASK_GROUPS+group] & game.bins[(2u*span-1u-lo.y)*MASK_GROUPS+group]
         & game.bins[(2u*span+hi.z)*MASK_GROUPS+group] & game.bins[(3u*span-1u-lo.z)*MASK_GROUPS+group];
}
