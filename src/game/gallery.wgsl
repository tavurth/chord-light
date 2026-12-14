// The original scan is sampled in a unit cube centred on the origin.
// Hit indices above MAX_BALLS are instances. MAX_BALLS itself means a miss.
@group(0) @binding(1) var models: texture_3d<f32>;
@group(0) @binding(2) var filtering: sampler;

fn local_dir(s: Statue, v: vec3f) -> vec3f {
    let cs = s.material.xy;
    return vec3f(cs.x*v.x-cs.y*v.z,v.y,cs.y*v.x+cs.x*v.z);
}

fn field(s: Statue, q: vec3f) -> f32 {
    // Clamp within the selected model, including gradient taps on the seam.
    let edge = 0.5/128.0;
    let z = clamp(q.z+0.5,edge,1.0-edge);
    let uvw = vec3f(q.xy+0.5,s.atlas.x+s.atlas.y*z);
    let sample = textureSampleLevel(models,filtering,uvw,0.0).r;
    return (sample-0.5)*(255.0/(8.0*128.0));
}

fn gradient(s: Statue, q: vec3f) -> vec3f {
    let h = vec3f(0.0078125,0,0);
    let n = vec3f(field(s,q+h)-field(s,q-h),field(s,q+h.yxy)-field(s,q-h.yxy),field(s,q+h.yyx)-field(s,q-h.yyx));
    let cs = s.material.xy;
    if dot(n,n)==0.0 { return vec3f(0,1,0); }
    return normalize(vec3f(cs.x*n.x+cs.y*n.z,n.y,-cs.y*n.x+cs.x*n.z));
}

// Intersect four horizontal bands in parallel, in world units along
// the ray. Only shorten the far limit. Moving the first sample would
// change the entire sequence of distance-field steps.
fn band_exit(s: Statue, o: vec3f, d: vec3f, limit: f32) -> f32 {
    let point = local_dir(s,o-s.centre.xyz);
    let unit = s.centre.w/128.0;
    let dir = local_dir(s,d);
    let inverse = 1.0/select(vec3f(1e-9),dir,abs(dir)>vec3f(1e-9));
    let k = 4u*u32(s.atlas.z);
    let x0 = (game.bands[k]*unit-point.x)*inverse.x;
    let x1 = (game.bands[k+1u]*unit-point.x)*inverse.x;
    let z0 = (game.bands[k+2u]*unit-point.z)*inverse.z;
    let z1 = (game.bands[k+3u]*unit-point.z)*inverse.z;
    let y0 = (vec4f(-65,-33,-1,31)*unit-point.y)*inverse.y;
    let y1 = (vec4f(-31,1,33,65)*unit-point.y)*inverse.y;
    let lower = max(max(min(x0,x1),min(y0,y1)),min(z0,z1));
    let upper = min(min(max(x0,x1),max(y0,y1)),max(z0,z1));
    let exits = select(vec4f(0),upper,max(lower,vec4f(0))<=min(upper,vec4f(limit)));
    return max(max(exits.x,exits.y),max(exits.z,exits.w));
}

fn gallery_hit(o: vec3f, d: vec3f, previous: Hit, wall: f32) -> Hit {
    var best = previous;
    // Cull the whole batch before marching. Neighbouring pixels can step
    // different statues together instead of waiting at each empty box.
    var mask = 0u;
    for(var i=0u; i<STATUE_COUNT; i++){
        let s = game.statues[i];
        let v = s.centre.xyz-o;
        let t = clamp(dot(d,v),0.0,min(previous.t,wall));
        let delta = v-d*t;
        if dot(delta,delta)<s.material.w*s.material.w {
            mask |= 1u<<i;
        }
    }
    while mask!=0u {
        let i = firstTrailingBit(mask);
        mask &= mask-1u;
        let s = game.statues[i];
        let size = s.centre.w;
        let origin = local_dir(s,o-s.centre.xyz)/size;
        let dir = local_dir(s,d);
        let inv = 1.0/select(vec3f(1e-8),dir,abs(dir)>vec3f(1e-8));
        let a = (-0.5-origin)*inv;
        let b = (0.5-origin)*inv;
        let lo = min(a,b);
        let hi = max(a,b);
        var t = max(0.0,max(lo.x,max(lo.y,lo.z)));
        var end = min(min(wall,best.t)/size,min(hi.x,min(hi.y,hi.z)));
        if STATUE_BANDS { end = min(end,band_exit(s,o,d,min(wall,best.t))/size); }
        for(var j=0; j<64 && t<end; j++){
            let dist = field(s,origin+dir*t);
            if dist<0.00065 {
                best = Hit(t*size,MAX_BALLS+1u+i);
                break;
            }
            t += 0.85*dist;
        }
    }
    return best;
}

@group(0) @binding(3) var pigment: texture_2d<f32>;
@group(0) @binding(4) var tiled: sampler;

// Object-space triplanar mapping keeps the pattern fixed through mirrors.
// Estimate the footprint explicitly because neighbouring rays may hit different objects.
fn glaze(q: vec3f, normal: vec3f, travel: f32, size: f32) -> vec3f {
    let uv = q*3.8;
    let n2 = normal*normal;
    let n4 = n2*n2;
    let weight = n4*n4;
    let footprint = 1.66*travel/(size*game.eye.w);
    let level = log2(max(1.0,footprint*3.8*f32(textureDimensions(pigment).x)));
    let ink = vec3f(textureSampleLevel(pigment,tiled,uv.zy,level).r,
                    textureSampleLevel(pigment,tiled,uv.xz,level).r,
                    textureSampleLevel(pigment,tiled,uv.xy,level).r);
    let coverage = dot(ink,weight)/dot(weight,vec3f(1.0));
    return mix(vec3f(1.0,0.95,0.84),vec3f(0.008,0.046,0.37),coverage);
}

// Estimate the in-scattered light for jade and for terminal secondary hits.
fn stone_light(p: vec3f, d: vec3f, id: u32, travel: f32) -> vec3f {
    let s = game.statues[id-MAX_BALLS-1u];
    let q = local_dir(s,p-s.centre.xyz)/s.centre.w;
    return shade_stone(p,d,s,q,gradient(s,q),travel);
}

fn shade_stone(p: vec3f, d: vec3f, s: Statue, q: vec3f, n: vec3f, travel: f32) -> vec3f {
    var tint = select(vec3f(0.045,0.68,0.36),vec3f(0.40,0.73,0.79),s.material.z>0.0);
    if s.material.z<0.0 {
        tint = glaze(q,local_dir(s,n),travel,s.centre.w);
    }
    let key = normalize(vec3f(-0.48,0.78,-0.39));
    let occlusion = clamp(field(s,q+local_dir(s,n)*0.055)*18.0,0.15,1.0);
    let front = tint*(0.17+0.59*max(dot(n,key),0.0)+spill(p,n,0.64,MAX_BALLS));
    let thin = exp(24.0*min(0.0,field(s,q-local_dir(s,n)*0.065)));
    let back = vec3f(0.12,0.63,0.31)*thin*(1.0-dot(n,key));
    let sheen = pow(1.0-clamp(-dot(n,d),0.0,1.0),3.0);
    return (front+back+LAMP*0.36*sheen)*occlusion*smoothstep(-0.15,0.38,p.y);
}

fn statue_light(p: vec3f, d: vec3f, id: u32, travel: f32) -> vec3f {
    let s = game.statues[id-MAX_BALLS-1u];
    let size = s.centre.w;
    let q = local_dir(s,p-s.centre.xyz)/size;
    let n = gradient(s,q);
    let r = reflect(d,n);
    let reflection = bounce(p+n*(size*0.002),r,MAX_BALLS);
    let ior = s.material.z;
    let edge = pow(1.0-clamp(-dot(n,d),0.0,1.0),5.0);
    if ior<=0.0 {
        let spec = pow(max(dot(r,normalize(vec3f(-0.48,0.78,-0.39))),0.0),100.0);
        return mix(shade_stone(p,d,s,q,n,travel),reflection,0.11+0.79*edge)+LAMP*spec;
    }
    // Walk the actual interior to the far interface. Reflect internally if
    // the exit is above the critical angle, with a finite work budget.
    var inside = refract(d,n,1.0/ior);
    var pos = q;
    var length_in_stone = 0.0;
    var outgoing = vec3f(0);
    var start = vec3f(0);
    for(var k=0; k<3; k++){
        let dir = local_dir(s,inside);
        var t = 0.004;
        for(var j=0; j<48; j++){
            let depth = -field(s,pos+dir*t);
            if depth<0.0005 { break; }
            t += depth*0.85;
        }
        length_in_stone += t*size;
        pos += dir*t;
        let out_n = gradient(s,pos);
        let through = refract(inside,-out_n,ior);
        if dot(through,through)>0.5 {
            outgoing = through;
            let cs = s.material.xy;
            let exit = s.centre.xyz+size*vec3f(cs.x*pos.x+cs.y*pos.z,pos.y,-cs.y*pos.x+cs.x*pos.z);
            start = exit+out_n*(size*0.002);
            break;
        }
        inside = reflect(inside,out_n);
    }
    // Rays can leave after different numbers of internal reflections.
    // Trace the room together once those paths have reconverged.
    if dot(outgoing,outgoing)>0.5 {
        let transmission = bounce(start,outgoing,MAX_BALLS);
        let f = (ior-1.0)/(ior+1.0);
        let beer = exp(-length_in_stone*vec3f(0.24,0.065,0.035));
        return mix(transmission*beer,reflection,mix(f*f,1.0,edge));
    }
    return reflection*vec3f(0.5,0.79,0.88);
}
