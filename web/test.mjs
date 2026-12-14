// Exercise the published Rust/Wasm game without a browser or GPU.
import {readFileSync} from "node:fs";
import assert from "node:assert/strict";
const read = path => readFileSync(new URL("../" + path, import.meta.url));
const {instance: {exports: g}} = await WebAssembly.instantiate(read("docs/arena.wasm"));
function frame(dt = 0) {
  const p = g.draw(dt, 768, 768);
  return new Float32Array(g.memory.buffer, p, g.frame_len()/4).slice();
}
const ptr = g.shader();
const shader = new TextDecoder().decode(new Uint8Array(g.memory.buffer, ptr, g.shader_len()));
for (const file of ["gpu/screen","game/court","shared/segments","game/lights","game/balls","game/gallery","game/clouds","game/mirrors","game/panel"]) {
  assert.ok(shader.includes(read("src/" + file + ".wgsl").toString()), file);
}
const data = read('docs/models/stanford-bunny.sdf');
assert.equal(data.length,g.field_size()**3);
const fieldPtr = g.field_ptr();
new Uint8Array(g.memory.buffer,fieldPtr,data.length).set(data);
assert.equal(g.field_count(),3);
for (const [index, name] of ['roman','bust'].entries()) {
  const field = read('docs/models/'+name+'.sdf');
  assert.equal(field.length,data.length);
  new Uint8Array(g.memory.buffer,fieldPtr+(index+1)*data.length,data.length).set(field);
}
const cloud = read('docs/models/stanford-bunny.cloud');
const input = g.cloud_input(cloud.length);
new Uint8Array(g.memory.buffer,input,cloud.length).set(cloud);
const dense = g.cloud_decode();
assert.ok(dense);
assert.ok(new Uint8Array(g.memory.buffer,dense,8*data.length).some(x=>x!==0));
g.cloud_release();
g.cloud_input(1);
assert.equal(g.cloud_decode(),0);
g.cloud_release();
const start = frame();
// Replacing the atlas must invalidate previously scanned model bounds.
const replacement = new Uint8Array(data.length).fill(255);
replacement[0] = 128;
new Uint8Array(g.memory.buffer,g.field_ptr(),data.length).set(replacement);
const changed = new Uint32Array(frame().buffer);
assert.ok(new Uint32Array(start.buffer).some((word,i) => word !== changed[i]));
new Uint8Array(g.memory.buffer,g.field_ptr(),data.length).set(data);
assert.deepEqual(frame(),start);
g.key(16,1);
assert.equal(g.subject(),1);
const roman = frame();
assert.notDeepEqual(roman,start);
g.key(16,1);
assert.equal(g.subject(),2);
assert.notDeepEqual(frame(),roman);
g.key(16,1);
assert.deepEqual(frame(),start);
assert.equal(g.textured(),1);
g.key(15,1); // T
assert.equal(g.textured(),0);
// Compare bits because a packed object mask can be a NaN as a float.
const original = new Uint32Array(start.buffer);
assert.equal(new Uint32Array(frame().buffer).filter((v,i) => v!==original[i]).length,1);
g.key(15,0);
assert.equal(g.textured(),0);
g.key(15,1);
assert.deepEqual(frame(),start);
for (const expected of [4,6,2]) {
  g.key(14,1); // B
  assert.equal(g.secondary_limit(),expected);
  assert.equal(frame().at(-1),expected);
}
g.key(13,1); // J
assert.ok(frame()[2] > 27);
g.key(13,1);
assert.deepEqual(frame(),start);
assert.equal(start[14],96);
assert.equal(start[19],256);
assert.equal(start[22],6);
assert.equal(start[23],64);
for (const [width,height] of [[960,540],[375,730]]) {
  const p = g.draw(0,width,height);
  const data = new Float32Array(g.memory.buffer,p,g.frame_len()/4);
  assert.equal(data[3],Math.min(width,height));
  assert.deepEqual([...data.slice(-4,-2)],[width,height]);
}
g.set_bounces(0);
assert.equal(frame()[22],1);
assert.equal(frame().at(-1),1);
g.set_bounces(72);
assert.equal(frame()[22],64);
g.set_bounces(6);
g.key(9,1); // Space
for (let i=0;i<12;i++) frame(0.1);
assert.equal(g.score(),1);
g.key(12,1); // R
assert.deepEqual(frame(),start);
g.key(2,1); // S
for (let i=0;i<10;i++) frame(0.1);
g.release();
assert.ok(frame()[2] > start[10]);
g.key(10,1); // M
assert.equal(frame()[20],1);
g.panel(1);
assert.equal(g.pointer(560,540,1),1);
g.pointer(560,540,0);
g.pointer(560,634,1);
g.pointer(560,634,0);
assert.equal(frame()[22],64);
assert.equal(frame()[14],256);
assert.deepEqual(frame(0.1),frame());
assert.equal(g.pointer(476,698,1),0);
assert.equal(frame()[15],0);
console.log("Wasm gameplay, shader parity, controls and settings passed");
