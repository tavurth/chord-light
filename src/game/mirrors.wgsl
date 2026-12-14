// Three rooms separated by two aligned doorways. Rays, balls and the camera share its dimensions.
struct Boundary {
    t: f32,
    flip: vec3f,
    rear: bool,
}

fn boundary(o: vec3f, d: vec3f) -> Boundary {
    let b = game.bounds.xyz;
    let side = select(vec3f(-b.x,0.0,-b.z),vec3f(b.x,b.y,5.0*b.z),d>vec3f(0.0));
    let inv = 1.0/select(vec3f(1.0),d,abs(d)>vec3f(1e-7));
    let t = select(vec3f(1e6),(side-o)*inv,abs(d)>vec3f(1e-7));
    let plane = min(t.x,min(t.y,t.z));
    var hit = Boundary(plane,select(vec3f(1.0),vec3f(-1.0),t<=vec3f(plane+1e-5)),o.z+plane*d.z>b.z);
    for (var i=0; i<2; i++) {
        let split = (f32(1+2*i)*b.z-o.z)*inv.z;
        if abs(d.z)>1e-7 && split>0.0 && split<hit.t {
            let q = o.xy+split*d.xy;
            if abs(q.x)>=game.bounds.w || q.y>=game.status.x {
                hit = Boundary(split, vec3f(1,1,-1),i==1 || d.z<0.0);
            }
        }
    }
    return hit;
}

struct Path {
    p: vec3f,
    d: vec3f,
    hit: Hit,
    distance: f32,
    gain: vec3f,
    emission: vec3f,
}

// Repeated luminous frames give each reflected room a visible boundary.
fn trim(p: vec3f, flip: vec3f, rear: bool, aa: f32) -> vec3f {
    let b = game.bounds.xyz;
    let gallery = p.z>3.0*b.z+0.001;
    let local = p-vec3f(0.0,0.0,select(0.0,select(2.0,4.0,gallery)*b.z,rear));
    let edge = vec3f(b.x-abs(local.x),min(p.y,b.y-p.y),b.z-abs(local.z));
    let q = select(edge,vec3f(1e4),flip<vec3f(0.0));
    let border = min(q.x,min(q.y,q.z));
    let pink = vec3f(1.0,0.045,0.28);
    let mint = vec3f(0.13,1.0,0.57);
    let accent = select(select(AQUA,pink,local.x+0.48*local.z>0.0),select(mint,AMBER,local.x<0.0),gallery);
    let stripe = abs(border-0.16);
    var light = accent*(1.95*line(stripe,0.026,aa)+0.19*exp(-stripe*9.0));
    if flip.z < 0.0 && (abs(p.z-b.z)<0.001 || abs(p.z-3.0*b.z)<0.001) {
        let door = max(abs(p.x)-game.bounds.w,p.y-game.status.x);
        light += select(AQUA,mint,p.z>2.0*b.z)*(2.8*line(door,0.063,aa)+0.36*exp(-abs(door)*6.0));
    }
    if flip.y < 0.0 {
        let r = length(local.xz);
        light += LAMP*line(r-3.6,0.023,aa)*0.84;
        if p.y>1.0 {
            light += LAMP*(2.8*line(abs(local.x)-4.8,0.065,aa)*line(local.z,6.2,aa));
        } else if game.look.w>=0.0 {
            let ball = game.balls[u32(game.look.w)].centre;
            light += AQUA*line(length(p.xz-ball.xz)-ball.w-0.1,0.021,aa);
        }
    }
    return light;
}

fn trace_room(origin: vec3f, direction: vec3f, skip: u32, depth: u32) -> Path {
    var o = origin;
    var d = direction;
    var gain = vec3f(1.0);
    var emission = vec3f(0.0);
    var distance = 0.0;
    let miss = Hit(1e5,MAX_BALLS);
    for(var j=0u;j<=depth;j++){
        let wall = boundary(o,d);
        let p = o+d*wall.t;
        var h = miss;
        if min(o.y,p.y)<=game.mirrors.y && min(o.z,p.z)<=game.viewport.z {
            // The first reflection can see the sphere it came from.
            h = nearest(o,d,p,select(MAX_BALLS,skip,j==0u));
        }
        if max(o.z,p.z)>3.0*game.bounds.z {
            h = gallery_hit(o,d,h,wall.t);
        }
        let medium = media(o,d,min(h.t,wall.t));
        emission += gain*medium.rgb;
        gain *= medium.w;
        if h.t<wall.t {
            return Path(o+h.t*d,d,h,distance+h.t,gain,emission);
        }
        distance += wall.t;
        let goal = wall.flip.z<0.0 && p.z<0.0 && abs(p.x)<game.bounds.w+0.1 && p.y<game.status.x+0.1;
        let mirror = wall.rear || (game.mirrors.x>0.0 && wall.flip.y>0.0 && !goal);
        if !mirror { return Path(p,d,miss,distance,gain,emission); }
        let aa = clamp(distance*0.85/game.eye.w,0.002,0.09);
        let light = trim(p,wall.flip,wall.rear,aa);
        emission += gain*(light+vec3f(0.006,0.011,0.021));
        gain *= vec3f(0.82,0.87,0.91);
        d *= wall.flip;
        o = p+d*0.0001;
    }
    // Residual sky illumination after the finite specular path budget.
    emission += gain*mix(vec3f(0.033,0.049,0.082),vec3f(0.14,0.18,0.29),0.5+0.5*d.y);
    return Path(o,d,miss,distance,vec3f(0.0),emission);
}
