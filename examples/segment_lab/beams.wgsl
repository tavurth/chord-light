// One workgroup owns 64 rays in Morton order. Three unrolled beam levels.
struct Ray { p: vec4f, d: vec4f, span: vec4u }
struct Result { response: vec4f, transmission: f32, samples:u32, mask:u32 }
@group(0) @binding(0) var<storage,read> rays:array<Ray>;
@group(0) @binding(1) var<storage,read_write> output:array<Result>;
@group(0) @binding(2) var field:texture_3d<f32>;
@group(0) @binding(3) var filtering:sampler;
@group(0) @binding(4) var<storage,read> grid:array<u32>;

fn march(index:u32,r:Ray,mask:u32,stride:u32){
    var response=vec4f(0);
    var through=1.0;
    var count=0u;
    var i=r.span.x;
    while i<r.span.y {
        let block=i/stride;
        if (mask & (1u<<block))==0u {i=(block+1u)*stride;continue;}
        let w=min(1.0,r.p.w-f32(i));
        let t=f32(i)+0.5*w;
        let s=textureSampleLevel(field,filtering,r.p.xyz+t*r.d.xyz,0.0)*w;
        let scaled=through*s;
        response+=vec4f(scaled.xyz,scaled.w*t);
        through*=1.-s.w;
        i++;
        count++;
    }
    output[index]=Result(response,through,count,mask);
}

@compute @workgroup_size(64)
fn baseline(@builtin(global_invocation_id) id:vec3u){
    march(id.x,rays[id.x],0xffffffffu,16u);
}
// Control for the same rays with the previously computed masks.
@compute @workgroup_size(64)
fn replay(@builtin(global_invocation_id) id:vec3u){
    march(id.x,rays[id.x],rays[id.x].span.z,16u);
}
struct Beam {p0:vec4f,p1:vec4f,d0:vec4f,d1:vec4f}
var<workgroup> levels:array<Beam,85>;
var<workgroup> root:array<u32,16>;
var<workgroup> masks:array<atomic<u32>,16>;
fn merge(a:Beam,b:Beam)->Beam{
    return Beam(min(a.p0,b.p0),max(a.p1,b.p1),min(a.d0,b.d0),max(a.d1,b.d1));
}
fn gather(i:u32)->Beam{
    return merge(merge(levels[i],levels[i+1]),merge(levels[i+2],levels[i+3]));
}
fn area(a:vec3u,b:vec3u,z:u32)->u32{
    let y0=(z*65u+a.y)*65u;
    let y1=(z*65u+b.y)*65u;
    return (grid[y1+b.x]-grid[y1+a.x])-(grid[y0+b.x]-grid[y0+a.x]);
}
// 0 empty, 1 mixed, 2 covered. Only 0 permits skipping.
fn classify(beam:Beam,j:u32,stride:u32)->u32{
    let start=f32(stride*j);
    let end=min(start+f32(stride),ceil(beam.p1.w));
    if end<=start{return 0u;}
    let lo=beam.p0.xyz+min(beam.d0.xyz*start,beam.d0.xyz*end);
    let hi=beam.p1.xyz+max(beam.d1.xyz*start,beam.d1.xyz*end);
    let a=vec3u(clamp(lo*64.0-0.251,vec3f(0),vec3f(63)));
    let b=vec3u(clamp(hi*64.0+0.251,vec3f(0),vec3f(63)))+1u;
    let count=area(a,b,b.z)-area(a,b,a.z);
    let size=b-a;
    return select(select(1u,2u,count==size.x*size.y*size.z),0u,count==0u);
}
fn build_root(r:Ray,lane:u32){
    levels[lane]=Beam(r.p,r.p,r.d,r.d);
    workgroupBarrier();
    if lane<16u {levels[64u+lane]=gather(4u*lane);}
    workgroupBarrier();
    if lane<4u {levels[80u+lane]=gather(64u+4u*lane);}
    workgroupBarrier();
    if lane==0u {levels[84]=gather(80u);}
    workgroupBarrier();
    if lane<16u {root[lane]=classify(levels[84],lane,16u);}
    workgroupBarrier();
}

var<workgroup> shared_mask:atomic<u32>;
@compute @workgroup_size(64)
fn coarse(@builtin(global_invocation_id) id:vec3u,@builtin(local_invocation_index) lane:u32){
    let r=rays[id.x];
    build_root(r,lane);
    if lane<16u && root[lane]!=0u {atomicOr(&shared_mask,1u<<lane);}
    workgroupBarrier();
    march(id.x,r,atomicLoad(&shared_mask),16u);
}

@compute @workgroup_size(64)
fn beams(@builtin(global_invocation_id) id:vec3u,@builtin(local_invocation_index) lane:u32){
    let r=rays[id.x];
    build_root(r,lane);
    let j=lane%16u;
    let quadrant=lane/16u;
    var state=root[j];
    if state==1u {state=classify(levels[80u+quadrant],j,16u);}
    if state!=0u {
        for(var k=quadrant*4u;k<quadrant*4u+4u;k++){
            if state==2u || classify(levels[64u+k],j,16u)!=0u {atomicOr(&masks[k],1u<<j);}
        }
    }
    workgroupBarrier();
    march(id.x,r,atomicLoad(&masks[lane/4u]),16u);
}

// Predict a sample-index beam from one central ray per 8x8 or 4x4 group.
// The center is extended to cover longer neighbors. No reduction of origins
// or directions, just one barrier before the other lanes read the mask.
var<workgroup> predicted:array<atomic<u32>,4>;
fn predict(index:u32,lane:u32,group_size:u32,center:u32,stride:u32) {
    let r=rays[index];
    let c=rays[index-index%group_size+center];
    let group=lane/group_size;
    let j=lane%group_size;
    let pad=vec3f(2.0/128.0);
    for(var block=j;block<224u/stride;block+=group_size){
        let tube=Beam(vec4f(c.p.xyz-pad,0),vec4f(c.p.xyz+pad,256),c.d,c.d);
        if classify(tube,block,stride)!=0u {atomicOr(&predicted[group],1u<<block);}
    }
    workgroupBarrier();
    let start=r.p.xyz-c.p.xyz;
    let end=start+r.p.w*(r.d.xyz-c.d.xyz);
    let fits=all(max(abs(start),abs(end))<=pad);
    // The high bit is free for reporting misses (cube diagonal < 224 steps).
    let mask=select(0xffffffffu,atomicLoad(&predicted[group]),fits);
    march(index,r,mask,stride);
}
@compute @workgroup_size(64)
fn predict8(@builtin(global_invocation_id) id:vec3u,@builtin(local_invocation_index) lane:u32){
    predict(id.x,lane,64u,15u,16u);
}
@compute @workgroup_size(64)
fn predict4(@builtin(global_invocation_id) id:vec3u,@builtin(local_invocation_index) lane:u32){
    predict(id.x,lane,16u,3u,16u);
}
@compute @workgroup_size(64)
fn fine4(@builtin(global_invocation_id) id:vec3u,@builtin(local_invocation_index) lane:u32){
    predict(id.x,lane,16u,3u,8u);
}
