// Same endpoint bins and row order as shared/segments.rs. One lookup
// per axis and endpoint for each block of 128 object IDs.
fn segment_candidates(a: vec3f, b: vec3f, group: u32) -> vec4u {
    let centre = game.grids[2u*group].xyz;
    let half = game.grids[2u*group+1u].xyz;
    let mid = f32(AXIS_BINS)*0.5;
    let scale = mid/half;
    let last = vec3f(f32(AXIS_BINS-1u));
    let lo = vec3u(clamp(mid+(min(a,b)-centre)*scale,vec3f(0),last));
    let hi = vec3u(clamp(mid+(max(a,b)-centre)*scale,vec3f(0),last));
    let span = 2u*AXIS_BINS;
    return game.bins[hi.x*MASK_GROUPS+group] & game.bins[(span-1u-lo.x)*MASK_GROUPS+group]
         & game.bins[(span+hi.y)*MASK_GROUPS+group] & game.bins[(2u*span-1u-lo.y)*MASK_GROUPS+group]
         & game.bins[(2u*span+hi.z)*MASK_GROUPS+group] & game.bins[(3u*span-1u-lo.z)*MASK_GROUPS+group];
}

// A candidate lies in n.p <= h. Intersect the segment with that
// half-space before binning it. Only shorten the box used for lookup.
// Both ends outside have already been rejected. Keep near-parallel rays.
fn clipped_candidates(o: vec3f, end: vec3f, d: vec3f, upper_y: f32, group: u32) -> vec4u {
    let h = upper_y+0.0001;
    let t = (h-o.y)/select(d.y,1.0,abs(d.y)<1e-7);
    let crossing = o+t*d;
    let a = select(o,crossing,o.y>h && d.y < -1e-7);
    let b = select(end,crossing,end.y>h && d.y > 1e-7);
    return segment_candidates(a,b,group);
}
