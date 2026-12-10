/** How the graph is placed on the screen: `screen = graph * zoom + (x, y)`, in CSS pixels. */
export interface Camera {
  x: number;
  y: number;
  zoom: number;
}

export type Color = readonly [number, number, number];

export interface NodeLook {
  /** In the graph's own units. */
  radius: number;
  color: Color;
  /** Whether it has a ring around it. */
  ring: boolean;
  /** From 0 to 1. */
  opacity: number;
}

export interface LinkLook {
  color: Color;
  opacity: number;
}

/** The least a node's radius is, in pixels. */
const SMALLEST = 2;
/** How much of a node's radius is its ring, and the gap inside that. */
export const RING = 1.9;

const PLACE = `
  uniform vec2 size;
  uniform vec3 camera;
  vec4 place(vec2 at) {
    vec2 screen = (at * camera.z + camera.xy) / size * 2.0 - 1.0;
    return vec4(screen.x, -screen.y, 0.0, 1.0);
  }
`;

const NODE_VERTEX = `
  attribute vec2 at;
  attribute float radius;
  attribute float ring;
  attribute vec4 color;
  uniform float ratio;
  varying vec4 fill;
  varying float edge;
  varying float ringed;
  ${PLACE}
  void main() {
    gl_Position = place(at);
    float reach = max(radius * camera.z, ${SMALLEST.toFixed(1)}) * (1.0 + ring * ${(RING - 1).toFixed(1)});
    gl_PointSize = (reach * 2.0 + 2.0) * ratio;
    edge = reach * ratio;
    fill = color;
    ringed = ring;
  }
`;

const NODE_FRAGMENT = `
  precision mediump float;
  varying vec4 fill;
  varying float edge;
  varying float ringed;
  void main() {
    float from = length(gl_PointCoord - 0.5) * (edge * 2.0 + 2.0);
    float inner = ringed > 0.5 ? edge / ${RING.toFixed(1)} : edge;
    float shown = 1.0 - smoothstep(inner - 0.75, inner + 0.75, from);
    if (ringed > 0.5) {
      float thick = max(edge * 0.16, 1.0);
      shown = max(shown, 1.0 - smoothstep(thick - 0.5, thick + 0.5, abs(from - edge + thick)));
    }
    float alpha = shown * fill.a;
    gl_FragColor = vec4(fill.rgb * alpha, alpha);
  }
`;

const LINK_VERTEX = `
  attribute vec2 at;
  attribute vec4 color;
  varying vec4 fill;
  ${PLACE}
  void main() {
    gl_Position = place(at);
    fill = color;
  }
`;

const LINK_FRAGMENT = `
  precision mediump float;
  varying vec4 fill;
  void main() {
    gl_FragColor = vec4(fill.rgb * fill.a, fill.a);
  }
`;

/** Draws a graph with WebGL. */
export class Renderer {
  readonly #gl: WebGLRenderingContext;
  readonly #canvas: HTMLCanvasElement;
  #nodes!: Program;
  #links!: Program;
  #linkEnds: Uint32Array = new Uint32Array();
  #nodeCount = 0;

  /** Throws if there is no WebGL. */
  constructor(canvas: HTMLCanvasElement) {
    const gl = canvas.getContext("webgl", { antialias: true, premultipliedAlpha: true });
    if (!gl) throw new Error("There is no WebGL.");
    this.#gl = gl;
    this.#canvas = canvas;
    this.restore();
  }

  /** Makes everything again. Call when the context comes back after being lost. */
  restore() {
    const gl = this.#gl;
    this.#nodes = new Program(gl, NODE_VERTEX, NODE_FRAGMENT, {
      at: 2,
      radius: 1,
      ring: 1,
      color: 4,
    });
    this.#links = new Program(gl, LINK_VERTEX, LINK_FRAGMENT, { at: 2, color: 4 });
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
  }

  /** Says what everything looks like. `links` has the places of two nodes for each link. */
  setLooks(
    nodes: readonly NodeLook[],
    links: Uint32Array,
    linkLook: (from: number, to: number) => LinkLook,
  ) {
    this.#nodeCount = nodes.length;
    this.#linkEnds = links;
    const color = new Float32Array(nodes.length * 4);
    for (const [node, look] of nodes.entries()) color.set([...look.color, look.opacity], node * 4);
    this.#nodes.set("color", color);
    this.#nodes.set(
      "radius",
      Float32Array.from(nodes, ({ radius }) => radius),
    );
    this.#nodes.set(
      "ring",
      Float32Array.from(nodes, ({ ring }) => (ring ? 1 : 0)),
    );
    const lines = new Float32Array(links.length * 4);
    for (let link = 0; link < links.length; link += 2) {
      const look = linkLook(links[link] ?? 0, links[link + 1] ?? 0);
      const value = [...look.color, look.opacity];
      lines.set(value, link * 4);
      lines.set(value, link * 4 + 4);
    }
    this.#links.set("color", lines);
  }

  /** Says where every node is. */
  setPlaces(at: Float32Array) {
    this.#nodes.set("at", at);
    const ends = new Float32Array(this.#linkEnds.length * 2);
    for (const [end, node] of this.#linkEnds.entries()) {
      ends[end * 2] = at[node * 2] ?? 0;
      ends[end * 2 + 1] = at[node * 2 + 1] ?? 0;
    }
    this.#links.set("at", ends);
  }

  draw(camera: Camera) {
    const gl = this.#gl;
    const ratio = devicePixelRatio;
    const { clientWidth, clientHeight } = this.#canvas;
    const width = Math.max(1, Math.round(clientWidth * ratio));
    const height = Math.max(1, Math.round(clientHeight * ratio));
    if (this.#canvas.width !== width || this.#canvas.height !== height) {
      this.#canvas.width = width;
      this.#canvas.height = height;
    }
    gl.viewport(0, 0, width, height);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    for (const [program, mode, count] of [
      [this.#links, gl.LINES, this.#linkEnds.length],
      [this.#nodes, gl.POINTS, this.#nodeCount],
    ] as const) {
      if (!count) continue;
      program.use();
      gl.uniform2f(program.uniform("size"), clientWidth, clientHeight);
      gl.uniform3f(program.uniform("camera"), camera.x, camera.y, camera.zoom);
      gl.uniform1f(program.uniform("ratio"), ratio);
      gl.drawArrays(mode, 0, count);
    }
  }

  destroy() {
    this.#gl.getExtension("WEBGL_lose_context")?.loseContext();
  }
}

/** A shader program, and what it draws. */
class Program {
  readonly #gl: WebGLRenderingContext;
  readonly #program: WebGLProgram;
  readonly #attributes: { name: string; size: number; place: number; buffer: WebGLBuffer }[];

  constructor(
    gl: WebGLRenderingContext,
    vertex: string,
    fragment: string,
    attributes: Record<string, number>,
  ) {
    this.#gl = gl;
    this.#program = gl.createProgram();
    for (const [type, source] of [
      [gl.VERTEX_SHADER, vertex],
      [gl.FRAGMENT_SHADER, fragment],
    ] as const) {
      const shader = gl.createShader(type);
      // It is `null` only when the context is lost.
      if (!shader) continue;
      gl.shaderSource(shader, source);
      gl.compileShader(shader);
      gl.attachShader(this.#program, shader);
    }
    gl.linkProgram(this.#program);
    if (!gl.getProgramParameter(this.#program, gl.LINK_STATUS) && !gl.isContextLost()) {
      throw new Error(gl.getProgramInfoLog(this.#program) ?? "WebGL failed.");
    }
    this.#attributes = Object.entries(attributes).map(([name, size]) => ({
      name,
      size,
      place: gl.getAttribLocation(this.#program, name),
      buffer: gl.createBuffer(),
    }));
  }

  set(name: string, values: Float32Array) {
    const gl = this.#gl;
    const found = this.#attributes.find((attribute) => attribute.name === name);
    gl.bindBuffer(gl.ARRAY_BUFFER, found?.buffer ?? null);
    gl.bufferData(gl.ARRAY_BUFFER, values, gl.DYNAMIC_DRAW);
  }

  use() {
    const gl = this.#gl;
    gl.useProgram(this.#program);
    for (const { size, place, buffer } of this.#attributes) {
      if (place < 0) continue;
      gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
      gl.enableVertexAttribArray(place);
      gl.vertexAttribPointer(place, size, gl.FLOAT, false, 0, 0);
    }
  }

  uniform(name: string) {
    return this.#gl.getUniformLocation(this.#program, name);
  }
}

/** What a CSS color is, from 0 to 1. `element` says whether it is light or dark. */
export function readColor(element: HTMLElement, name: string): Color {
  const probe = document.createElement("span");
  probe.style.color = `var(${name})`;
  element.append(probe);
  const css = getComputedStyle(probe).color;
  probe.remove();
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = 1;
  const pen = canvas.getContext("2d");
  if (!pen) return [0.5, 0.5, 0.5];
  pen.fillStyle = css;
  pen.fillRect(0, 0, 1, 1);
  const [red = 0, green = 0, blue = 0] = pen.getImageData(0, 0, 1, 1).data;
  return [red / 255, green / 255, blue / 255];
}
