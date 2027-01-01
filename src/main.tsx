import React, { useEffect, useRef, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { Badge, Button, Col, Form, Modal, Navbar, OverlayTrigger, Row, Tooltip } from 'react-bootstrap';
import 'bootstrap/dist/css/bootstrap.min.css';
import './styles.scss';
import { WebGLFieldRenderer } from './webglRenderer';
import { SandAudio, type SandMetrics } from './sandAudio';
import { PRESETS, Simulation, type Preset, type Tool } from './simulation';

function App({ simulation }: { simulation: Simulation }) {
  const canvas = useRef<HTMLCanvasElement>(null), canvasStage = useRef<HTMLElement>(null), raf = useRef(0);
  const brush = useRef<{ down: boolean; x: number; time: number } | null>(null);
  const [playing, setPlaying] = useState(true), [preset, setPreset] = useState<Preset>('Spontaneous Whirlpools'), [tool, setTool] = useState<Tool>('Stir Vortex'), [brushSize, setBrushSize] = useState(5);
  const [omega, setOmega] = useState(.55), [alpha, setAlpha] = useState(4.5), [decay, setDecay] = useState(.988), [count, setCount] = useState(350), [chimeRadius, setChimeRadius] = useState(.15), [chimeAngle, setChimeAngle] = useState(50), [fps, setFps] = useState(0);
  const [globalVolume, setGlobalVolume] = useState(100), [chimeVolume, setChimeVolume] = useState(100), [ambientVolume, setAmbientVolume] = useState(100);
  const [soundEnabled, setSoundEnabled] = useState(false), [soundError, setSoundError] = useState(false);
  const [showAbout, setShowAbout] = useState(false);
  const [canvasFullscreen, setCanvasFullscreen] = useState(false);
  const playingRef = useRef(playing); playingRef.current = playing;
  const audio = useRef<SandAudio | null>(null), metricsRef = useRef<SandMetrics>({ energy: 0, quadrants: [0, 0, 0, 0], curl: 0, curlBias: 0, area: 1 });
  const soundPreference = useRef(soundEnabled); soundPreference.current = soundEnabled;

  useEffect(() => {
    const syncFullscreen = () => setCanvasFullscreen(document.fullscreenElement === canvasStage.current);
    document.addEventListener('fullscreenchange', syncFullscreen);
    return () => document.removeEventListener('fullscreenchange', syncFullscreen);
  }, []);

  const syncCanvasSize = (el: HTMLCanvasElement, renderer: WebGLFieldRenderer | null) => {
    const rect = el.getBoundingClientRect();
    if (renderer) renderer.resize();
    else { el.width = Math.max(1, Math.round(rect.width)); el.height = Math.max(1, Math.round(rect.height)); }
    simulation.resize(rect.width, rect.height);
  };
  const init = (nextPreset = preset, nextCount = count) => {
    if (canvas.current) { const rect = canvas.current.getBoundingClientRect(); simulation.resize(rect.width, rect.height); }
    simulation.reset(nextPreset, nextCount);
  };
  useEffect(() => { simulation.configure({ omega, alpha, decay, tool, brushSize, chimeRadius, chimeAngle }); }, [omega, alpha, decay, tool, brushSize, chimeRadius, chimeAngle]);
  useEffect(() => { audio.current?.setVolumes(globalVolume / 100, chimeVolume / 100, ambientVolume / 100); }, [globalVolume, chimeVolume, ambientVolume]);
  useEffect(() => { init(preset, count); }, [preset]);

  useEffect(() => {
    const el = canvas.current; if (!el) return;
    let renderer: WebGLFieldRenderer | null = null;
    try { renderer = new WebGLFieldRenderer(el); } catch (error) { console.error('WebGL renderer failed to initialize:', error); renderer = null; }
    const ctx = renderer ? null : el.getContext('2d', { alpha: false });
    if (!renderer && !ctx) return;
    let alive = true, frameCount = 0, fpsTime = 0, metricFrame = 0, lastTime: number | null = null, lastDraw = performance.now();
    syncCanvasSize(el, renderer);
    const onResize = () => syncCanvasSize(el, renderer);
    // The sound continues in the background, but some phones interrupt it: start it again when the page is back.
    const resumeAudio = () => {
      if (!document.hidden && playingRef.current && soundPreference.current && audio.current) {
        void audio.current.start().then(() => audio.current?.update(metricsRef.current)).catch(() => setSoundError(true));
      }
    };
    window.addEventListener('resize', onResize);
    document.addEventListener('visibilitychange', resumeAudio);

    const drawFallback = (w: number, h: number) => {
      if (!ctx) return;
      const { cols, rows } = simulation, field = simulation.field(), cellW = w / cols, cellH = h / rows;
      ctx.fillStyle = '#06080f'; ctx.fillRect(0, 0, w, h); ctx.lineWidth = Math.max(1, w / 700 * 1.4);
      for (let y = 0; y < rows; y++) for (let x = 0; x < cols; x++) {
        const k = (y * cols + x) * 2, mx = field[k], my = field[k + 1], strength = Math.hypot(mx, my); if (strength < .03) continue;
        const angle = Math.atan2(my, mx), hue = ((angle * 180 / Math.PI) + 360) % 360, half = cellW * .46 * Math.min(1, strength * 1.2), cx = (x + .5) * cellW, cy = (y + .5) * cellH;
        ctx.strokeStyle = `hsla(${hue},85%,58%,${strength * .78})`; ctx.beginPath(); ctx.moveTo(cx - Math.cos(angle) * half, cy - Math.sin(angle) * half); ctx.lineTo(cx + Math.cos(angle) * half, cy + Math.sin(angle) * half); ctx.stroke();
      }
      const { lines, sparks } = simulation.vertices(), toX = (x: number) => (x + 1) * .5 * w, toY = (y: number) => (1 - y) * .5 * h;
      const wakes = new Path2D(), dots = new Path2D();
      for (let i = 0; i < lines.length; i += 4) { wakes.moveTo(toX(lines[i]), toY(lines[i + 1])); wakes.lineTo(toX(lines[i + 2]), toY(lines[i + 3])); }
      for (let i = 0; i < sparks.length; i += 3) { const x = toX(sparks[i]), y = toY(sparks[i + 1]); dots.moveTo(x + 1.8, y); dots.arc(x, y, 1.8, 0, Math.PI * 2); }
      ctx.globalCompositeOperation = 'lighter'; ctx.strokeStyle = 'rgba(251,191,36,.28)'; ctx.lineWidth = 1.5; ctx.stroke(wakes); ctx.fillStyle = '#fffbeb'; ctx.fill(dots);
      for (let i = 0; i < sparks.length; i += 3) if (sparks[i + 2]) {
        const x = toX(sparks[i]), y = toY(sparks[i + 1]), glow = sparks[i + 2], radius = 6 + 14 * glow, light = ctx.createRadialGradient(x, y, 0, x, y, radius);
        light.addColorStop(0, `rgba(255,225,150,${glow})`); light.addColorStop(1, 'rgba(251,160,33,0)'); ctx.fillStyle = light; ctx.fillRect(x - radius, y - radius, radius * 2, radius * 2);
      }
      ctx.globalCompositeOperation = 'source-over';
    };
    const simulate = (time: number) => {
      const elapsed = lastTime === null ? 0 : Math.max(0, (time - lastTime) / 1000);
      lastTime = Math.max(lastTime ?? 0, time);
      if (playingRef.current) {
        for (let steps = simulation.advance(elapsed); steps > 0; steps--) {
          for (const hit of simulation.step()) audio.current?.chime(hit);
        }
      } else simulation.pause();
      if (metricFrame++ % 6 === 0) { metricsRef.current = simulation.measure(); audio.current?.update(metricsRef.current); }
    };
    const draw = (time: number) => {
      if (!alive) return;
      lastDraw = performance.now();
      simulate(time);
      if (playingRef.current) { frameCount++; if (time - fpsTime > 1000) { setFps(frameCount); frameCount = 0; fpsTime = time; } }
      if (renderer) renderer.draw(simulation); else drawFallback(el.width, el.height);
      raf.current = requestAnimationFrame(draw);
    };
    raf.current = requestAnimationFrame(draw);
    // Takes over when the frames stop. `document.hidden` is not enough: it can be false for a window that is covered.
    const ticker = new Worker(new URL('./ticker.ts', import.meta.url), { type: 'module' });
    ticker.onmessage = () => { const now = performance.now(); if (alive && now - lastDraw > 100) simulate(now); };
    return () => { alive = false; cancelAnimationFrame(raf.current); window.removeEventListener('resize', onResize); document.removeEventListener('visibilitychange', resumeAudio); ticker.terminate(); };
  }, []);

  const point = (e: React.PointerEvent<HTMLCanvasElement>) => { const r = e.currentTarget.getBoundingClientRect(); return [(e.clientX - r.left) / r.width, (e.clientY - r.top) / r.height] as const; };
  const resizeAgents = (n: number) => { setCount(n); simulation.setAgentCount(n); };
  const toggleSound = async () => {
    if (soundEnabled) { await audio.current?.pause(); setSoundEnabled(false); return; }
    try {
      if (!audio.current) {
        audio.current = new SandAudio(import.meta.env.BASE_URL, agent => simulation.glow(agent));
        audio.current.setVolumes(globalVolume / 100, chimeVolume / 100, ambientVolume / 100);
      }
      if (playing) { await audio.current.start(); audio.current.update(metricsRef.current); }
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
    if (shouldPlay) void audio.current.start().then(() => audio.current?.update(metricsRef.current)).catch(() => setSoundError(true));
    else void audio.current.pause();
  };
  const onDown = (e: React.PointerEvent<HTMLCanvasElement>) => {
    e.currentTarget.setPointerCapture(e.pointerId);
    const [x, y] = point(e);
    brush.current = { down: true, x, time: e.timeStamp };
    simulation.pointerDown(x, y);
    if (tool === 'Stir Vortex') audio.current?.brush(0, x);
  };
  const onMove = (e: React.PointerEvent<HTMLCanvasElement>) => {
    const active = brush.current;
    if (!active?.down) return;
    const [x, y] = point(e), elapsed = Math.max(.008, (e.timeStamp - active.time) / 1000), speed = simulation.pointerMove(x, y) / elapsed;
    if (tool === 'Stir Vortex') audio.current?.brush(speed, x);
    active.x = x; active.time = e.timeStamp;
  };
  const endBrush = () => { if (!brush.current) return; simulation.pointerUp(); audio.current?.brush(0, brush.current.x); brush.current.down = false; };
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
          <Form.Group className="control-group"><Form.Label htmlFor="preset">Preset</Form.Label><Form.Select id="preset" value={preset} onChange={e => setPreset(e.target.value as Preset)}>{PRESETS.map(x => <option key={x}>{x}</option>)}</Form.Select></Form.Group>
          <div className="button-row"><Button className="play-button" onClick={toggleSimulation}><span>{playing ? 'Ⅱ' : '▶'}</span>{playing ? 'Pause' : 'Play'}</Button><Button className="secondary-button" onClick={() => init()}>↻ <span>Reset</span></Button><Button className="secondary-button clear-button" onClick={() => simulation.clearSand()}>⌫ <span>Clear Sand</span></Button></div>
          <Form.Group className="control-group"><Form.Label>Mouse tool</Form.Label><div className="tool-toggle"><button className={tool === 'Stir Vortex' ? 'selected' : ''} onClick={() => setTool('Stir Vortex')}><span>◉</span> Stir</button><button className={tool === 'Spawn Agents' ? 'selected' : ''} onClick={() => setTool('Spawn Agents')}><span>✣</span> Spawn</button></div></Form.Group>
          <Form.Group className="control-group brush-size-control"><div className="d-flex justify-content-between align-items-baseline">{settingLabel('Brush size', 'Sets the radius, in grid cells, of the Stir Vortex brush. This control is inactive while Spawn Agents is selected.')}<span className="value">{brushSize} cells</span></div><Form.Range id="brush-size" min={2} max={12} step={1} value={brushSize} disabled={tool !== 'Stir Vortex'} onChange={e => setBrushSize(+e.target.value)} /><div className="range-labels"><span>2 cells</span><span>12 cells</span></div></Form.Group>
          <div className="section-label physics-label">PHYSICS PARAMETERS</div>
          {slider('Trail Rotation · ω', 'Controls how quickly the sand’s directional memory precesses. Positive values turn clockwise in screen space; negative values turn counterclockwise.', omega, -1.5, 1.5, .05, setOmega, `${omega >= 0 ? '+' : ''}${omega.toFixed(2)}`)}
          {slider('Steering Strength · α', 'Controls how strongly agents turn toward the vector field they sample ahead of themselves.', alpha, .5, 10, .25, setAlpha, alpha.toFixed(2))}
          {slider('Memory Decay · λ', 'Controls how quickly deposited directional traces fade. Higher values preserve trails for longer.', decay, .95, .998, .001, setDecay, decay.toFixed(3))}
          {slider('Agent Count · N', 'Sets the number of moving agents. Changing this value adds or removes agents while keeping the current sand field.', count, 50, 800, 25, resizeAgents, `${count}`)}
          <div className="section-label">SOUND</div>
          {slider('Global Volume', 'Volume of all sounds: the chimes, the ambient chord and the wind of the Stir Vortex brush.', globalVolume, 0, 200, 5, setGlobalVolume, `${globalVolume}%`)}
          {slider('Chime Volume', 'Volume of the chimes and their echoes. At 0, agents still glow when they collide.', chimeVolume, 0, 200, 5, setChimeVolume, `${chimeVolume}%`)}
          {slider('Ambient Volume', 'Volume of the ambient chord that follows the sand.', ambientVolume, 0, 200, 5, setAmbientVolume, `${ambientVolume}%`)}
          {slider('Chime Radius', 'After a collision plays a chime, other agents that collide within this distance stay silent until things calm down there. Higher values play fewer chimes. The canvas is at least 1 unit wide and high.', chimeRadius, .05, .5, .05, setChimeRadius, chimeRadius.toFixed(2))}
          {slider('Chime Angle', 'The smallest angle between an agent and the trail it runs into for the collision to play a chime. At 90°, the trail has to cross its path or go against it. Higher values play fewer chimes.', chimeAngle, 20, 120, 2, setChimeAngle, `${chimeAngle}°`)}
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
        <ul><li><b>Preset:</b> choose spontaneous whirlpools, braided streams, twin vortices, or a radial burst.</li><li><b>Mouse tool:</b> Stir Vortex paints a tangential field, with Brush Size setting its radius; Spawn adds agents along your drag, in place of the oldest ones.</li><li><b>Trail Rotation (ω):</b> sets the sand’s turning direction and speed.</li><li><b>Steering Strength (α):</b> controls how strongly agents follow trails.</li><li><b>Memory Decay (λ):</b> controls how quickly traces fade.</li><li><b>Agent Count (N):</b> adds or removes agents while preserving the field.</li><li><b>Global Volume:</b> sets the volume of all sounds.</li><li><b>Chime Volume and Ambient Volume:</b> set the balance between the chimes and the ambient chord.</li><li><b>Chime Radius:</b> sets how far around a chime other agents stay silent; higher values play fewer chimes.</li><li><b>Chime Angle:</b> sets how sharply an agent has to run into a trail to play a chime; higher values play fewer chimes.</li></ul>
        <h3>Sound</h3>
        <p>Enable sound from the navbar. Field direction and energy shape the ambient chord; each chime marks a stream of agents running into a trail that crosses its path, with harder collisions ringing louder. Dragging in Stir Vortex mode brings in a wind layer whose brightness and level follow cursor speed.</p>
      </Modal.Body>
    </Modal>
  </main>;
}

const root = createRoot(document.getElementById('root')!);
Simulation.load().then(
  simulation => root.render(<App simulation={simulation} />),
  error => { console.error('The simulation failed to load:', error); root.render(<p className="p-4">The simulation could not be loaded. Please reload the page, or try another browser.</p>); },
);
