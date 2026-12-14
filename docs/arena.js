// The Rust module owns the game, uniform layout and shader. The page owns
// input and presentation. The preview and the game share a canvas and simulation.
(() => {
  const el = id => document.getElementById(id);
  const canvas = el('court'), player = el('player'), launch = el('launch');
  const cover = el('cover'), motion = el('motion'), label = el('play-label');
  const reduced = window.matchMedia('(prefers-reduced-motion: reduce)');
  let loading, paused = reduced.matches;
  const keys = ['KeyW','KeyA','KeyS','KeyD','ArrowUp','ArrowLeft','ArrowDown',
    'ArrowRight','ShiftLeft','Space','KeyM','KeyN','KeyR','KeyJ','KeyB','KeyT','KeyV'];
  let game, render, dragging, frame = 0, last = 0, panel = false;
  const depth = el('depth'), cadence = el('cadence');
  let visible = false, sampleStart = 0, intervals = 0;
  function notice(text) {
    el('notice').textContent = text;
    el('fallback').hidden = !text;
  }
  if (location.protocol === 'file:' || !window.isSecureContext) {
    notice('Play over HTTPS or localhost to enable WebGPU.');
    return;
  }
  if (!navigator.gpu || !window.WebAssembly) {
    notice('The live arena requires WebGPU and WebAssembly.');
    return;
  }

  notice('');

  async function init() {
    const adapter = await navigator.gpu.requestAdapter();
    if (!adapter) throw new Error('No WebGPU adapter available');
    const [response,cloudFile,...models] = await Promise.all([
      fetch('arena.wasm'),fetch('models/stanford-bunny.cloud'),fetch('models/stanford-bunny.sdf'),fetch('models/roman.sdf'),fetch('models/bust.sdf')
    ]);
    if (!cloudFile.ok) throw new Error('Missing cloud volume');
    if (models.some(m => !m.ok)) throw new Error('Missing gallery distance field');
    if (!response.ok) throw new Error('Missing arena.wasm');
    const {instance} = await WebAssembly.instantiate(await response.arrayBuffer());
    const g = instance.exports;
    // Choose once for both preview and play. Rotating or resuming keeps user settings.
    const touch = window.matchMedia('(pointer: coarse) and (hover: none)').matches;
    const pixelRatioCap = touch ? 1.5 : Infinity;
    if (touch) {
      g.set_balls(24);
      g.set_bounces(4);
    }
    const bytes = (ptr, len) => new Uint8Array(g.memory.buffer, ptr, len);
    const source = new TextDecoder().decode(bytes(g.shader(), g.shader_len()));
    const context = canvas.getContext('webgpu');
    if (!context) throw new Error('No WebGPU canvas');
    // No timestamp-query dependency. The HUD reports browser frame pacing.
    const device = await adapter.requestDevice();
    const format = navigator.gpu.getPreferredCanvasFormat();
    const srgb = format + '-srgb';
    const module = device.createShaderModule({code:source});
    const pipeline = await device.createRenderPipelineAsync({
      layout:'auto', vertex:{module,entryPoint:'screen'},
      fragment:{module,entryPoint:'show',targets:[{format:srgb}]}
    });
    const buffer = device.createBuffer({
      size:g.frame_len(),usage:GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST
    });
    const size = g.field_size();
    if (g.field_count() !== models.length) throw new Error('Wrong number of gallery models');
    const fields = await Promise.all(models.map(m => m.arrayBuffer()));
    const field = bytes(g.field_ptr(),size**3 * models.length);
    fields.forEach((data,i) => {
      if (data.byteLength !== size**3) throw new Error('Invalid gallery volume size');
      field.set(new Uint8Array(data),i*size**3);
    });
    const volume = device.createTexture({
      dimension:'3d', size:[size,size,size*models.length], format:'r8unorm',
      usage:GPUTextureUsage.TEXTURE_BINDING | GPUTextureUsage.COPY_DST
    });
    device.queue.writeTexture({texture:volume},field,{bytesPerRow:size,rowsPerImage:size},[size,size,size*models.length]);
    const cloud = device.createTexture({
      dimension:'3d', size:[size,size,size], format:'rgba16float',
      usage:GPUTextureUsage.TEXTURE_BINDING | GPUTextureUsage.COPY_DST
    });
    const packed = new Uint8Array(await cloudFile.arrayBuffer());
    if (packed.length < size**3/8 || packed.length > size**3*8 + size**3/8) {
      throw new Error('Invalid cloud file size');
    }
    bytes(g.cloud_input(packed.length),packed.length).set(packed);
    const cloudPtr = g.cloud_decode();
    if (!cloudPtr) throw new Error('Invalid cloud volume');
    device.queue.writeTexture({texture:cloud},bytes(cloudPtr,size**3*8),
      {bytesPerRow:size*8,rowsPerImage:size},[size,size,size]);
    g.cloud_release();
    const sampler = device.createSampler({minFilter:'linear',magFilter:'linear'});
    const edge = g.tile_size(), levels = g.tile_levels();
    const tile = device.createTexture({
      size:[edge,edge],format:'r8unorm',mipLevelCount:levels,
      usage:GPUTextureUsage.TEXTURE_BINDING | GPUTextureUsage.COPY_DST
    });
    let ptr = g.tile_ptr();
    for (let mipLevel=0; mipLevel<levels; mipLevel++) {
      const w = edge >> mipLevel;
      device.queue.writeTexture({texture:tile,mipLevel},bytes(ptr,w*w),{bytesPerRow:w},[w,w]);
      ptr += w*w;
    }
    const tiled = device.createSampler({
      addressModeU:'repeat',addressModeV:'repeat',minFilter:'linear',magFilter:'linear',mipmapFilter:'linear'
    });
    const group = device.createBindGroup({
      layout:pipeline.getBindGroupLayout(0), entries:[
        {binding:0,resource:{buffer}}, {binding:1,resource:volume.createView()}, {binding:2,resource:sampler},
        {binding:3,resource:tile.createView()}, {binding:4,resource:tiled}, {binding:5,resource:cloud.createView()}
      ]
    });
    context.configure({device,format,viewFormats:[srgb],alphaMode:'opaque'});
    device.lost.then(info => { if (g === game) fail(info); });
    device.addEventListener('uncapturederror', e => { if (g === game) fail(e.error); });
    game = g;
    render = dt => {
      const w = canvas.clientWidth || 1, h = canvas.clientHeight || 1;
      const scale = Math.min(window.devicePixelRatio, pixelRatioCap,
        device.limits.maxTextureDimension2D / Math.max(w,h));
      const width = Math.max(1,Math.round(w*scale)), height = Math.max(1,Math.round(h*scale));
      if (canvas.width !== width) canvas.width = width;
      if (canvas.height !== height) canvas.height = height;
      const uniforms = bytes(g.draw(dt,width,height),g.frame_len());
      // frame.rs stores the live limit and its maximum in game.mirrors.zw.
      const [limit,maximum] = new Float32Array(uniforms.buffer,uniforms.byteOffset + 22*4,2);
      if (depth.max !== String(maximum)) depth.max = maximum;
      if (depth.valueAsNumber !== limit) depth.value = limit;
      if (el('depth-value').textContent !== String(limit)) el('depth-value').textContent = limit;
      const secondary = 'Secondary ' + g.secondary_limit();
      if (el('secondary').textContent !== secondary) el('secondary').textContent = secondary;
      const subject = ['Bunny','Marcus','Selene'][g.subject()];
      if (el('subject').textContent !== subject) el('subject').textContent = subject;
      const texture = g.textured() ? 'Texture on' : 'Texture off';
      if (el('texture').textContent !== texture) el('texture').textContent = texture;
      device.queue.writeBuffer(buffer,0,uniforms);
      const encoder = device.createCommandEncoder();
      const pass = encoder.beginRenderPass({colorAttachments:[{
        view:context.getCurrentTexture().createView({format:srgb}),
        loadOp:'clear',clearValue:[0,0,0,1],storeOp:'store'
      }]});
      pass.setPipeline(pipeline);
      pass.setBindGroup(0,group);
      pass.draw(3);
      pass.end();
      device.queue.submit([encoder.finish()]);
      const score = g.score() === 3 ? 'Clear! 3 / 3' : 'Gold ' + g.score() + ' / 3';
      if (el('score').textContent !== score) el('score').textContent = score;
    };
  }

  function focus() { canvas.focus({preventScroll:true}); }
  const locked = () => document.pointerLockElement === canvas;
  function unlock() {
    if (locked()) document.exitPointerLock();
  }
  function capture(event) {
    if (!canvas.requestPointerLock || locked() || event?.pointerType === 'touch') return;
    // Browsers can deny a lock, especially after async startup. Drag still works.
    try { canvas.requestPointerLock()?.catch(()=>{}); } catch {}
  }
  document.addEventListener('pointerlockchange', () => {
    dragging = null;
    if (locked() && (panel || !cover.hidden || document.hidden || !visible)) unlock();
  });
  function release() {
    dragging = null;
    game?.release();
    last = sampleStart = intervals = 0;
    cadence.textContent = '';
  }
  function settings(open,event) {
    release();
    panel = open;
    if (open) cadence.textContent = 'Paused';
    game.panel(open);
    el('settings').textContent = open ? 'Resume' : 'Settings';
    canvas.style.cursor = open ? 'pointer' : 'crosshair';
    focus();
    if (open) unlock();
    else capture(event);
    request();
  }
  function stop() {
    unlock();
    release();
    cancelAnimationFrame(frame);
    frame = 0;
  }
  function request() {
    if (visible && render && !player.hidden && !document.hidden && !frame) {
      frame = requestAnimationFrame(tick);
    }
  }
  function tick(now) {
    frame = 0;
    if (!visible || player.hidden || document.hidden) return;
    try { render(last ? (now-last)/1000 : 0); } catch (e) { fail(e); return; }
    if (!cover.hidden) {
      if (!paused) {
        last = now;
        request();
      }
      return;
    }
    if (panel) return;
    if (!last) sampleStart = now;
    else intervals++;
    if (now - sampleStart >= 500) {
      const ms = (now - sampleStart) / intervals;
      cadence.textContent = Math.round(1000/ms) + ' fps · ' + ms.toFixed(1) + ' ms/frame';
      sampleStart = now;
      intervals = 0;
    }
    last = now;
    request();
  }
  function pausePreview(value) {
    paused = value;
    motion.textContent = paused ? 'Resume preview' : 'Pause preview';
    motion.setAttribute('aria-pressed',String(paused));
    if (paused) stop();
    else request();
  }
  function close() {
    if (document.fullscreenElement === player) document.exitFullscreen().catch(()=>{});
    player.classList.remove('expanded');
    stop();
    panel = false;
    game?.panel(false);
    player.inert = true;
    cover.hidden = false;
    label.textContent = 'Resume arena';
    // Leave the current match frozen behind the title until the player returns.
    motion.hidden = true;
    paused = true;
    request();
    launch.focus({preventScroll:true});
  }
  function fail(error) {
    console.warn('Arena unavailable',error);
    if (cover.hidden) close();
    stop();
    game = render = undefined;
    player.hidden = motion.hidden = el('mission').hidden = true;
    paused = true;
    label.textContent = 'Retry arena';
    notice('WebGPU playback is unavailable. You can still compare both recorded views.');
  }
  async function start(play,event) {
    // A click during shader compilation joins the in-flight preview request.
    if (play) {
      launch.disabled = true;
      label.textContent = 'Loading…';
    }
    try {
      if (!render) {
        loading ??= init().catch(fail).finally(() => { loading = null; });
        await loading;
      }
      if (!render) return;
      player.hidden = false;
      if (play) {
        notice('');
        el('mission').hidden = false;
        cover.hidden = true;
        player.inert = false;
        settings(false,event);
        player.scrollIntoView({block:'start'});
      } else if (!cover.hidden) {
        motion.hidden = false;
        pausePreview(reduced.matches);
        request();
      }
    } finally {
      if (play) launch.disabled = false;
    }
  }

  launch.hidden = el('mission').hidden = false;
  launch.onclick = e => start(true,e);
  motion.onclick = () => pausePreview(!paused);
  reduced.addEventListener('change', e => {
    if (e.matches && !cover.hidden) pausePreview(true);
  });
  depth.oninput = () => { game.set_bounces(depth.valueAsNumber); request(); };
  depth.onpointerup = focus;
  for (const [id,key] of [['secondary','KeyB'],['texture','KeyT'],['subject','KeyV']]) {
    el(id).onclick = () => {
      game.key(keys.indexOf(key),true);
      focus();
      request();
    };
  }
  el('gallery').onclick = e => {
    if (panel) settings(false,e);
    game.key(keys.indexOf('KeyJ'),true);
    focus();
    capture(e);
    request();
  };
  el('close-game').onclick = close;
  el('settings').onclick = e => settings(!panel,e);
  el('expand').onclick = async () => {
    if (document.fullscreenElement === player) await document.exitFullscreen();
    else if (player.classList.contains('expanded')) player.classList.remove('expanded');
    else {
      try { await player.requestFullscreen(); }
      catch { player.classList.add('expanded'); }
    }
    resize();
    focus();
  };
  function resize() {
    el('expand').textContent = document.fullscreenElement === player ||
      player.classList.contains('expanded') ? 'Shrink' : 'Fullscreen';
    request();
  }
  document.addEventListener('fullscreenchange',resize);
  window.addEventListener('resize',resize);
  window.addEventListener('blur',() => { unlock(); release(); });
  function updateVisibility() {
    if (!visible || document.hidden) stop();
    else if (!render && !paused && !loading) return start(false);
    else request();
  }
  document.addEventListener('visibilitychange',updateVisibility);
  canvas.onblur = release;
  new IntersectionObserver(entries => {
    visible = entries[entries.length-1].isIntersecting;
    return updateVisibility();
  }).observe(el('stage'));

  function input(e) {
    if (e.altKey || e.metaKey || e.ctrlKey || (e.shiftKey && e.code==='Tab')) return;
    const down = e.type === 'keydown';
    const index = keys.indexOf(e.code);
    if (index < 0 && !['Tab','Escape','Enter'].includes(e.code)) return;
    e.preventDefault();
    if (e.repeat) return;
    if (index >= 0) { game.key(index,down); request(); }
    else if (down && e.code === 'Escape') {
      if (locked()) unlock();
      else if (panel) settings(false,e);
      else close();
    } else if (down) settings(!panel,e);
  }
  canvas.onkeydown = canvas.onkeyup = input;

  function point(e,button) {
    const r = canvas.getBoundingClientRect();
    // Match the centered 768-unit square used by the WGSL panel.
    const scale = 768 / Math.min(r.width,r.height);
    const open = game.pointer(384 + (e.clientX-r.left-r.width/2)*scale,
      384 + (e.clientY-r.top-r.height/2)*scale,button);
    if (!open) settings(false,e);
    request();
  }
  canvas.onmousemove = e => {
    if (locked() && !panel && cover.hidden) game.look(e.movementX,e.movementY);
  };
  canvas.onmousedown = e => {
    if (locked() && !panel && cover.hidden && e.button === 0) game.key(keys.indexOf('Space'),true);
  };
  canvas.onpointerdown = e => {
    if (e.button !== 0 || dragging || locked()) return;
    focus();
    canvas.setPointerCapture(e.pointerId);
    dragging = {id:e.pointerId,x:e.clientX,y:e.clientY,distance:0};
    if (panel) point(e,1);
  };
  canvas.onpointermove = e => {
    if (panel) { point(e,-1); return; }
    if (dragging?.id !== e.pointerId) return;
    const dx=e.clientX-dragging.x, dy=e.clientY-dragging.y;
    dragging.x=e.clientX;
    dragging.y=e.clientY;
    dragging.distance += Math.hypot(dx,dy);
    const scale=920/Math.min(canvas.clientWidth,canvas.clientHeight);
    game.look(dx*scale,dy*scale);
  };
  canvas.onpointerup = e => {
    if (dragging?.id !== e.pointerId) return;
    if (panel) point(e,0);
    else if (dragging.distance < 5) {
      game.key(keys.indexOf('Space'),true);
      capture(e);
    }
    dragging=null;
  };
  canvas.onpointercancel = release;
  for (const button of el('pad').children) {
    const index=keys.indexOf(button.dataset.key);
    button.onpointerdown = e => {
      e.preventDefault();
      focus();
      button.setPointerCapture(e.pointerId);
      if (!panel) game.key(index,true);
    };
    button.onlostpointercapture = () => game?.key(index,false);
    button.oncontextmenu = e => e.preventDefault();
  }
})();
