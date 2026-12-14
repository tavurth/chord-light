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
            let core = chord(1.0-16.0*q,4.0*a,4.0*b);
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

// Soft local illumination. Check the partition before adding spill light.
fn spill(p: vec3f, n: vec3f, wrap: f32) -> vec3f {
    var light = vec3f(0.0);
    for(var i=0u; i<LIGHT_COUNT; i++){
        let orb = game.lights[i];
        let v = orb.centre.xyz-p;
        if blocked(p,orb.centre.xyz) { continue; }
        let r2 = orb.centre.w*orb.centre.w;
        let dist2 = dot(v,v);
        let facing = dot(n,v)*inverseSqrt(max(dist2,0.01));
        let diffuse = max(0.0,(facing+wrap)/(1.0+wrap));
        let falloff = r2/(r2+dist2);
        light += orb.color.rgb*(2.5*diffuse*falloff*falloff);
    }
    return light;
}
