// Run the shipped game in a simulated DOM. WebGPU commands are stubbed.
import {readFileSync} from 'node:fs';
import {runInNewContext} from 'node:vm';
import assert from 'node:assert/strict';

const read = name => readFileSync(new URL('../docs/' + name, import.meta.url));
const html = read('index.html').toString();
const noop = () => {};
function setup(mode,{touch=false,dpr=1}={}) {
  const elements = {};
  for (const [tag,id] of html.matchAll(/<[^>]+ id="([^"]+)"[^>]*>/g)) {
    assert.ok(!elements[id], 'duplicate id ' + id);
    elements[id] = {
      inert:tag.includes(' inert'), setAttribute:noop,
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

  const state = {elements, requests:0, files:[]};
  const listeners = {};
  const document = {
    getElementById:id => elements[id],
    addEventListener:(event,cb) => { listeners[event] = cb; },
    exitPointerLock() {
      this.pointerLockElement = null;
      listeners.pointerlockchange();
    }
  };
  court.requestPointerLock = async () => {
    if (mode === 'denied') throw Error('blocked');
    document.pointerLockElement = court;
    listeners.pointerlockchange();
  };
  state.document = document;
  const device = {
    limits:{maxTextureDimension2D:8192},
    lost:new Promise(resolve => { state.lose = resolve; }),
    addEventListener:noop, createTexture:() => ({createView:noop}), createSampler:noop, createShaderModule:noop, createBuffer:noop, createBindGroup:noop,
    createRenderPipelineAsync:async () => ({getBindGroupLayout:noop}),
    queue:{
      writeTexture({mipLevel},data,layout,size) {
        if (mipLevel !== undefined) {
          const side = 256 >> mipLevel;
          assert.equal(data.length,side*side);
          assert.equal(layout.bytesPerRow,side);
          assert.deepEqual([...size],[side,side]);
          state.mips = (state.mips ?? 0) + 1;
          return;
        }
        if (layout.bytesPerRow === 8*128) {
          assert.equal(data.length,8*128**3);
          assert.deepEqual([...size],[128,128,128]);
          state.cloud = true;
          return;
        }
        assert.equal(data.length,3*128**3);
        assert.equal(layout.bytesPerRow,128);
        assert.equal(size[2],384);
      },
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
    window:{isSecureContext:true,WebAssembly,devicePixelRatio:dpr,addEventListener:noop,
      matchMedia:query => ({
        matches:query === '(pointer: coarse) and (hover: none)' ? touch : mode === 'reduced',
        addEventListener:noop
      })},
    location:{protocol:mode === 'local' ? 'file:' : 'https:'},
    document,
    navigator:{gpu:mode === 'unsupported' ? null : gpu},
    fetch:async name => {
      state.requests++;
      state.files.push(name);
      return {ok:true,arrayBuffer:async () => read(name)};
    },
    GPUTextureUsage:{TEXTURE_BINDING:4,COPY_DST:2},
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
  const {launch,fallback,cover,player,comparison} = state.elements;
  if (!launch.hidden) await launch.onclick();
  assert.ok(player.hidden && !fallback.hidden && !cover.hidden && !comparison.hidden, mode);
  assert.equal(state.requests,0);
}

const reduced = setup('reduced');
await reduced.visible(true);
assert.equal(reduced.requests,0);
await reduced.elements.launch.onclick({pointerType:'touch'});
assert.equal(reduced.requests,5);
assert.ok(reduced.cloud);
assert.deepEqual(reduced.files,['arena.wasm','models/stanford-bunny.cloud','models/stanford-bunny.sdf','models/roman.sdf','models/bust.sdf']);
assert.ok(!reduced.document.pointerLockElement);

const denied = setup('denied');
const preview = denied.visible(true);
await Promise.all([preview,denied.elements.launch.onclick()]);
assert.equal(denied.requests,5);
assert.ok(denied.elements.cover.hidden && !denied.document.pointerLockElement);
denied.tick(10);
const drag = {pointerId:2,button:0,clientX:30,clientY:30};
denied.elements.court.onpointerdown(drag);
denied.elements.court.onpointermove({...drag,clientX:100});
denied.elements.court.onpointerup(drag);
denied.tick(30);
assert.notEqual(denied.frame[4],0);

// Only the drawing buffer is scaled. Panel input stays in CSS pixels.
const mobile = setup('supported',{touch:true,dpr:3});
const {court:phone,depth:bounces} = mobile.elements;
phone.clientWidth = 390;
phone.clientHeight = 700;
await mobile.visible(true);
mobile.tick(1);
assert.deepEqual([phone.width,phone.height],[585,1050]);
assert.deepEqual([...mobile.frame.slice(-4,-2)],[585,1050]);
assert.equal(mobile.frame[14],24);
assert.equal(bounces.valueAsNumber,4);
const tap = {pointerType:'touch',pointerId:1,button:0};
await mobile.elements.launch.onclick(tap);
mobile.elements.settings.onclick(tap);
const end = {...tap,clientX:195+176*390/768,clientY:350+250*390/768};
phone.onpointerdown(end);
phone.onpointerup(end);
mobile.elements.settings.onclick(tap);
bounces.value = '64';
bounces.oninput();
mobile.tick(20);
assert.equal(mobile.frame[14],256);
assert.equal(mobile.frame[22],64);
mobile.elements['close-game'].onclick();
phone.clientWidth = 700;
phone.clientHeight = 390;
await mobile.elements.launch.onclick(tap);
mobile.tick(40);
assert.deepEqual([phone.width,phone.height],[1050,585]);
assert.equal(mobile.frame[14],256);
assert.equal(mobile.frame[22],64);

mobile.elements.secondary.onclick();
mobile.elements.gallery.onclick(tap);
mobile.tick(60);
assert.equal(mobile.mips,9);
assert.equal(mobile.elements.texture.textContent,'Texture on');
assert.equal(mobile.elements.subject.textContent,'Bunny');
mobile.elements.subject.onclick();
mobile.elements.texture.onclick();
mobile.tick(70);
assert.equal(mobile.elements.texture.textContent,'Texture off');
assert.equal(mobile.elements.subject.textContent,'Marcus');
assert.equal(mobile.frame.at(-1),4);
assert.equal(mobile.elements.secondary.textContent,'Secondary 4');
assert.ok(mobile.frame[2] > 27 && mobile.frame[6] > 0);
mobile.elements.gallery.onclick(tap);
mobile.tick(80);
assert.ok(mobile.frame[2] < 9);

const lowDpr = setup('reduced',{touch:true,dpr:1});
await lowDpr.visible(true);
await lowDpr.elements.launch.onclick(tap);
lowDpr.tick(1);
assert.equal(lowDpr.elements.court.width,1024);
assert.equal(lowDpr.frame[14],24);
assert.equal(lowDpr.frame[22],4);

const state = setup('supported',{dpr:2});
const {launch,fallback,court,cover,settings,depth,cadence} = state.elements;
assert.equal(state.requests,0);
await state.visible(true);
assert.ok(!cover.hidden && state.elements.player.inert && !state.elements.motion.hidden);
state.tick(1);
assert.equal(state.frame[14],96);
assert.deepEqual([court.width,court.height],[2048,1536]);
assert.ok(!state.document.pointerLockElement);
state.elements.motion.onclick();
assert.equal(state.tick,null);
state.elements.motion.onclick();
assert.ok(state.tick);
await launch.onclick();
assert.ok(cover.hidden && fallback.hidden && !state.elements.player.inert);
assert.equal(state.document.pointerLockElement,court);
court.onmousemove({movementX:20,movementY:0});
for (let t=10; t<=510; t+=20) state.tick(t);
assert.notEqual(state.frame[4],0);
court.onkeydown({code:'Escape',type:'keydown',preventDefault:noop});
assert.ok(!state.document.pointerLockElement && cover.hidden);
const click = {button:0,pointerId:3,clientX:50,clientY:100,pointerType:'mouse'};
court.onpointerdown(click);
court.onpointerup(click);
assert.equal(state.document.pointerLockElement,court);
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
  assert.ok(!state.document.pointerLockElement);
  const e = {pointerId:1,button:0,clientX:x,clientY:y};
  court.onpointerdown(e);
  court.onpointerup(e);
  state.tick(540);
  assert.equal(depth.valueAsNumber,limit);
  settings.onclick();
  assert.equal(state.document.pointerLockElement,court);
}
state.visible(false);
assert.ok(!state.document.pointerLockElement);
assert.equal(state.tick,null);
state.visible(true);
state.tick(4000);
assert.equal(cadence.textContent,'');
state.elements['close-game'].onclick();
assert.ok(!cover.hidden && !state.elements.player.hidden && state.elements.player.inert);
await launch.onclick();
assert.equal(state.requests,5);
state.lose('simulated device loss');
await new Promise(resolve => setImmediate(resolve));
assert.ok(!fallback.hidden && !cover.hidden && state.elements.player.hidden);
assert.ok(!state.document.pointerLockElement);
console.log('Header preview, mobile defaults and scaling, pointer lock, drag, fallbacks, frame pacing, sliders, pause and device loss passed');
