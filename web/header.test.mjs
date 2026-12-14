// Run the shipped game in a simulated DOM. WebGPU commands are stubbed.
import {readFileSync} from 'node:fs';
import {runInNewContext} from 'node:vm';
import assert from 'node:assert/strict';

const read = name => readFileSync(new URL('../docs/' + name, import.meta.url));
const html = read('index.html').toString();
const noop = () => {};
function setup(mode) {
  const elements = {};
  for (const [tag,id] of html.matchAll(/<[^>]+ id="([^"]+)"[^>]*>/g)) {
    assert.ok(!elements[id], 'duplicate id ' + id);
    elements[id] = {
      hidden:tag.includes(' hidden'), children:[], style:{}, classList:{remove:noop},
      focus:noop, scrollIntoView:noop, setPointerCapture:noop,
      get valueAsNumber() { return Number(this.value); }
    };
  }
  const {court} = elements;
  court.clientWidth = 1024;
  court.clientHeight = 768;
  court.getBoundingClientRect = () => ({
    width:court.clientWidth, height:court.clientHeight, left:0, top:0
  });
  court.getContext = () => ({
    configure:noop, getCurrentTexture:() => ({createView:noop})
  });

  const state = {elements, requests:0};
  const device = {
    limits:{maxTextureDimension2D:8192},
    lost:new Promise(resolve => { state.lose = resolve; }),
    addEventListener:noop, createShaderModule:noop, createBuffer:noop, createBindGroup:noop,
    createRenderPipelineAsync:async () => ({getBindGroupLayout:noop}),
    queue:{
      writeBuffer(_,offset,data) { state.frame = new Float32Array(data.slice().buffer); },
      submit:noop
    },
    createCommandEncoder:() => ({
      beginRenderPass:() => ({setPipeline:noop,setBindGroup:noop,draw:noop,end:noop}),
      finish:noop
    })
  };
  const gpu = {
    getPreferredCanvasFormat:() => 'bgra8unorm',
    requestAdapter:async () => mode === 'no adapter' ? null : {
      requestDevice:async options => {
        assert.equal(options?.requiredFeatures?.length ?? 0,0);
        return device;
      }
    }
  };
  runInNewContext(read('arena.js').toString(), {
    window:{isSecureContext:true,WebAssembly,devicePixelRatio:1,addEventListener:noop},
    location:{protocol:mode === 'local' ? 'file:' : 'https:'},
    document:{getElementById:id => elements[id],addEventListener:noop},
    navigator:{gpu:mode === 'unsupported' ? null : gpu},
    fetch:async name => {
      state.requests++;
      return {ok:true,arrayBuffer:async () => read(name)};
    },
    GPUBufferUsage:{UNIFORM:64,COPY_DST:8}, TextDecoder, console:{warn:noop},
    IntersectionObserver:class {
      constructor(cb) { state.visible = value => cb([{isIntersecting:value}]); }
      observe() {}
    },
    requestAnimationFrame:cb => { state.tick = cb; return 1; },
    cancelAnimationFrame:() => { state.tick = null; }
  });
  return state;
}

for (const mode of ['unsupported','local','no adapter']) {
  const state = setup(mode);
  const {launch,fallback,cover,player,room} = state.elements;
  if (!launch.hidden) await launch.onclick();
  assert.ok(player.hidden && !fallback.hidden && !cover.hidden && !room.hidden, mode);
  assert.equal(state.requests,0);
}

const state = setup('supported');
const {launch,fallback,court,cover,settings,depth,cadence} = state.elements;
assert.equal(state.requests,0);
await launch.onclick();
assert.ok(cover.hidden && fallback.hidden);
state.visible(true);
for (let t=10; t<=510; t+=20) state.tick(t);
assert.equal(cadence.textContent,'50 fps · 20.0 ms/frame');
assert.equal(depth.valueAsNumber,6);
assert.equal(Number(depth.max),64);
depth.value = '64';
depth.oninput();
state.tick(530);
assert.equal(state.frame[22],64);
for (const [width,height,x,y,limit] of [[1024,768,336,540,1],[768,1024,560,668,64]]) {
  court.clientWidth = width;
  court.clientHeight = height;
  settings.onclick();
  const e = {pointerId:1,button:0,clientX:x,clientY:y};
  court.onpointerdown(e);
  court.onpointerup(e);
  state.tick(540);
  assert.equal(depth.valueAsNumber,limit);
  settings.onclick();
}
state.visible(false);
assert.equal(state.tick,null);
state.visible(true);
state.tick(4000);
assert.equal(cadence.textContent,'');
state.elements['close-game'].onclick();
assert.ok(!cover.hidden && state.elements.player.hidden);
await launch.onclick();
assert.equal(state.requests,1);
state.lose('simulated device loss');
await new Promise(resolve => setImmediate(resolve));
assert.ok(!fallback.hidden && !cover.hidden && state.elements.player.hidden);
console.log('Header startup, fallbacks, frame pacing, sliders, pause and device loss passed');
