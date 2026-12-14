struct Hit {
    t: f32,
    index: u32,
}

fn nearest(o: vec3f, d: vec3f, end: vec3f, skip: u32) -> Hit {
    var hit = Hit(1e5, MAX_BALLS);
    for(var base=0u; base<u32(game.status.z); base+=128u){
        let mask = clipped_candidates(o,end,d,game.mirrors.y,base/128u);
        for(var w=0u; w<4u; w++){
            var word = mask[w];
            while word!=0u {
                let i = base+w*32u+firstTrailingBit(word);
                word &= word-1u;
                let b = game.balls[i].centre;
                let v = b.xyz-o;
                let along = dot(v,d);
                let delta = v-d*along;
                let h = b.w*b.w-dot(delta,delta);
                if i != skip && h > 0.0 {
                    let t = along-sqrt(h);
                    if t>0.0 && t<hit.t { hit = Hit(t,i); }
                }
            }
        }
    }
    return hit;
}

fn local_light(n: vec3f, tint: vec3f) -> vec3f {
    let k = max(0.0,dot(n,normalize(vec3f(-0.56,0.85,0.32))));
    return tint*(0.11+0.48*k+0.13*n.y)+vec3f(0.03,0.047,0.071);
}

// A secondary ray sees all the other balls and the same room as the camera.
fn bounce(p: vec3f, d: vec3f, skip: u32) -> vec3f {
    let path = trace_room(p,d,skip,u32(game.viewport.w));
    if path.hit.index < MAX_BALLS {
        let ball = game.balls[path.hit.index];
        let n = normalize(path.p-ball.centre.xyz);
        var value = local_light(n,ball.finish.rgb)+vec3f(0.38)*pow(1.0+min(dot(n,path.d),0.0),3.0);
        if ball.finish.w < -1.5 { value += ball.finish.rgb; }
        return path.emission + path.gain * value;
    }
    if path.hit.index > MAX_BALLS {
        return path.emission + path.gain*stone_light(path.p,path.d,path.hit.index,path.distance);
    }
    if path.gain.x == 0.0 { return path.emission; }
    return path.emission + path.gain * room(path.p,0.026);
}

fn sphere(p: vec3f, d: vec3f, hit: Hit) -> vec3f {
    let ball = game.balls[hit.index];
    let tint = ball.finish.rgb;
    let radius = ball.centre.w;
    let n = normalize(p-ball.centre.xyz);
    let r = reflect(d,n);
    let reflection = bounce(p,r,hit.index);
    let edge = pow(clamp(1.0+dot(n,d),0.0,1.0),5.0);
    let jade = ball.finish.w == 3.0;
    let frost = ball.finish.w == 2.5;
    let index = select(select(ball.finish.w,1.46,frost),1.61,jade);
    let glint = pow(max(0.0,dot(r,normalize(vec3f(-0.53,0.67,0.55)))),90.0);
    var color = tint*reflection*0.85+local_light(n,tint)*0.66;
    if index>1.0 {
        // Follow one refracted chord, including the second interface.
        let inside = refract(d,n,1.0/index);
        let distance = -2.0*radius*dot(inside,n);
        let exit_point = p+inside*distance;
        let outward = normalize(exit_point-ball.centre.xyz);
        let through = refract(inside,-outward,index);
        let f = (index-1.0)/(index+1.0);
        let fresnel = mix(f*f,1.0,edge);
        let attenuation = pow(tint,vec3f(distance*1.45));
        // At grazing incidence, round-off at the exit can make refract
        // return a zero vector. Keep the reflected path in that case.
        var transmitted = reflection;
        if dot(through,through)>0.0 {
            transmitted = bounce(exit_point,normalize(through),hit.index)*attenuation;
        }
        // Approximate a frosted shell with thickness-dependent diffuse
        // transmission. Thin edges retain the refracted background.
        var body = transmitted;
        if frost {
            let diffuse = tint*(0.45 + 0.33*n.y + spill(p,n,0.45,hit.index)) + vec3f(0.06,0.08,0.11);
            body = mix(transmitted,diffuse,1.0-exp(-2.6*distance));
        }
        if jade {
            // Approximate scattering along the refracted chord. Light behind
            // the stone reaches the viewer most strongly through thin areas.
            let tau = distance*(vec3f(3.8)-3.15*tint);
            let direct = exp(-tau);
            let front = local_light(n,tint)+tint*spill(p,n,0.72,hit.index);
            let back = tint*(vec3f(0.35)+spill(exit_point,outward,0.55,hit.index))*exp(-0.52*tau);
            body = mix(front+back,transmitted,direct);
        }
        color = mix(body,reflection,fresnel);
    } else {
        color += tint*spill(p,n,0.06,hit.index);
        if index < -1.5 {
            color += tint*(1.4+0.6*n.y);
        } else if index < 0.0 {
            color += AMBER*(0.32+0.42*max(n.y,0.0));
        }
        color = mix(color,reflection,edge);
    }
    let contact = smoothstep(0.0,radius*0.54,p.y);
    return (color+LAMP*glint*1.9)*(0.25+0.75*contact);
}

fn floor_light(p: vec3f, ray: vec3f, aa: f32) -> vec3f {
    var color = deck(p.xz,aa)+spill(p,vec3f(0,1,0),0.0,MAX_BALLS);
    var shade = 1.0;
    var glow = vec3f(0.0);
    let bin = vec2u(clamp(p.xz+game.bounds.xz,vec2f(0),vec2f(f32(FLOOR_X-1u),f32(FLOOR_Z-1u))));
    for(var base=0u; base<u32(game.status.z); base+=128u) {
        let mask = game.floor_bins[bin.x*MASK_GROUPS+base/128u] &
                   game.floor_bins[(FLOOR_X+bin.y)*MASK_GROUPS+base/128u];
        for(var w=0u; w<4u; w++) {
            var word = mask[w];
            while word!=0u {
                let i = base+w*32u+firstTrailingBit(word);
                word &= word-1u;
                let b = game.balls[i].centre;
                let v = p.xz-b.xz;
                let dist = length(v);
                let h = b.y/b.w;
                if game.balls[i].finish.w < -1.5 {
                    glow += game.balls[i].finish.rgb * (0.46*exp(-1.5*dist/b.w)/h);
                }
                let offset = (v-vec2f(0.44,-0.23)*b.y)/b.w;
                shade *= 1.0-0.45*exp(-0.78*dot(offset,offset)/h)/h;
                shade *= 1.0-0.87*exp(-1.65*dist*dist/(b.w*b.w))/(h*h);
                if f32(i)==game.look.w {
                    color += AQUA*(1.5*line(dist-b.w-0.1,0.016,aa)+0.22*exp(-16.0*abs(dist-b.w-0.1)));
                }
            }
        }
    }
    let reflected = bounce(p,reflect(ray,vec3f(0,1,0)),MAX_BALLS);
    return glow+shade*mix(color,reflected,0.055+0.27*pow(1.0+ray.y,4.0));
}

@fragment fn show(@builtin(position) pixel: vec4f) -> @location(0) vec4f {
    let size = game.eye.w;
    // Preserve the square view on the shorter axis. Reveal more on the longer one.
    let square = pixel.xy - 0.5 * (game.viewport.xy - vec2f(size));
    let xy = (square*2.0/size-1.0)*vec2f(1.0,-1.0);
    let forward = game.look.xyz;
    let right = normalize(cross(forward,vec3f(0,1,0)));
    let up = cross(right,forward);
    let d = normalize(forward+0.83*(right*xy.x+up*xy.y));
    let eye = game.eye.xyz;
    let path = trace_room(eye,d,MAX_BALLS,u32(game.mirrors.z));
    var rgb = vec3f(0.0);
    if path.hit.index < MAX_BALLS {
        rgb = sphere(path.p,path.d,path.hit);
    } else if path.hit.index > MAX_BALLS {
        rgb = statue_light(path.p,path.d,path.hit.index,path.distance);
    } else if path.gain.x>0.0 {
        let aa = max(0.001,path.distance*0.86/size);
        if path.p.y<0.0002 { rgb = floor_light(path.p,path.d,aa); }
        else { rgb = room(path.p,aa); }
    }
    rgb = path.emission + path.gain*rgb;
    let screen_xy = pixel.xy*2.0/game.viewport.xy-1.0;
    rgb *= 1.0-0.12*dot(screen_xy,screen_xy);
    // A compact reticle mirrors the ring underneath a kickable ball.
    let radius = length(xy);
    let ready = game.look.w>=0.0;
    let dot_mask = line(radius,0.0035,1.0/size);
    let ring = line(radius-0.016,0.0015,1.0/size);
    let reticle = max(dot_mask,select(0.28,1.0,ready)*ring);
    let mapped = 1.0-exp(-1.52*max(rgb,vec3f(0.0)));
    if game.status.w > 0.0 { return vec4f(panel(square*768.0/size,mapped),1.0); }
    return vec4f(mix(mapped,select(vec3f(1.0),AQUA,ready),reticle),1.0);
}
