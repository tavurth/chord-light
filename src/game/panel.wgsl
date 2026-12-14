// Four-by-six glyphs. Each hex digit describes one row, starting at the top.
fn glyph(p: vec2f, bits: u32, scale: f32) -> f32 {
    let q = vec2i(floor(p/scale));
    if any(q<vec2i(0)) || q.x>=4 || q.y>=6 { return 0.0; }
    return f32((bits >> u32(23-q.x-4*q.y)) & 1u);
}

fn digit(i: u32) -> u32 {
    return array<u32,10>(0x699996u,0x262227u,0xe1168fu,0xe1611eu,0x99f111u,
                        0xf8e11eu,0x68e996u,0xf12244u,0x696996u,0x699716u)[i];
}

fn label(p: vec2f, letters: ptr<function, array<u32,7>>) -> f32 {
    if p.x<0.0 || p.x>=105.0 {return 0.0;}
    let i = u32(p.x/15.0);
    return glyph(p-vec2f(15.0*f32(i),0.0),(*letters)[i],3.0);
}

fn rounded(p: vec2f, size: vec2f, r: f32) -> f32 {
    let q = abs(p)-size+r;
    return 1.0-smoothstep(r-0.6,r+0.6,length(max(q,vec2f(0.0))));
}

fn slider(p: vec2f, bg: vec3f, count: u32, t: f32, accent: vec3f) -> vec3f {
    let x = 208.0+t*352.0;
    let track = rounded(p-vec2f(384,0),vec2f(176,4),4.0);
    var rgb = mix(bg,select(vec3f(0.105,0.16,0.22),accent,p.x<x),track);
    let knob = length(p-vec2f(x,0));
    rgb = mix(rgb,accent,1.0-smoothstep(10.5,11.5,knob));
    rgb = mix(rgb,vec3f(0.9,0.96,1.0),1.0-smoothstep(5.5,6.5,knob));
    if count>=100u { rgb = mix(rgb,accent,glyph(p-vec2f(504,-55),digit(count/100u),4.0)); }
    if count>=10u { rgb = mix(rgb,accent,glyph(p-vec2f(524,-55),digit(count/10u%10u),4.0)); }
    return mix(rgb,accent,glyph(p-vec2f(544,-55),digit(count%10u),4.0));
}

fn panel(p: vec2f, scene: vec3f) -> vec3f {
    let bg = scene*0.78;
    let frame = rounded(p-vec2f(384,601),vec2f(208,143),18.0);
    if frame==0.0 { return bg; }
    let white = vec3f(0.9,0.96,1.0);
    let ink = vec3f(0.009,0.019,0.038);
    var rgb = mix(ink,scene,0.032);
    let pointer = game.pointer.xy;
    let depth = (game.mirrors.z-1.0)/(game.mirrors.w-1.0);
    let count = (game.status.z-game.pointer.z)/(game.pointer.w-game.pointer.z);
    rgb = slider(p-vec2f(0,540),rgb,u32(game.mirrors.z),depth,AMBER);
    rgb = slider(p-vec2f(0,634),rgb,u32(game.status.z),count,AQUA);
    var bounces = array<u32,7>(0xe9e99eu,0x699996u,0x999996u,0x9db999u,0x698896u,0xf8e88fu,0x78611eu);
    rgb = mix(rgb,white,label(p-vec2f(208,488),&bounces));
    var title = array<u32,7>(0xe9e99eu,0x699f99u,0x88888fu,0x88888fu,0x78611eu,0u,0u);
    var shuffle = array<u32,7>(0x78611eu,0x99f999u,0x999996u,0xf8e888u,0xf8e888u,0x88888fu,0xf8e88fu);
    var play = array<u32,7>(0xe99e88u,0x88888fu,0x699f99u,0x999622u,0u,0u,0u);
    rgb = mix(rgb,white,label(p-vec2f(208,582),&title));
    let a = vec2f(292,698);
    let b = vec2f(476,698);
    let half_size = vec2f(84,22);
    let hover_a = rounded(pointer-a,half_size,8.0);
    let hover_b = rounded(pointer-b,half_size,8.0);
    rgb = mix(rgb,vec3f(0.055,0.1,0.16)+0.08*hover_a,rounded(p-a,half_size,8.0));
    rgb = mix(rgb,mix(AQUA,white,hover_b*0.32),rounded(p-b,half_size,8.0));
    rgb = mix(rgb,white,label(p-a+vec2f(51,9),&shuffle));
    rgb = mix(rgb,ink,label(p-b+vec2f(28,9),&play));
    return mix(bg,rgb,frame);
}
