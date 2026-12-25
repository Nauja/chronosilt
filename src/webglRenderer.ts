const GRID = 90;
const MAX_AGENTS = 1600;

export type RenderBounds = { width: number; height: number; cols: number; rows: number };
type RenderAgent = { x: number; y: number; glow?: number; trail: [number, number][] };

const cellVertex = `#version 300 es
precision highp float;
precision highp int;
uniform ivec2 u_grid;
layout(location=0) in vec2 a_corner;
out vec2 v_local;
flat out int v_index;
void main() {
  int id = gl_InstanceID;
  int cols = u_grid.x;
  int x = id % cols;
  int y = id / cols;
  vec2 grid = vec2(u_grid);
  vec2 center = vec2(-1.0 + (float(x) + 0.5) * 2.0 / grid.x, 1.0 - (float(y) + 0.5) * 2.0 / grid.y);
  gl_Position = vec4(center + a_corner / grid, 0.0, 1.0);
  v_local = a_corner;
  v_index = id;
}`;

const cellFragment = `#version 300 es
precision highp float;
precision highp int;
uniform sampler2D u_field;
uniform ivec2 u_grid;
in vec2 v_local;
flat in int v_index;
out vec4 outColor;
float hueChannel(float p, float q, float t) {
  if (t < 0.0) t += 1.0;
  if (t > 1.0) t -= 1.0;
  if (t < 1.0 / 6.0) return p + (q - p) * 6.0 * t;
  if (t < 1.0 / 2.0) return q;
  if (t < 2.0 / 3.0) return p + (q - p) * (2.0 / 3.0 - t) * 6.0;
  return p;
}
vec3 hsl(float h, float s, float l) {
  if (s < 0.0001) return vec3(l);
  float q = l < 0.5 ? l * (1.0 + s) : l + s - l * s;
  float p = 2.0 * l - q;
  return vec3(hueChannel(p, q, h + 1.0 / 3.0), hueChannel(p, q, h), hueChannel(p, q, h - 1.0 / 3.0));
}
void main() {
  ivec2 cell = ivec2(v_index % u_grid.x, v_index / u_grid.x);
  vec2 memory = texelFetch(u_field, cell, 0).rg;
  float strength = length(memory);
  if (strength <= 0.03) discard;
  vec2 direction = normalize(vec2(memory.x, -memory.y));
  float along = abs(dot(v_local, direction));
  float across = abs(dot(v_local, vec2(-direction.y, direction.x)));
  float halfLength = 0.92 * min(1.0, strength * 1.2);
  float ends = 1.0 - smoothstep(halfLength - 0.07, halfLength, along);
  float core = 1.0 - smoothstep(0.14, 0.19, across);
  float glow = exp(-across * 20.0) * (1.0 - smoothstep(halfLength + 0.12, halfLength + 0.2, along));
  float alpha = min(0.78, strength * 0.78) * (core + glow * 0.12) * ends;
  float hue = fract(atan(memory.y, memory.x) / 6.2831853 + 1.0);
  outColor = vec4(hsl(hue, 0.85, 0.58), alpha);
}`;
const lineVertex = `#version 300 es
precision highp float;
layout(location=0) in vec2 a_position;
void main() { gl_Position = vec4(a_position, 0.0, 1.0); }`;
const lineFragment = `#version 300 es
precision highp float;
out vec4 outColor;
void main() { outColor = vec4(0.98, 0.63, 0.13, 0.28); }`;
const sparkVertex = `#version 300 es
precision highp float;
uniform float u_pointSize;
layout(location=0) in vec3 a_spark; // x, y, glow (0..1)
out float v_glow;
out float v_scale;
void main() {
  v_glow = a_spark.z;
  v_scale = 1.0 + 4.0 * v_glow;
  gl_Position = vec4(a_spark.xy, 0.0, 1.0);
  gl_PointSize = u_pointSize * v_scale;
}`;
const sparkFragment = `#version 300 es
precision highp float;
in float v_glow;
in float v_scale;
out vec4 outColor;
void main() {
  vec2 p = gl_PointCoord * 2.0 - 1.0;
  float r = length(p) * v_scale; // 1 is the edge of an agent that is not glowing.
  float halo = (1.0 - smoothstep(0.08, 1.0, r)) * 0.22;
  float core = 1.0 - smoothstep(0.22, 0.34, r);
  vec3 color = mix(vec3(0.98, 0.63, 0.13), vec3(1.0, 0.985, 0.92), core);
  float falloff = max(0.0, 1.0 - r / v_scale);
  float glow = v_glow * falloff * falloff;
  color = mix(color, vec3(1.0, 0.8, 0.4), glow * (1.0 - core));
  outColor = vec4(color, max(max(halo, core), glow));
}`;
function shader(gl: WebGL2RenderingContext, type: number, source: string): WebGLShader {
  const result = gl.createShader(type);
  if (!result) throw new Error('Unable to allocate WebGL shader');
  gl.shaderSource(result, source); gl.compileShader(result);
  if (!gl.getShaderParameter(result, gl.COMPILE_STATUS)) { const message = gl.getShaderInfoLog(result) || 'Unknown shader compilation error'; gl.deleteShader(result); throw new Error(message); }
  return result;
}
function program(gl: WebGL2RenderingContext, vertex: string, fragment: string): WebGLProgram {
  const result = gl.createProgram();
  if (!result) throw new Error('Unable to allocate WebGL program');
  const vs = shader(gl, gl.VERTEX_SHADER, vertex), fs = shader(gl, gl.FRAGMENT_SHADER, fragment);
  gl.attachShader(result, vs); gl.attachShader(result, fs); gl.linkProgram(result); gl.deleteShader(vs); gl.deleteShader(fs);
  if (!gl.getProgramParameter(result, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(result) || 'Unable to link WebGL program');
  return result;
}

export class WebGLFieldRenderer {
  private gl: WebGL2RenderingContext;
  private fieldProgram: WebGLProgram;
  private lineProgram: WebGLProgram;
  private sparkProgram: WebGLProgram;
  private fieldBuffer: WebGLBuffer;
  private fieldTexture: WebGLTexture;
  private lineBuffer: WebGLBuffer;
  private sparkBuffer: WebGLBuffer;
  private fieldVao: WebGLVertexArrayObject;
  private lineVao: WebGLVertexArrayObject;
  private sparkVao: WebGLVertexArrayObject;
  private lineData = new Float32Array(MAX_AGENTS * 4 * 4);
  private sparkData = new Float32Array(MAX_AGENTS * 3);
  private pixelWidth = 0;
  private pixelHeight = 0;
  private gridCols = 0;
  private gridRows = 0;

  constructor(private canvas: HTMLCanvasElement) {
    // Do not set `desynchronized`: it lets frames queue up faster than the GPU process draws them, which leaks shared memory without limit.
    const gl = canvas.getContext('webgl2', { alpha: false, antialias: false, powerPreference: 'high-performance' });
    if (!gl) throw new Error('WebGL 2 is unavailable');
    this.gl = gl;
    this.fieldProgram = program(gl, cellVertex, cellFragment);
    this.lineProgram = program(gl, lineVertex, lineFragment);
    this.sparkProgram = program(gl, sparkVertex, sparkFragment);
    this.fieldVao = gl.createVertexArray()!; this.fieldBuffer = gl.createBuffer()!; this.fieldTexture = gl.createTexture()!;
    gl.bindVertexArray(this.fieldVao); gl.bindBuffer(gl.ARRAY_BUFFER, this.fieldBuffer);
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1,-1, 1,-1, -1,1, -1,1, 1,-1, 1,1]), gl.STATIC_DRAW);
    gl.enableVertexAttribArray(0); gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
    gl.bindTexture(gl.TEXTURE_2D, this.fieldTexture); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    this.lineVao = gl.createVertexArray()!; this.lineBuffer = gl.createBuffer()!;
    gl.bindVertexArray(this.lineVao); gl.bindBuffer(gl.ARRAY_BUFFER, this.lineBuffer); gl.bufferData(gl.ARRAY_BUFFER, 4 * MAX_AGENTS * 4 * 4, gl.DYNAMIC_DRAW); gl.enableVertexAttribArray(0); gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
    this.sparkVao = gl.createVertexArray()!; this.sparkBuffer = gl.createBuffer()!;
    gl.bindVertexArray(this.sparkVao); gl.bindBuffer(gl.ARRAY_BUFFER, this.sparkBuffer); gl.bufferData(gl.ARRAY_BUFFER, 3 * MAX_AGENTS * 4, gl.DYNAMIC_DRAW); gl.enableVertexAttribArray(0); gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 0, 0);
    gl.bindVertexArray(null);
  }

  resize(): RenderBounds {
    const rect = this.canvas.getBoundingClientRect(), cssWidth = Math.max(1, rect.width), cssHeight = Math.max(1, rect.height), scale = Math.min(1, cssWidth / 700, cssHeight / 700);
    const width = cssWidth / (700 * scale), height = cssHeight / (700 * scale);
    const cols = Math.max(1, Math.round(width * GRID)), rows = Math.max(1, Math.round(height * GRID));
    const ratio = Math.min(window.devicePixelRatio || 1, 1.5), pixelWidth = Math.max(1, Math.round(cssWidth * ratio)), pixelHeight = Math.max(1, Math.round(cssHeight * ratio));
    if (pixelWidth !== this.pixelWidth || pixelHeight !== this.pixelHeight) {
      this.pixelWidth = this.canvas.width = pixelWidth; this.pixelHeight = this.canvas.height = pixelHeight; this.gl.viewport(0, 0, pixelWidth, pixelHeight);
    }
    return { width, height, cols, rows };
  }

  draw(field: Float32Array, agents: RenderAgent[], bounds: RenderBounds) {
    const gl = this.gl;
    if (bounds.cols !== this.gridCols || bounds.rows !== this.gridRows) {
      this.gridCols = bounds.cols; this.gridRows = bounds.rows;
      gl.bindTexture(gl.TEXTURE_2D, this.fieldTexture);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RG32F, this.gridCols, this.gridRows, 0, gl.RG, gl.FLOAT, new Float32Array(this.gridCols * this.gridRows * 2));
    }
    gl.clearColor(6 / 255, 8 / 255, 15 / 255, 1); gl.clear(gl.COLOR_BUFFER_BIT); gl.enable(gl.BLEND); gl.blendFunc(gl.SRC_ALPHA, gl.ONE);
    gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, this.fieldTexture); gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, bounds.cols, bounds.rows, gl.RG, gl.FLOAT, field);
    gl.useProgram(this.fieldProgram); gl.uniform2i(gl.getUniformLocation(this.fieldProgram, 'u_grid'), bounds.cols, bounds.rows); gl.uniform1i(gl.getUniformLocation(this.fieldProgram, 'u_field'), 0);
    gl.bindVertexArray(this.fieldVao); gl.drawArraysInstanced(gl.TRIANGLES, 0, 6, bounds.cols * bounds.rows);
    let lineCount = 0, sparkCount = 0;
    for (const agent of agents) {
      const points = agent.trail;
      for (let i = 1; i < points.length; i++) {
        const a = points[i - 1], b = points[i];
        if (Math.abs(a[0] - b[0]) > bounds.width * .5 || Math.abs(a[1] - b[1]) > bounds.height * .5) continue;
        this.lineData[lineCount++] = a[0] / bounds.width * 2 - 1; this.lineData[lineCount++] = 1 - a[1] / bounds.height * 2;
        this.lineData[lineCount++] = b[0] / bounds.width * 2 - 1; this.lineData[lineCount++] = 1 - b[1] / bounds.height * 2;
      }
      if (points.length) {
        const last = points[points.length - 1];
        if (Math.abs(last[0] - agent.x) <= bounds.width * .5 && Math.abs(last[1] - agent.y) <= bounds.height * .5) {
          this.lineData[lineCount++] = last[0] / bounds.width * 2 - 1; this.lineData[lineCount++] = 1 - last[1] / bounds.height * 2;
          this.lineData[lineCount++] = agent.x / bounds.width * 2 - 1; this.lineData[lineCount++] = 1 - agent.y / bounds.height * 2;
        }
      }
      this.sparkData[sparkCount++] = agent.x / bounds.width * 2 - 1; this.sparkData[sparkCount++] = 1 - agent.y / bounds.height * 2; this.sparkData[sparkCount++] = agent.glow ?? 0;
    }
    if (lineCount) { gl.useProgram(this.lineProgram); gl.bindVertexArray(this.lineVao); gl.bindBuffer(gl.ARRAY_BUFFER, this.lineBuffer); gl.bufferData(gl.ARRAY_BUFFER, this.lineData.subarray(0, lineCount), gl.DYNAMIC_DRAW); gl.lineWidth(Math.max(1, this.pixelWidth / 700 * 1.5)); gl.drawArrays(gl.LINES, 0, lineCount / 2); }
    if (sparkCount) { gl.useProgram(this.sparkProgram); gl.uniform1f(gl.getUniformLocation(this.sparkProgram, 'u_pointSize'), Math.max(9, this.pixelWidth / 700 * 9)); gl.bindVertexArray(this.sparkVao); gl.bindBuffer(gl.ARRAY_BUFFER, this.sparkBuffer); gl.bufferData(gl.ARRAY_BUFFER, this.sparkData.subarray(0, sparkCount), gl.DYNAMIC_DRAW); gl.drawArrays(gl.POINTS, 0, sparkCount / 3); }
    gl.bindVertexArray(null);
  }
}
