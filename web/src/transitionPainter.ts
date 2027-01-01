/**
 * Draws a transition's frames with the machine's graphics: the engine describes a frame as
 * triangles of the two slides' pictures (`transitionMesh`: x, y, u, v, opacity and source for each
 * corner, in drawing order), so a frame costs the engine next to nothing and shows at the screen's
 * resolution. Where there are no graphics to draw with, `transitionPainter` answers null and the
 * engine draws the frames itself (`renderTransition`).
 */

/** The sources a mesh names, by number (the engine's `Source`). */
export const SOURCES = { old: 0, new: 1, black: 2, white: 3, oldBack: 4, newBack: 5, oldContent: 6, newContent: 7 } as const
export type SourceName = keyof typeof SOURCES
/** A picture of a slide, or `null` for nothing there (black behind, empty in front). */
export type Pictures = Partial<Record<SourceName, ImageData | null>>

/** Numbers per corner of a mesh. */
const STRIDE = 6

const VERTEX = `
attribute vec2 place;
attribute vec2 point;
attribute float opacity;
varying vec2 at;
varying float strength;
void main() {
  gl_Position = vec4(place.x * 2.0 - 1.0, 1.0 - place.y * 2.0, 0.0, 1.0);
  at = point;
  strength = opacity;
}`

const FRAGMENT = `
precision mediump float;
uniform sampler2D picture;
varying vec2 at;
varying float strength;
void main() {
  gl_FragColor = texture2D(picture, at) * strength;
}`

export class TransitionPainter {
  readonly canvas: HTMLCanvasElement
  private readonly textures = new Map<number, WebGLTexture>()
  /** Sources with nothing to draw: the contents of no slide. */
  private readonly empty = new Set<number>()
  private readonly gl: WebGLRenderingContext

  private constructor(gl: WebGLRenderingContext) {
    this.gl = gl
    this.canvas = gl.canvas as HTMLCanvasElement
  }

  /** A painter, or null where the browser cannot draw this way. */
  static create(): TransitionPainter | null {
    const canvas = document.createElement('canvas')
    const gl = canvas.getContext('webgl', { alpha: false, antialias: true, depth: false, premultipliedAlpha: true })
    if (!gl) return null
    const program = gl.createProgram()
    for (const [kind, source] of [[gl.VERTEX_SHADER, VERTEX], [gl.FRAGMENT_SHADER, FRAGMENT]] as const) {
      const shader = gl.createShader(kind)
      if (!shader) return null
      gl.shaderSource(shader, source)
      gl.compileShader(shader)
      gl.attachShader(program, shader)
    }
    gl.linkProgram(program)
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) return null
    gl.useProgram(program)
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer())
    let offset = 0
    for (const [name, size] of [['place', 2], ['point', 2], ['opacity', 1]] as const) {
      const location = gl.getAttribLocation(program, name)
      gl.enableVertexAttribArray(location)
      gl.vertexAttribPointer(location, size, gl.FLOAT, false, STRIDE * 4, offset * 4)
      offset += size
    }
    gl.enable(gl.BLEND)
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA)
    gl.clearColor(0, 0, 0, 1)
    const painter = new TransitionPainter(gl)
    painter.plain(SOURCES.black, 0)
    painter.plain(SOURCES.white, 255)
    return painter
  }

  /** Whether it can still draw (the browser may take the graphics away). */
  get alive() {
    return !this.gl.isContextLost()
  }

  private texture(source: number): WebGLTexture {
    const { gl } = this
    let texture = this.textures.get(source)
    if (!texture) this.textures.set(source, (texture = gl.createTexture()))
    gl.bindTexture(gl.TEXTURE_2D, texture)
    for (const [name, value] of [[gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE], [gl.TEXTURE_MIN_FILTER, gl.LINEAR], [gl.TEXTURE_MAG_FILTER, gl.LINEAR]] as const) gl.texParameteri(gl.TEXTURE_2D, name, value)
    return texture
  }

  private plain(source: number, grey: number) {
    const { gl } = this
    this.texture(source)
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array([grey, grey, grey, 255]))
  }

  /** The pictures of the next transition, `width` x `height` each. */
  load(pictures: Pictures, width: number, height: number) {
    const { gl } = this
    if (this.canvas.width !== width || this.canvas.height !== height) {
      this.canvas.width = width
      this.canvas.height = height
    }
    gl.viewport(0, 0, width, height)
    this.empty.clear()
    for (const [name, picture] of Object.entries(pictures) as [SourceName, ImageData | null][]) {
      const source = SOURCES[name]
      if (!picture) {
        if (name === 'oldContent' || name === 'newContent') this.empty.add(source)
        else this.plain(source, 0)
        continue
      }
      this.texture(source)
      gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true)
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, picture)
      gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false)
    }
  }

  /** Draws a frame onto its canvas, to be copied from there at once. */
  draw(mesh: Float32Array) {
    const { gl } = this
    gl.clear(gl.COLOR_BUFFER_BIT)
    gl.bufferData(gl.ARRAY_BUFFER, mesh, gl.STREAM_DRAW)
    const corners = Math.floor(mesh.length / STRIDE)
    // Neighbours of one source are drawn together; the order stays the mesh's.
    for (let first = 0; first < corners; ) {
      const source = mesh[first * STRIDE + 5]
      let end = first + 3
      while (end < corners && mesh[end * STRIDE + 5] === source) end += 3
      const texture = this.textures.get(source)
      if (texture && !this.empty.has(source)) {
        gl.bindTexture(gl.TEXTURE_2D, texture)
        gl.drawArrays(gl.TRIANGLES, first, end - first)
      }
      first = end
    }
  }
}

let shared: TransitionPainter | null | undefined

/** The page's one painter (a browser gives a page only so many), or null where there is none. */
export function transitionPainter(): TransitionPainter | null {
  if (shared === undefined || (shared && !shared.alive)) shared = TransitionPainter.create()
  return shared
}
