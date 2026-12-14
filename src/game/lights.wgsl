// Integrate (1 - r²)² through a unit sphere in ray coordinates. The bounds
// clip the chord at both the eye and the next hit, even inside the light.
fn primitive(z: f32, h: f32) -> f32 {
    return z*(h*h + z*z*(0.2*z*z - (2.0/3.0)*h));
}

fn chord(h: f32, lo: f32, hi: f32) -> f32 {
    if h <= 0.0 { return 0.0; }
    let dz = sqrt(h);
    let a = max(lo,-dz);
    let b = min(hi,dz);
    if b <= a { return 0.0; }
    return primitive(b,h)-primitive(a,h);
}

fn room_index(z: f32) -> u32 {
    return u32(clamp(floor(0.5*(z/game.bounds.z+1.0)),0.0,2.0));
}

fn volume(o: vec3f, d: vec3f, limit: f32) -> vec3f {
    var light = vec3f(0.0);
    let end = o.z+limit*d.z;
    let per_room = LIGHT_COUNT/3u;
    let first = room_index(min(o.z,end))*per_room;
    let last = (room_index(max(o.z,end))+1u)*per_room;
    for(var i=first; i<last; i++){
        let orb = game.lights[i];
        let v = orb.centre.xyz-o;
        let r = orb.centre.w;
        let t = dot(v,d);
        let delta = v-t*d;
        let rr = dot(delta,delta);
        if rr<r*r && t+r>0.0 && t-r<limit {
            let q = rr/(r*r);
            let a = -t/r;
            let b = (limit-t)/r;
            let halo = chord(1.0-q,a,b);
            let core = chord(1.0-q/(CORE*CORE),a/CORE,b/CORE);
            light += orb.color.rgb*(0.68*halo+5.0*core)+vec3f(0.6*core*core);
        }
    }
    return light;
}

fn blocked(p: vec3f, end: vec3f) -> bool {
    for (var i=0; i<2; i++) {
        let z = f32(1+2*i)*game.bounds.z;
        if (z-p.z)*(z-end.z)<0.0 {
            let q = mix(p.xy,end.xy,(z-p.z)/(end.z-p.z));
            if abs(q.x)>=game.bounds.w || q.y>=game.status.x { return true; }
        }
    }
    return false;
}

// Two projected masks per light. The same cell covers receivers at any
// depth, so test the finite distance and penumbra at the actual hit.
fn shadow_mask(i: u32, v: vec3f, group: u32) -> vec4u {
    let a = abs(v);
    let axis = select(select(2u,1u,a.y>=a.z),0u,a.x>=max(a.y,a.z));
    let face = 2u*axis+u32(v[axis]<0.0);
    let slope = vec2f(v[(axis+1u)%3u],v[(axis+2u)%3u])/a[axis];
    let bins = vec2u(clamp((slope+1.0)*(0.5*f32(SHADOW_BINS)),vec2f(0),vec2f(f32(SHADOW_BINS-1u))));
    let base = (i*6u+face)*2u*SHADOW_BINS;
    return game.shadows[(base+bins.x)*MASK_GROUPS+group] &
           game.shadows[(base+SHADOW_BINS+bins.y)*MASK_GROUPS+group];
}

fn visibility(p: vec3f, i: u32, v: vec3f, dist2: f32, skip: u32) -> vec3f {
    if !BALL_SHADOWS { return vec3f(1); }
    let orb = game.lights[i];
    let core = orb.centre.w*CORE;
    if dist2<1e-8 || min(p.y,orb.centre.y-core)>game.mirrors.y ||
       min(p.z,orb.centre.z-core)>game.viewport.z { return vec3f(1); }
    var through = vec3f(1);
    for(var base=0u; base<u32(game.status.z); base+=128u) {
        var mask = shadow_mask(i,-v,base/128u);
        if !any(mask!=vec4u(0)) { continue; }
        // The segment to any point in the core stays in this box.
        let lo = min(p,orb.centre.xyz-core);
        let hi = max(p,orb.centre.xyz+core);
        mask &= segment_candidates(lo,hi,base/128u);
        // Visit only nonempty words and return as soon as the core is hidden.
        while any(mask!=vec4u(0)) {
            let w = select(select(select(3u,2u,mask.z!=0u),1u,mask.y!=0u),0u,mask.x!=0u);
            let word = mask[w];
            let id = base+w*32u+firstTrailingBit(word);
            mask[w] = word & (word-1u);
            if id==skip { continue; }
            let b = game.balls[id];
            let offset = b.centre.xyz-p;
            let t = dot(offset,v)/dist2;
            if t<=0.0 || t>=1.0 { continue; }
            // Approximate the projected disk overlap. A small blocker
            // can cover at most its area fraction of the bright core.
            let r = b.centre.w;
            let pen = max(0.0001,t*core);
            let edge = r+pen;
            let delta = offset-t*v;
            let d2 = dot(delta,delta);
            if d2>=edge*edge { continue; }
            let coverage = (1.0-smoothstep(abs(r-pen),edge,sqrt(d2)))*min(1.0,r*r/(pen*pen));
            var transmission = vec3f(0);
            if b.finish.w>1.0 {
                // Straight-through tint, without refractive caustics.
                let gain = select(0.86,select(0.46,0.20,b.finish.w==3.0),b.finish.w>=2.5);
                transmission = b.finish.rgb*gain;
            }
            through *= mix(vec3f(1),transmission,coverage);
            if coverage==1.0 && b.finish.w<=1.0 { return vec3f(0); }
        }
    }
    return through;
}

fn spill(p: vec3f, n: vec3f, wrap: f32, skip: u32) -> vec3f {
    var light = vec3f(0.0);
    for(var i=0u; i<LIGHT_COUNT; i++){
        let orb = game.lights[i];
        let v = orb.centre.xyz-p;
        let dist2 = dot(v,v);
        let facing = dot(n,v)*inverseSqrt(max(dist2,0.01));
        if facing<=-wrap || blocked(p,orb.centre.xyz) { continue; }
        let diffuse = (facing+wrap)/(1.0+wrap);
        let r2 = orb.centre.w*orb.centre.w;
        let falloff = r2/(r2+dist2);
        light += orb.color.rgb*(2.5*diffuse*falloff*falloff)*visibility(p,i,v,dist2,skip);
    }
    return light;
}
