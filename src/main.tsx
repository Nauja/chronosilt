import React, { useEffect, useRef, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { Badge, Button, Col, Form, Modal, Navbar, OverlayTrigger, Row, Tooltip } from 'react-bootstrap';
import 'bootstrap/dist/css/bootstrap.min.css';
import './styles.scss';
import { WebGLFieldRenderer, type RenderBounds } from './webglRenderer';
import { SandAudio, type SandMetrics } from './sandAudio';

const M = 90, DT = .016, V0 = .28, LOOK = .018, ETA = .35, SIGMA = .15;
// Steering-rate cap (rad/s): keeps the turning radius V0 / MAX_TURN at 2.5 grid cells or more.
const MAX_TURN = .4 * M * V0;
// Most simulation steps run in one frame; beyond this, a slow or backgrounded tab drops time instead of catching up.
const MAX_STEPS = 5;
// Chimes: an agent collides when it meets a trail of at least HIT_STRENGTH at more than HIT_ANGLE radians.
// Hits within COLLISION_RADIUS of a collision that is still going (last hit under COLLISION_QUIET seconds ago) belong to it and stay silent.
const HIT_STRENGTH = .25, HIT_ANGLE = .9, COLLISION_RADIUS = .15, COLLISION_QUIET = .6;
// An agent that plays a chime glows, fading over this many seconds (about the length of the chime).
const GLOW_SECONDS = 1.2;
type Collision = { x: number; y: number; last: number };
type Agent = { x: number; y: number; psi: number; trail: [number, number][]; colliding?: boolean; glow?: number };
type Preset = 'Spontaneous Whirlpools' | 'Braided Highway' | 'Twin Vortices' | 'Radial Burst';
type Viewport = RenderBounds;
const wrap = (value: number, size = 1) => ((value % size) + size) % size;
const gaussian = () => { let u = 0, v = 0; while (!u) u = Math.random(); while (!v) v = Math.random(); return Math.sqrt(-2 * Math.log(u)) * Math.cos(2 * Math.PI * v); };

function viewportFor(width: number, height: number): Viewport {
  const cssWidth = Math.max(1, width), cssHeight = Math.max(1, height), scale = Math.min(1, cssWidth / 700, cssHeight / 700);
  const worldWidth = cssWidth / (700 * scale), worldHeight = cssHeight / (700 * scale);
  return { width: worldWidth, height: worldHeight, cols: Math.max(1, Math.round(worldWidth * M)), rows: Math.max(1, Math.round(worldHeight * M)) };
}

function makeAgents(count: number, preset: Preset, bounds: Viewport): Agent[] {
  return Array.from({ length: count }, (_, i) => {
    let x = Math.random() * bounds.width, y = Math.random() * bounds.height, psi = Math.random() * Math.PI * 2;
    if (preset === 'Braided Highway') {
      const top = i % 2 === 0; x = Math.random() * bounds.width; y = (top ? .43 : .57) * bounds.height + (Math.random() - .5) * .05; psi = (top ? 0 : Math.PI) + (Math.random() - .5) * .25;
    } else if (preset === 'Twin Vortices') {
      const left = i % 2 === 0, cx = (left ? .34 : .66) * bounds.width, cy = bounds.height * .5, a = Math.random() * Math.PI * 2, r = .04 + Math.random() * .14;
      x = wrap(cx + Math.cos(a) * r, bounds.width); y = wrap(cy + Math.sin(a) * r, bounds.height); psi = left ? a + Math.PI * .5 : a - Math.PI * .5;
    } else if (preset === 'Radial Burst') {
      const a = i / count * Math.PI * 2 + (Math.random() - .5) * .1, r = Math.random() * .03;
      x = bounds.width * .5 + Math.cos(a) * r; y = bounds.height * .5 + Math.sin(a) * r; psi = a;
    }
    return { x, y, psi, trail: [] };
  });
}

function measureSand(field: Float32Array, bounds: Viewport): SandMetrics {
  const { cols, rows, width, height } = bounds, count = cols * rows;
  let energy = 0, curlAbs = 0, curlSigned = 0, north = 0, east = 0, south = 0, west = 0;
  for (let y = 0; y < rows; y++) for (let x = 0; x < cols; x++) {
    const i = (y * cols + x) * 2, mx = field[i], my = field[i + 1];
    energy += mx * mx + my * my; north += Math.max(0, -my); east += Math.max(0, mx); south += Math.max(0, my); west += Math.max(0, -mx);
    const left = (y * cols + wrap(x - 1, cols)) * 2 + 1, right = (y * cols + wrap(x + 1, cols)) * 2 + 1;
    const up = (wrap(y - 1, rows) * cols + x) * 2, down = (wrap(y + 1, rows) * cols + x) * 2;
    const curl = .5 * (cols / width * (field[right] - field[left]) - rows / height * (field[down] - field[up]));
    curlAbs += Math.abs(curl); curlSigned += curl;
  }
  const meanCurl = curlAbs / count;
  return { energy: energy / count, quadrants: [north, east, south, west].map(v => Math.min(1, v * 4 / count)) as SandMetrics['quadrants'], curl: 1 - Math.exp(-meanCurl / 8), curlBias: curlAbs ? curlSigned / curlAbs : 0 };
}

function App() {
  const canvas = useRef<HTMLCanvasElement>(null), canvasStage = useRef<HTMLElement>(null), field = useRef(new Float32Array(M * M * 2)), agents = useRef<Agent[]>([]), raf = useRef(0);
  const bounds = useRef<Viewport>(viewportFor(700, 700));
  const brush = useRef<{ down: boolean; x: number; y: number; time: number } | null>(null);
  const [playing, setPlaying] = useState(true), [preset, setPreset] = useState<Preset>('Spontaneous Whirlpools'), [tool, setTool] = useState('Stir Vortex'), [brushSize, setBrushSize] = useState(5);
  const [omega, setOmega] = useState(.55), [alpha, setAlpha] = useState(4.5), [decay, setDecay] = useState(.988), [count, setCount] = useState(350), [fps, setFps] = useState(0);
  const [soundEnabled, setSoundEnabled] = useState(false), [soundError, setSoundError] = useState(false);
  const [showAbout, setShowAbout] = useState(false);
  const [canvasFullscreen, setCanvasFullscreen] = useState(false);
  const [sandMetrics, setSandMetrics] = useState<SandMetrics>({ energy: 0, quadrants: [0, 0, 0, 0], curl: 0, curlBias: 0 });
  const settings = useRef({ playing, omega, alpha, decay }); settings.current = { playing, omega, alpha, decay };
  const audio = useRef<SandAudio | null>(null), metricsRef = useRef(sandMetrics);
  const soundPreference = useRef(soundEnabled); soundPreference.current = soundEnabled;

  useEffect(() => {
    const syncFullscreen = () => setCanvasFullscreen(document.fullscreenElement === canvasStage.current);
    document.addEventListener('fullscreenchange', syncFullscreen);
    return () => document.removeEventListener('fullscreenchange', syncFullscreen);
  }, []);

  const resizeSimulation = (next: Viewport) => {
    const previous = bounds.current;
    if (next.cols !== previous.cols || next.rows !== previous.rows || next.width !== previous.width || next.height !== previous.height) {
      const offsetX = (next.width - previous.width) * .5, offsetY = (next.height - previous.height) * .5;
      const resized = new Float32Array(next.cols * next.rows * 2);
      for (let y = 0; y < next.rows; y++) for (let x = 0; x < next.cols; x++) {
        const wx = (x + .5) / next.cols * next.width - offsetX, wy = (y + .5) / next.rows * next.height - offsetY;
        if (wx < 0 || wx >= previous.width || wy < 0 || wy >= previous.height) continue;
        const ox = Math.min(previous.cols - 1, Math.floor(wx / previous.width * previous.cols)), oy = Math.min(previous.rows - 1, Math.floor(wy / previous.height * previous.rows));
        const from = (oy * previous.cols + ox) * 2, to = (y * next.cols + x) * 2; resized[to] = field.current[from]; resized[to + 1] = field.current[from + 1];
      }
      field.current = resized;
      for (const agent of agents.current) {
        agent.x = wrap(agent.x + offsetX, next.width); agent.y = wrap(agent.y + offsetY, next.height);
        for (const point of agent.trail) { point[0] = wrap(point[0] + offsetX, next.width); point[1] = wrap(point[1] + offsetY, next.height); }
      }
    }
    bounds.current = next;
  };
  const syncCanvasSize = (el: HTMLCanvasElement, renderer: WebGLFieldRenderer | null) => {
    const rect = el.getBoundingClientRect();
    const next = renderer ? renderer.resize() : (() => {
      const dpr = Math.min(window.devicePixelRatio || 1, 1), viewport = viewportFor(rect.width, rect.height);
      el.width = Math.max(1, Math.round(rect.width * dpr)); el.height = Math.max(1, Math.round(rect.height * dpr)); return viewport;
    })();
    resizeSimulation(next);
  };
  const init = (nextPreset = preset, nextCount = count) => {
    if (canvas.current) { const rect = canvas.current.getBoundingClientRect(); resizeSimulation(viewportFor(rect.width, rect.height)); }
    field.current.fill(0); agents.current = makeAgents(nextCount, nextPreset, bounds.current);
  };
  useEffect(() => { init(preset, count); }, [preset]);

  useEffect(() => {
    const el = canvas.current; if (!el) return;
    let renderer: WebGLFieldRenderer | null = null;
    try { renderer = new WebGLFieldRenderer(el); } catch (error) { console.error('WebGL renderer failed to initialize:', error); renderer = null; }
    const ctx = renderer ? null : el.getContext('2d', { alpha: false });
    if (!renderer && !ctx) return;
    let alive = true, frameCount = 0, fpsTime = 0, metricFrame = 0, simTime = 0, lastTime: number | null = null, accumulator = 0;
    let collisions: Collision[] = [];
    syncCanvasSize(el, renderer);
    const onResize = () => syncCanvasSize(el, renderer);
    const resumeAudioIfActive = () => {
      if (!document.hidden && document.hasFocus() && settings.current.playing && soundPreference.current && audio.current) {
        void audio.current.start().then(() => audio.current?.update(metricsRef.current)).catch(() => setSoundError(true));
      }
    };
    const suspendAudio = () => { void audio.current?.pause(); };
    const onVisibilityChange = () => {
      if (document.hidden) suspendAudio(); else resumeAudioIfActive();
    };
    window.addEventListener('resize', onResize);
    window.addEventListener('blur', suspendAudio);
    window.addEventListener('focus', resumeAudioIfActive);
    document.addEventListener('visibilitychange', onVisibilityChange);

    // Per-cell heading sums and agent counts for the current step's deposits.
    let depositSum = new Float32Array(0), depositCount = new Uint32Array(0);
    const touched: number[] = [];

    const collide = (agent: Agent, strength: number) => {
      const b = bounds.current, { x, y } = agent;
      let known = false;
      for (const c of collisions) {
        const dx = Math.abs(x - c.x), dy = Math.abs(y - c.y);
        if (Math.hypot(Math.min(dx, b.width - dx), Math.min(dy, b.height - dy)) < COLLISION_RADIUS) { c.last = simTime; known = true; }
      }
      if (known) return;
      collisions.push({ x, y, last: simTime });
      if (audio.current?.pluckSpatial(x / b.width, y / b.height, strength)) agent.glow = 1;
    };

    const step = () => {
      const f = field.current, b = bounds.current, noiseScale = SIGMA * Math.sqrt(DT);
      if (depositSum.length !== f.length) { depositSum = new Float32Array(f.length); depositCount = new Uint32Array(f.length / 2); }
      // Agents update simultaneously: all of them read the same field, and deposits are only applied after this loop.
      simTime += DT;
      collisions = collisions.filter(c => simTime - c.last < COLLISION_QUIET);
      for (const a of agents.current) {
        if (a.glow) a.glow = Math.max(0, a.glow - DT / GLOW_SECONDS);
        const hx = Math.cos(a.psi), hy = Math.sin(a.psi), px = wrap(a.x + LOOK * hx, b.width), py = wrap(a.y + LOOK * hy, b.height);
        const gx = px / b.width * b.cols - .5, gy = py / b.height * b.rows - .5, x0 = Math.floor(gx), y0 = Math.floor(gy), fx = gx - x0, fy = gy - y0;
        const ix0 = wrap(x0, b.cols), ix1 = wrap(x0 + 1, b.cols), iy0 = wrap(y0, b.rows), iy1 = wrap(y0 + 1, b.rows);
        const k00 = (iy0 * b.cols + ix0) * 2, k10 = (iy0 * b.cols + ix1) * 2, k01 = (iy1 * b.cols + ix0) * 2, k11 = (iy1 * b.cols + ix1) * 2;
        const w00 = (1 - fx) * (1 - fy), w10 = fx * (1 - fy), w01 = (1 - fx) * fy, w11 = fx * fy;
        const sx = f[k00] * w00 + f[k10] * w10 + f[k01] * w01 + f[k11] * w11, sy = f[k00 + 1] * w00 + f[k10 + 1] * w10 + f[k01 + 1] * w01 + f[k11 + 1] * w11;
        const mag = Math.hypot(sx, sy), noise = gaussian() * noiseScale;
        if (mag > 1e-4) {
          const dp = Math.atan2(hx * sy - hy * sx, hx * sx + hy * sy);
          a.psi += Math.max(-MAX_TURN, Math.min(MAX_TURN, settings.current.alpha * mag * dp)) * DT + noise;
          const angle = Math.abs(dp);
          if (mag > HIT_STRENGTH && angle > HIT_ANGLE) { if (!a.colliding) { a.colliding = true; collide(a, mag * angle / Math.PI); } }
          else if (angle < HIT_ANGLE * .4) a.colliding = false;
        } else a.psi += noise;
        a.psi = Math.atan2(Math.sin(a.psi), Math.cos(a.psi));
        const nhx = Math.cos(a.psi), nhy = Math.sin(a.psi), nextX = a.x + V0 * nhx * DT, nextY = a.y + V0 * nhy * DT;
        if (nextX < 0 || nextX >= b.width || nextY < 0 || nextY >= b.height) a.trail.length = 0;
        else { a.trail.push([a.x, a.y]); if (a.trail.length > 4) a.trail.shift(); }
        a.x = wrap(nextX, b.width); a.y = wrap(nextY, b.height);
        const cell = Math.floor(a.y / b.height * b.rows) * b.cols + Math.floor(a.x / b.width * b.cols);
        if (depositCount[cell]++ === 0) touched.push(cell);
        depositSum[cell * 2] += nhx; depositSum[cell * 2 + 1] += nhy;
      }
      // n agents in a cell deposit their mean heading with the strength of n successive deposits, whatever their order.
      for (const cell of touched) {
        const k = cell * 2, n = depositCount[cell], rate = 1 - (1 - ETA) ** n;
        f[k] += rate * (depositSum[k] / n - f[k]); f[k + 1] += rate * (depositSum[k + 1] / n - f[k + 1]);
        const mm = Math.hypot(f[k], f[k + 1]); if (mm > 1) { f[k] /= mm; f[k + 1] /= mm; }
        depositSum[k] = 0; depositSum[k + 1] = 0; depositCount[cell] = 0;
      }
      touched.length = 0;
      const c = Math.cos(settings.current.omega * DT), s = Math.sin(settings.current.omega * DT), fade = settings.current.decay;
      for (let k = 0; k < f.length; k += 2) { const x = f[k], y = f[k + 1], rx = fade * (x * c - y * s), ry = fade * (x * s + y * c); if (rx * rx + ry * ry < 1e-6) { f[k] = 0; f[k + 1] = 0; } else { f[k] = rx; f[k + 1] = ry; } }
    };

    const drawFallback = (w: number, h: number) => {
      if (!ctx) return;
      const b = bounds.current, cellW = w / b.cols, cellH = h / b.rows;
      ctx.fillStyle = '#06080f'; ctx.fillRect(0, 0, w, h); ctx.lineWidth = Math.max(1, w / 700 * 1.4);
      for (let y = 0; y < b.rows; y++) for (let x = 0; x < b.cols; x++) {
        const k = (y * b.cols + x) * 2, mx = field.current[k], my = field.current[k + 1], strength = Math.hypot(mx, my); if (strength < .03) continue;
        const angle = Math.atan2(my, mx), hue = ((angle * 180 / Math.PI) + 360) % 360, half = cellW * .46 * Math.min(1, strength * 1.2), cx = (x + .5) * cellW, cy = (y + .5) * cellH;
        ctx.strokeStyle = `hsla(${hue},85%,58%,${strength * .78})`; ctx.beginPath(); ctx.moveTo(cx - Math.cos(angle) * half, cy - Math.sin(angle) * half); ctx.lineTo(cx + Math.cos(angle) * half, cy + Math.sin(angle) * half); ctx.stroke();
      }
      const wakes = new Path2D(), sparks = new Path2D();
      for (const a of agents.current) { const points = a.trail; if (points.length) { wakes.moveTo(points[0][0] / b.width * w, points[0][1] / b.height * h); for (let i = 1; i < points.length; i++) wakes.lineTo(points[i][0] / b.width * w, points[i][1] / b.height * h); wakes.lineTo(a.x / b.width * w, a.y / b.height * h); } const x = a.x / b.width * w, y = a.y / b.height * h; sparks.moveTo(x + 1.8, y); sparks.arc(x, y, 1.8, 0, Math.PI * 2); }
      ctx.globalCompositeOperation = 'lighter'; ctx.strokeStyle = 'rgba(251,191,36,.28)'; ctx.lineWidth = 1.5; ctx.stroke(wakes); ctx.fillStyle = '#fffbeb'; ctx.fill(sparks);
      for (const a of agents.current) if (a.glow) {
        const x = a.x / b.width * w, y = a.y / b.height * h, radius = 6 + 14 * a.glow, light = ctx.createRadialGradient(x, y, 0, x, y, radius);
        light.addColorStop(0, `rgba(255,225,150,${a.glow})`); light.addColorStop(1, 'rgba(251,160,33,0)'); ctx.fillStyle = light; ctx.fillRect(x - radius, y - radius, radius * 2, radius * 2);
      }
     
      ctx.globalCompositeOperation = 'source-over';
    };
    const draw = (time: number) => {
      if (!alive) return;
      const elapsed = lastTime === null ? 0 : Math.max(0, (time - lastTime) / 1000);
      lastTime = time;
      if (settings.current.playing) {
        // Fixed DT steps driven by real time, so speed does not depend on the display refresh rate.
        accumulator = Math.min(accumulator + elapsed, MAX_STEPS * DT);
        while (accumulator >= DT) { step(); accumulator -= DT; }
        frameCount++; if (time - fpsTime > 1000) { setFps(frameCount); frameCount = 0; fpsTime = time; }
      } else accumulator = 0;
      if (metricFrame++ % 6 === 0) { const next = measureSand(field.current, bounds.current); metricsRef.current = next; setSandMetrics(next); audio.current?.update(next); }
      if (renderer) renderer.draw(field.current, agents.current, bounds.current); else drawFallback(el.width, el.height);
      raf.current = requestAnimationFrame(draw);
    };
    raf.current = requestAnimationFrame(draw);
    return () => { alive = false; cancelAnimationFrame(raf.current); window.removeEventListener('resize', onResize); window.removeEventListener('blur', suspendAudio); window.removeEventListener('focus', resumeAudioIfActive); document.removeEventListener('visibilitychange', onVisibilityChange); };
  }, []);

  const point = (e: React.PointerEvent<HTMLCanvasElement>) => { const r = e.currentTarget.getBoundingClientRect(), b = bounds.current; return [((e.clientX - r.left) / r.width) * b.width, ((e.clientY - r.top) / r.height) * b.height] as const; };
  const resizeAgents = (n: number) => { setCount(n); while (agents.current.length < n) agents.current.push({ x: Math.random() * bounds.current.width, y: Math.random() * bounds.current.height, psi: Math.random() * Math.PI * 2, trail: [] }); agents.current.length = n; };
  const toggleSound = async () => {
    if (soundEnabled) { await audio.current?.pause(); setSoundEnabled(false); return; }
    try {
      if (!audio.current) audio.current = new SandAudio(`${import.meta.env.BASE_URL}gyre-drone.wav`);
      if (playing && !document.hidden) { await audio.current.start(); audio.current.update(metricsRef.current); }
      setSoundError(false); setSoundEnabled(true);
    } catch { setSoundError(true); }
  };
  const toggleCanvasFullscreen = async () => {
    if (document.fullscreenElement) await document.exitFullscreen();
    else await canvasStage.current?.requestFullscreen();
  };
  const toggleSimulation = () => {
    const shouldPlay = !playing;
    setPlaying(shouldPlay);
    if (!soundEnabled || !audio.current) return;
    if (shouldPlay && !document.hidden) void audio.current.start().then(() => audio.current?.update(metricsRef.current)).catch(() => setSoundError(true));
    else void audio.current.pause();
  };
  const paint = (x: number, y: number, dx: number, dy: number, speed = 0) => {
    const b = bounds.current;
    if (tool === 'Spawn Agents') { const dir = Math.hypot(dx, dy) > 1e-4 ? Math.atan2(dy, dx) : Math.random() * Math.PI * 2; for (let i = 0; i < 4; i++) agents.current.push({ x: wrap(x + (Math.random() - .5) * .02, b.width), y: wrap(y + (Math.random() - .5) * .02, b.height), psi: dir + (Math.random() - .5) * .4, trail: [] }); if (agents.current.length > 900) agents.current.splice(0, agents.current.length - 900); return; }
    audio.current?.brush(speed, x / b.width);
    const cu = Math.floor(x / b.width * b.cols), cv = Math.floor(y / b.height * b.rows), radius = brushSize, impulseX = dx / b.width * 18, impulseY = dy / b.height * 18, f = field.current;
    for (let dv = -radius; dv <= radius; dv++) for (let du = -radius; du <= radius; du++) { const dist = Math.hypot(du, dv); if (dist === 0 || dist > radius) continue; const u = wrap(cu + du, b.cols), v = wrap(cv + dv, b.rows), k = (v * b.cols + u) * 2; let tx = -dv / dist + impulseX, ty = du / dist + impulseY; const tLen = Math.hypot(tx, ty) || 1, strength = (1 - dist / (radius + 1)) * .65; let vx = f[k] + tx / tLen * strength, vy = f[k + 1] + ty / tLen * strength; const vLen = Math.hypot(vx, vy); if (vLen > 1) { vx /= vLen; vy /= vLen; } f[k] = vx; f[k + 1] = vy; }
  };
  const onDown = (e: React.PointerEvent<HTMLCanvasElement>) => { e.currentTarget.setPointerCapture(e.pointerId); const [x, y] = point(e); brush.current = { down: true, x, y, time: e.timeStamp }; paint(x, y, 0, 0); };
  const onMove = (e: React.PointerEvent<HTMLCanvasElement>) => { const active = brush.current; if (!active?.down) return; const [x, y] = point(e), b = bounds.current; let dx = x - active.x, dy = y - active.y; if (dx > b.width * .5) dx -= b.width; if (dx < -b.width * .5) dx += b.width; if (dy > b.height * .5) dy -= b.height; if (dy < -b.height * .5) dy += b.height; const elapsed = Math.max(.008, (e.timeStamp - active.time) / 1000), speed = Math.hypot(dx / b.width, dy / b.height) / elapsed; paint(x, y, dx, dy, speed); active.x = x; active.y = y; active.time = e.timeStamp; };
  const endBrush = () => { if (!brush.current) return; audio.current?.brush(0, brush.current.x / bounds.current.width); brush.current.down = false; };
  const settingHelp = (text: string) => <OverlayTrigger placement="top" delay={{ show: 250, hide: 100 }} overlay={<Tooltip className="setting-tooltip">{text}</Tooltip>}><button type="button" className="setting-help" aria-label={`Setting help: ${text}`}>?</button></OverlayTrigger>;
  const settingId = (label: string) => label.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '');
  const settingLabel = (label: string, tip: string) => <div className="setting-label-row"><Form.Label htmlFor={settingId(label)}>{label}</Form.Label>{settingHelp(tip)}</div>;
  const slider = (label: string, tip: string, value: number, min: number, max: number, step: number, set: (n: number) => void, display: string) => <Form.Group className="control-group slider-control"><div className="d-flex justify-content-between align-items-baseline">{settingLabel(label, tip)}<span className="value">{display}</span></div><Form.Range id={settingId(label)} min={min} max={max} step={step} value={value} onChange={e => set(+e.target.value)} /><div className="range-labels"><span>{min}</span><span>{max}</span></div></Form.Group>;

  return <main className="container-fluid p-0 app-shell">
    <Navbar expand="md" className="sim-navbar px-3">
      <Navbar.Brand className="brand"><span className="brand-mark">◌</span><h1 className="brand-name">CHRONO <b>SILT</b></h1><span className="brand-tagline">EPHEMERAL MEMORY SAND</span></Navbar.Brand>
      <Navbar.Toggle className="nav-menu-toggle" aria-controls="chrono-navbar-links" aria-label="Toggle navigation"><span className="menu-icon"><i></i><i></i><i></i></span></Navbar.Toggle>
      <Navbar.Collapse id="chrono-navbar-links">
      <div className="status ms-auto"><span className="fps-counter">{fps || 60} FPS</span><Button className="audio-toggle" onClick={toggleSound} aria-label={soundError ? 'Audio unavailable' : soundEnabled ? 'Mute sound' : 'Enable sound'} title={soundError ? 'Audio unavailable' : soundEnabled ? 'Mute sound' : 'Enable sound'}><svg width="18" height="18" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true">{soundEnabled ? <><path d="M11.536 14.01A8.47 8.47 0 0 0 14.026 8a8.47 8.47 0 0 0-2.49-6.01l-.708.707A7.48 7.48 0 0 1 13.025 8c0 2.071-.84 3.946-2.197 5.303z"/><path d="M10.121 12.596A6.48 6.48 0 0 0 12.025 8a6.48 6.48 0 0 0-1.904-4.596l-.707.707A5.48 5.48 0 0 1 11.025 8a5.48 5.48 0 0 1-1.61 3.89z"/><path d="M8.707 11.182A4.5 4.5 0 0 0 10.025 8a4.5 4.5 0 0 0-1.318-3.182L8 5.525A3.5 3.5 0 0 1 9.025 8 3.5 3.5 0 0 1 8 10.475zM6.717 3.55A.5.5 0 0 1 7 4v8a.5.5 0 0 1-.812.39L3.825 10.5H1.5A.5.5 0 0 1 1 10V6a.5.5 0 0 1 .5-.5h2.325l2.363-1.89a.5.5 0 0 1 .529-.06"/></> : <path d="M6.717 3.55A.5.5 0 0 1 7 4v8a.5.5 0 0 1-.812.39L3.825 10.5H1.5A.5.5 0 0 1 1 10V6a.5.5 0 0 1 .5-.5h2.325l2.363-1.89a.5.5 0 0 1 .529-.06m7.137 2.096a.5.5 0 0 1 0 .708L12.207 8l1.647 1.646a.5.5 0 0 1-.708.708L11.5 8.707l-1.646 1.647a.5.5 0 0 1-.708-.708L10.793 8 9.146 6.354a.5.5 0 1 1 .708-.708L11.5 7.293l1.646-1.647a.5.5 0 0 1 .708 0"/>}</svg></Button><Button className="fullscreen-toggle" onClick={toggleCanvasFullscreen} aria-label={canvasFullscreen ? 'Exit canvas fullscreen' : 'Make canvas fullscreen'} title={canvasFullscreen ? 'Exit canvas fullscreen' : 'Make canvas fullscreen'}><svg width="17" height="17" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true">{canvasFullscreen ? <path d="M1 6V1h5v1H2v4H1zm9-5h5v5h-1V2h-4V1zM1 10h1v4h4v1H1v-5zm13 4v-4h1v5h-5v-1h4z"/> : <path d="M1 1h5v1H2v4H1V1zm9 0h5v5h-1V2h-4V1zM1 10h1v4h4v1H1v-5zm13 0h1v5h-5v-1h4v-4z"/>}</svg></Button><Button variant="link" className="nav-text-link" onClick={() => setShowAbout(true)}>About</Button><a className="repo-link" href={`${import.meta.env.BASE_URL}research-paper.pdf`}>Research Paper</a><a className="repo-link" href="https://github.com/Nauja/chronosilt" target="_blank" rel="noreferrer"><svg className="bi bi-github" width="16" height="16" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"><path d="M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38 0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.58 1.23.82.72 1.21 1.87.87 2.33.66.07-.52.28-.87.51-1.07-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82.64-.18 1.32-.27 2-.27s1.36.09 2 .27c1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38A8.01 8.01 0 0 0 16 8c0-4.42-3.58-8-8-8"/></svg><span>Nauja/chronosilt</span></a></div>
      </Navbar.Collapse>
    </Navbar>
    <Row className="g-0 simulation-layout">
      <Col xs={12} lg={10} className="canvas-column">
        <section ref={canvasStage} className="canvas-stage">
          <canvas ref={canvas} onPointerDown={onDown} onPointerMove={onMove} onPointerUp={endBrush} onPointerCancel={endBrush} />
          <Button className="audio-toggle canvas-audio-toggle" onClick={toggleSound} aria-label={soundError ? 'Audio unavailable' : soundEnabled ? 'Mute sound' : 'Enable sound'} title={soundError ? 'Audio unavailable' : soundEnabled ? 'Mute sound' : 'Enable sound'}><svg width="18" height="18" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true">{soundEnabled ? <><path d="M11.536 14.01A8.47 8.47 0 0 0 14.026 8a8.47 8.47 0 0 0-2.49-6.01l-.708.707A7.48 7.48 0 0 1 13.025 8c0 2.071-.84 3.946-2.197 5.303z"/><path d="M10.121 12.596A6.48 6.48 0 0 0 12.025 8a6.48 6.48 0 0 0-1.904-4.596l-.707.707A5.48 5.48 0 0 1 11.025 8a5.48 5.48 0 0 1-1.61 3.89z"/><path d="M8.707 11.182A4.5 4.5 0 0 0 10.025 8a4.5 4.5 0 0 0-1.318-3.182L8 5.525A3.5 3.5 0 0 1 9.025 8 3.5 3.5 0 0 1 8 10.475zM6.717 3.55A.5.5 0 0 1 7 4v8a.5.5 0 0 1-.812.39L3.825 10.5H1.5A.5.5 0 0 1 1 10V6a.5.5 0 0 1 .5-.5h2.325l2.363-1.89a.5.5 0 0 1 .529-.06"/></> : <path d="M6.717 3.55A.5.5 0 0 1 7 4v8a.5.5 0 0 1-.812.39L3.825 10.5H1.5A.5.5 0 0 1 1 10V6a.5.5 0 0 1 .5-.5h2.325l2.363-1.89a.5.5 0 0 1 .529-.06m7.137 2.096a.5.5 0 0 1 0 .708L12.207 8l1.647 1.646a.5.5 0 0 1-.708.708L11.5 8.707l-1.646 1.647a.5.5 0 0 1-.708-.708L10.793 8 9.146 6.354a.5.5 0 1 1 .708-.708L11.5 7.293l1.646-1.647a.5.5 0 0 1 .708 0"/>}</svg></Button><Button className="fullscreen-toggle canvas-fullscreen-toggle" onClick={toggleCanvasFullscreen} aria-label={canvasFullscreen ? 'Exit canvas fullscreen' : 'Make canvas fullscreen'} title={canvasFullscreen ? 'Exit canvas fullscreen' : 'Make canvas fullscreen'}><svg width="17" height="17" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true">{canvasFullscreen ? <path d="M1 6V1h5v1H2v4H1zm9-5h5v5h-1V2h-4V1zM1 10h1v4h4v1H1v-5zm13 4v-4h1v5h-5v-1h4z"/> : <path d="M1 1h5v1H2v4H1V1zm9 0h5v5h-1V2h-4V1zM1 10h1v4h4v1H1v-5zm13 0h1v5h-5v-1h4v-4z"/>}</svg></Button>

        </section>
      </Col>
      <Col xs={12} lg={2} className="settings-column">
        <aside className="sidebar">
          <div className="sidebar-heading"><h2>Simulation</h2></div>
          <Form.Group className="control-group"><Form.Label htmlFor="preset">Preset</Form.Label><Form.Select id="preset" value={preset} onChange={e => setPreset(e.target.value as Preset)}>{['Spontaneous Whirlpools', 'Braided Highway', 'Twin Vortices', 'Radial Burst'].map(x => <option key={x}>{x}</option>)}</Form.Select></Form.Group>
          <div className="button-row"><Button className="play-button" onClick={toggleSimulation}><span>{playing ? 'Ⅱ' : '▶'}</span>{playing ? 'Pause' : 'Play'}</Button><Button className="secondary-button" onClick={() => init()}>↻ <span>Reset</span></Button><Button className="secondary-button clear-button" onClick={() => field.current.fill(0)}>⌫ <span>Clear Sand</span></Button></div>
          <Form.Group className="control-group"><Form.Label>Mouse tool</Form.Label><div className="tool-toggle"><button className={tool === 'Stir Vortex' ? 'selected' : ''} onClick={() => setTool('Stir Vortex')}><span>◉</span> Stir</button><button className={tool === 'Spawn Agents' ? 'selected' : ''} onClick={() => setTool('Spawn Agents')}><span>✣</span> Spawn</button></div></Form.Group>
          <Form.Group className="control-group brush-size-control"><div className="d-flex justify-content-between align-items-baseline">{settingLabel('Brush size', 'Sets the radius, in grid cells, of the Stir Vortex brush. This control is inactive while Spawn Agents is selected.')}<span className="value">{brushSize} cells</span></div><Form.Range id="brush-size" min={2} max={12} step={1} value={brushSize} disabled={tool !== 'Stir Vortex'} onChange={e => setBrushSize(+e.target.value)} /><div className="range-labels"><span>2 cells</span><span>12 cells</span></div></Form.Group>
          <div className="section-label physics-label">PHYSICS PARAMETERS</div>
          {slider('Trail Rotation · ω', 'Controls how quickly the sand’s directional memory precesses. Positive values turn clockwise in screen space; negative values turn counterclockwise.', omega, -1.5, 1.5, .05, setOmega, `${omega >= 0 ? '+' : ''}${omega.toFixed(2)}`)}
          {slider('Steering Strength · α', 'Controls how strongly agents turn toward the vector field they sample ahead of themselves.', alpha, .5, 10, .25, setAlpha, alpha.toFixed(2))}
          {slider('Memory Decay · λ', 'Controls how quickly deposited directional traces fade. Higher values preserve trails for longer.', decay, .95, .998, .001, setDecay, decay.toFixed(3))}
          {slider('Agent Count · N', 'Sets the number of moving agents. Changing this value adds or removes agents while keeping the current sand field.', count, 50, 800, 25, resizeAgents, `${count}`)}
        </aside>
      </Col>
    </Row>
    <Modal show={showAbout} onHide={() => setShowAbout(false)} centered dialogClassName="about-modal">
      <Modal.Header closeButton><Modal.Title>About Chrono Silt</Modal.Title></Modal.Header>
      <Modal.Body>
        <p className="about-lead">Ephemeral Memory Sand is a toroidal simulation where moving agents write directional traces into a field that rotates and fades over time.</p>
        <h3>How it works</h3>
        <p>Agents sample the vector field just ahead of their motion, steer toward the local trail, and deposit their new heading into the sand. Memory precesses with Trail Rotation and weakens with Memory Decay, so streams and vortices form, drift, and dissolve.</p>
        <h3>Settings</h3>
        <ul><li><b>Preset:</b> choose spontaneous whirlpools, braided streams, twin vortices, or a radial burst.</li><li><b>Mouse tool:</b> Stir Vortex paints a tangential field, with Brush Size setting its radius; Spawn adds agents along your drag.</li><li><b>Trail Rotation (ω):</b> sets the sand’s turning direction and speed.</li><li><b>Steering Strength (α):</b> controls how strongly agents follow trails.</li><li><b>Memory Decay (λ):</b> controls how quickly traces fade.</li><li><b>Agent Count (N):</b> adds or removes agents while preserving the field.</li></ul>
        <h3>Sound</h3>
        <p>Enable sound from the navbar. Field direction and energy shape the ambient chord; each chime marks a stream of agents running into a trail that crosses its path, with harder collisions ringing louder. Dragging in Stir Vortex mode brings in a wind layer whose brightness and level follow cursor speed.</p>
      </Modal.Body>
    </Modal>
  </main>;
}

createRoot(document.getElementById('root')!).render(<App />);
