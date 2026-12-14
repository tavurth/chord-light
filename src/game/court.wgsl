// Analytic indoor court. All dimensions and ball transforms come from the simulation.
struct Ball {
    centre: vec4f, // xyz, radius
    finish: vec4f, // tint, -2 glow, -1 gold, 0 metal, 1..2 glass IOR, 2.5 frost, 3 jade
}
struct Orb {
    centre: vec4f, // xyz, outer radius
    color: vec4f,
}
struct Cloud {
    centre: vec4f, // world centre and side length
    pose: vec4f, // yaw cosine, sine, evening light fraction, unused
}
struct Statue {
    centre: vec4f, // position, box width
    atlas: vec4f, // Z offset, Z scale, model index, unused
    material: vec4f, // yaw cosine and sine, IOR (0 jade, -1 painted), enclosing radius
}
const MASK_GROUPS = MAX_BALLS/128u;
struct Game {
    eye: vec4f,
    look: vec4f,
    bounds: vec4f,
    status: vec4f,
    pointer: vec4f,
    mirrors: vec4f, // court walls, highest ball, bounce limit, slider maximum
    balls: array<Ball, MAX_BALLS>,
    lights: array<Orb, LIGHT_COUNT>,
    statues: array<Statue, STATUE_COUNT>,
    clouds: array<Cloud, CLOUD_COUNT>,
    support: array<vec4f, 5>,
    bands: array<vec4f, 12>,
    grids: array<vec4f, 2u*MASK_GROUPS>,
    bins: array<vec4u, 6u*AXIS_BINS*MASK_GROUPS>,
    floor_bins: array<vec4u, (FLOOR_X+FLOOR_Z)*MASK_GROUPS>,
    shadows: array<vec4u, LIGHT_COUNT*12u*SHADOW_BINS*MASK_GROUPS>,
    viewport: vec4f, // pixel width, height, furthest ball Z, secondary mirror limit
}
@group(0) @binding(0) var<uniform> game: Game;
const AMBER = vec3f(1.0,0.38,0.045);
const AQUA = vec3f(0.08,0.86,0.94);
const LAMP = vec3f(1.0,0.89,0.76);

fn line(x: f32, half_width: f32, aa: f32) -> f32 {
    return 1.0 - smoothstep(half_width-aa,half_width+aa,abs(x));
}

fn repeat_dist(x: f32, pitch: f32) -> f32 {
    return abs(fract(x/pitch+0.5)-0.5)*pitch;
}

fn deck(p: vec2f, aa: f32) -> vec3f {
    let b = game.bounds.xz;
    let edge = b - abs(p);
    // Staggered panels, two painted lanes and a centre circle.
    let column = floor(p.x*2.0);
    let grain = sin(52.0*p.x + 0.8*sin(p.y+column));
    let board = sin(column*12.7 + 2.3*floor(p.y*0.25+column*0.37));
    let seam = min(repeat_dist(p.x,0.5),repeat_dist(p.y+column*1.48,4.0));
    var color = vec3f(0.075,0.142,0.173)*(1.0+0.032*grain+0.046*board);
    color *= 1.0-0.38*line(seam,0.004,aa);
    let lane = min(edge.x,edge.y);
    color = mix(color,vec3f(0.026,0.046,0.067),1.0-smoothstep(0.68-aa,0.68+aa,lane));
    let circle = length(p);
    let zone = max(abs(p.x)-3.95,edge.y-3.35);
    let paint = min(min(abs(circle-2.65),abs(lane-0.68)),min(abs(zone),abs(p.y)));
    color += vec3f(0.48,0.61,0.58)*line(paint,0.031,aa);
    color += vec3f(0.19,0.24,0.24)*line(circle,0.135,aa);
    let warm = select(AQUA, AMBER, p.y<0.0);
    color += warm*(0.12*line(zone+0.25,0.06,aa)+0.45*line(edge.x-0.37,0.026,aa));
    let inset = vec2f(max(0.0,abs(p.x)-game.bounds.w),p.y+b.y);
    color += AMBER*0.5*exp(-length(inset)*1.23);
    color *= 0.69+0.31*smoothstep(0.0,1.1,lane);
    return color;
}

fn ceiling(p: vec2f, aa: f32) -> vec3f {
    let beam = repeat_dist(p.y,3.0);
    let strip = abs(abs(p.x)-3.8);
    let panel = max(strip-0.42,abs(beam-0.75)-0.55);
    let base = vec3f(0.035,0.052,0.08)*(0.65+0.35*smoothstep(0.0,0.17,beam));
    return base + LAMP*(4.0*(1.0-smoothstep(-aa,aa,panel)) + 0.27*exp(-2.3*max(panel,0.0)))
                + AQUA*0.8*line(abs(p.x)-6.7,0.04,aa);
}

fn walls(p: vec3f, aa: f32) -> vec3f {
    let side = abs(p.x) >= game.bounds.x-0.0002;
    let x = select(p.x,p.z,side);
    let y = p.y;
    let accent = select(AMBER,AQUA,select(p.z,p.x,side)>0.0);
    let frame = repeat_dist(x, 2.0);
    let seam = min(frame,repeat_dist(y,1.45));
    var color = vec3f(0.048,0.073,0.106)*(0.85+0.2*cos(x*PI));
    color *= 1.0-0.68*line(seam,0.013,aa);
    color *= 0.7+0.3*smoothstep(0.0,0.66,y);
    // Clerestory glazing with a dusk skyline and dark mullions.
    if y > 3.85 && y < 6.25 {
        let h = (y-3.85)/2.4;
        let sky = mix(vec3f(1.7,0.67,0.32),vec3f(0.12,0.27,0.58),pow(h,0.66));
        let ridge = 0.16+0.11*sin(x*0.8)+0.05*sin(2.9*x)+0.025*sin(6.3*x);
        let city = 0.065+0.12*fract(sin(floor(x*4.0)*23.1)*89.0);
        color = mix(vec3f(0.24,0.21,0.32),sky,smoothstep(ridge-0.004,ridge+0.004,h));
        color = mix(vec3f(0.045,0.065,0.113),color,smoothstep(city-0.002,city+0.002,h));
        color *= 1.0-0.96*line(frame,0.042,aa);
    }
    color += LAMP*0.17*exp(-abs(y-3.8)*4.0);
    color += accent*(2.6*line(y-0.22,0.032,aa)+0.19*exp(-abs(y-0.22)*4.6));
    color += accent*0.6*line(y-3.46,0.023,aa);
    if side {
        let slat = line(frame-0.26,0.055,aa)*line(y-1.84,1.17,aa);
        color += accent*0.38*slat;
        color += accent*0.17*line(abs(y-1.8)-0.53*fract(1.6*x),0.07,aa)*line(x,1.23,aa);
    } else if p.z > 0.0 {
        let frame_edge = max(abs(x)-game.bounds.w, y-game.status.x);
        color += AQUA*(3.5*line(frame_edge,0.065,aa)+0.38*exp(-abs(frame_edge)*4.6));
    } else if p.z < 0.0 {
        let goal = max(abs(x)-game.bounds.w, y-game.status.x);
        let net = min(repeat_dist(x+y,0.34),repeat_dist(x-y,0.34));
        if goal<0.0 {
            color = vec3f(0.009,0.013,0.023)+vec3f(0.07,0.055,0.043)*line(net,0.011,aa);
        }
        color += AMBER*(3.6*line(goal,0.065,aa)+0.54*exp(-abs(goal)*4.3));
        if abs(x) > 2.8 && abs(x) < 5.9 {
            let arrow = repeat_dist(abs(x)-abs(y-1.46)*0.68,0.79);
            color += AMBER*0.85*line(arrow,0.105,aa)*line(y-1.46,0.63,aa);
        }
        for(var k=0; k<3; k++){
            let r = length(vec2f(x-0.43*f32(k-1),y-3.16));
            color += AMBER*select(line(r-0.084,0.019,aa),2.7*line(r,0.108,aa),f32(k)<game.status.y);
        }
    }
    return color;
}

fn room(p: vec3f, aa: f32) -> vec3f {
    if p.y<0.0002 { return deck(p.xz,aa)+spill(p,vec3f(0,1,0),0.0,MAX_BALLS); }
    if p.y>game.bounds.y-0.0002 { return ceiling(p.xz,aa)+spill(p,vec3f(0,-1,0),0.0,MAX_BALLS); }
    let n = select(vec3f(0,0,-sign(p.z)),vec3f(-sign(p.x),0,0),abs(p.x)>=game.bounds.x-0.0002);
    return walls(p,aa)+spill(p,n,0.0,MAX_BALLS);
}
