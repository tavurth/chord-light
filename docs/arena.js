// The Rust module owns the game, uniform layout and shader. The page owns
// input and presentation. A visitor reading the paper pays no GPU cost.
(() => {
  const el = id => document.getElementById(id);
  const canvas = el('court'), player = el('player'), launch = el('launch');
  const keys = ['KeyW','KeyA','KeyS','KeyD','ArrowUp','ArrowLeft','ArrowDown',
    'ArrowRight','ShiftLeft','Space','KeyM','KeyN','KeyR'];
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
    const response = await fetch('arena.wasm');
    if (!response.ok) throw new Error('Missing arena.wasm');
    const {instance} = await WebAssembly.instantiate(await response.arrayBuffer());
    const g = instance.exports;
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
    const group = device.createBindGroup({
      layout:pipeline.getBindGroupLayout(0), entries:[{binding:0, resource:{buffer}}]
    });
    context.configure({device,format,viewFormats:[srgb],alphaMode:'opaque'});
    device.lost.then(info => { if (g === game) fail(info); });
    device.addEventListener('uncapturederror', e => { if (g === game) fail(e.error); });
    game = g;
    render = dt => {
      const w = canvas.clientWidth || 1, h = canvas.clientHeight || 1;
      const scale = Math.min(window.devicePixelRatio, device.limits.maxTextureDimension2D / Math.max(w,h));
      const width = Math.max(1,Math.round(w*scale)), height = Math.max(1,Math.round(h*scale));
      if (canvas.width !== width) canvas.width = width;
      if (canvas.height !== height) canvas.height = height;
      const uniforms = bytes(g.draw(dt,width,height),g.frame_len());
      // frame.rs stores the live limit and its maximum in game.mirrors.zw.
      const [limit,maximum] = new Float32Array(uniforms.buffer,uniforms.byteOffset + 22*4,2);
      if (depth.max !== String(maximum)) depth.max = maximum;
      if (depth.valueAsNumber !== limit) depth.value = limit;
      if (el('depth-value').textContent !== String(limit)) el('depth-value').textContent = limit;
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
  function release() {
    dragging = null;
    game?.release();
    last = sampleStart = intervals = 0;
    cadence.textContent = '';
  }
  function settings(open) {
    release();
    panel = open;
    if (open) cadence.textContent = 'Paused';
    game.panel(open);
    el('settings').textContent = open ? 'Resume' : 'Settings';
    canvas.style.cursor = open ? 'pointer' : 'crosshair';
    focus();
    request();
  }
  function request() {
    if (visible && !player.hidden && !document.hidden && !frame) frame = requestAnimationFrame(tick);
  }
  function tick(now) {
    frame = 0;
    if (!visible || player.hidden || document.hidden) return;
    try { render(last ? (now-last)/1000 : 0); } catch (e) { fail(e); return; }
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
  function close() {
    if (document.fullscreenElement === player) document.exitFullscreen().catch(()=>{});
    player.classList.remove('expanded');
    release();
    cancelAnimationFrame(frame);
    frame = 0;
    player.hidden = true;
    el('cover').hidden = false;
    launch.hidden = false;
    launch.textContent = '▶  Resume arena';
    launch.focus({preventScroll:true});
  }
  function fail(error) {
    console.warn('Arena unavailable',error);
    close();
    game = render = undefined;
    launch.textContent = 'Retry arena';
    notice('WebGPU playback is unavailable. You can still compare both recorded views.');
  }

  launch.hidden = false;
  launch.onclick = async () => {
    launch.disabled = true;
    launch.textContent = 'Loading…';
    try {
      if (!render) await init();
      notice('');
      el('cover').hidden = true;
      player.hidden = false;
      settings(false);
      player.scrollIntoView({block:'start'});
    } catch (error) { fail(error); }
    finally { launch.disabled = false; }
  };
  depth.oninput = () => { game.set_bounces(depth.valueAsNumber); request(); };
  depth.onpointerup = focus;
  el('close-game').onclick = close;
  el('settings').onclick = () => settings(!panel);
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
  window.addEventListener('blur',release);
  document.addEventListener('visibilitychange',()=>{ release(); request(); });
  canvas.onblur = release;
  new IntersectionObserver(entries => {
    visible = entries[entries.length-1].isIntersecting;
    if (visible) request();
    else {
      release();
      cancelAnimationFrame(frame);
      frame = 0;
    }
  }).observe(canvas);

  function input(e) {
    if (e.altKey || e.metaKey || e.ctrlKey || (e.shiftKey && e.code==='Tab')) return;
    const down = e.type === 'keydown';
    const index = keys.indexOf(e.code);
    if (index < 0 && !['Tab','Escape','Enter'].includes(e.code)) return;
    e.preventDefault();
    if (e.repeat) return;
    if (index >= 0) { game.key(index,down); request(); }
    else if (down && e.code === 'Escape') {
      if (panel) settings(false);
      else close();
    } else if (down) settings(!panel);
  }
  canvas.onkeydown = canvas.onkeyup = input;

  function point(e,button) {
    const r = canvas.getBoundingClientRect();
    // Match the centered 768-unit square used by the WGSL panel.
    const scale = 768 / Math.min(r.width,r.height);
    const open = game.pointer(384 + (e.clientX-r.left-r.width/2)*scale,
      384 + (e.clientY-r.top-r.height/2)*scale,button);
    if (!open) settings(false);
    request();
  }
  canvas.onpointerdown = e => {
    if (e.button !== 0 || dragging) return;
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
    else if (dragging.distance < 5) game.key(keys.indexOf('Space'),true);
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
