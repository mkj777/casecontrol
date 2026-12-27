// From the scene to the canvas: the shine around bright lamps, and a picture that lets the page behind it through.
import * as T from 'three'

const glsl = String.raw
const vertexShader = glsl`varying vec2 v; void main() { v = uv; gl_Position = vec4(position.xy, 0., 1.); }`

const pass = (fragmentShader: string, uniforms: Record<string, T.IUniform>, blending: T.Blending = T.NoBlending) =>
  new T.ShaderMaterial({
    vertexShader,
    fragmentShader,
    uniforms,
    blending,
    depthTest: false,
    depthWrite: false,
    transparent: true,
  })

const HALVES = 5

export class Picture {
  private scene: T.WebGLRenderTarget
  private halves: T.WebGLRenderTarget[] = []
  private readonly quad = new T.Mesh(new T.PlaneGeometry(2, 2))
  private readonly camera = new T.Camera()
  private readonly smaller = pass(
    glsl`
      uniform sampler2D from; uniform vec2 px; uniform float first; varying vec2 v;
      void main() {
        vec3 c = texture2D(from, v).rgb * 4.;
        c += texture2D(from, v + px).rgb + texture2D(from, v - px).rgb;
        c += texture2D(from, v + vec2(px.x, -px.y)).rgb + texture2D(from, v + vec2(-px.x, px.y)).rgb;
        c /= 8.;
        if (first > .5) { float l = max(c.r, max(c.g, c.b)); c *= smoothstep(.35, 1.3, l); c = min(c, vec3(4.)); }
        gl_FragColor = vec4(c, 1.);
      }`,
    { from: { value: null }, px: { value: new T.Vector2() }, first: { value: 0 } },
  )
  private readonly bigger = pass(
    glsl`
      uniform sampler2D from; uniform vec2 px; varying vec2 v;
      void main() {
        vec3 c = texture2D(from, v + vec2(px.x * 2., 0.)).rgb + texture2D(from, v - vec2(px.x * 2., 0.)).rgb
               + texture2D(from, v + vec2(0., px.y * 2.)).rgb + texture2D(from, v - vec2(0., px.y * 2.)).rgb
               + 2. * (texture2D(from, v + px).rgb + texture2D(from, v - px).rgb
               + texture2D(from, v + vec2(px.x, -px.y)).rgb + texture2D(from, v + vec2(-px.x, px.y)).rgb);
        gl_FragColor = vec4(c / 12., 1.);
      }`,
    { from: { value: null }, px: { value: new T.Vector2() } },
    T.AdditiveBlending,
  )
  private readonly last = pass(
    glsl`
      uniform sampler2D scene, shine; varying vec2 v;
      vec3 film(vec3 x) { return clamp((x * (2.51 * x + .03)) / (x * (2.43 * x + .59) + .14), 0., 1.); }
      float grain(vec2 p) { return fract(sin(dot(p, vec2(12.9898, 78.233))) * 43758.5453); }
      void main() {
        vec4 s = texture2D(scene, v);
        vec3 c = film((s.rgb + texture2D(shine, v).rgb * .2) * 1.15);
        c = mix(c * 12.92, 1.055 * pow(c, vec3(1. / 2.4)) - .055, step(.0031308, c));
        // hides the steps in dark gradients
        c += (grain(gl_FragCoord.xy) - .5) / 200.;
        gl_FragColor = vec4(max(c, 0.), clamp(s.a, 0., 1.));
      }`,
    { scene: { value: null }, shine: { value: null } },
  )

  constructor(
    private readonly renderer: T.WebGLRenderer,
    samples: number,
  ) {
    this.quad.frustumCulled = false
    this.scene = new T.WebGLRenderTarget(1, 1, { type: T.HalfFloatType, samples })
  }

  resize(width: number, height: number) {
    this.scene.setSize(width, height)
    for (const h of this.halves) h.dispose()
    this.halves = Array.from({ length: HALVES }, (_, i) => {
      const half = 2 ** (i + 1)
      return new T.WebGLRenderTarget(Math.max(1, width / half) | 0, Math.max(1, height / half) | 0, {
        type: T.HalfFloatType,
        depthBuffer: false,
      })
    })
  }

  draw(scene: T.Scene, camera: T.Camera) {
    const { renderer } = this
    renderer.setRenderTarget(this.scene)
    renderer.setClearColor(0, 0)
    renderer.clear()
    renderer.render(scene, camera)
    let from = this.scene
    this.halves.forEach((to, i) => {
      this.run(this.smaller, from, to, i === 0)
      from = to
    })
    for (let i = HALVES - 1; i > 0; i--) {
      const [small, big] = [this.halves[i], this.halves[i - 1]]
      if (small && big) this.run(this.bigger, small, big)
    }
    const { uniforms } = this.last
    if (uniforms.scene) uniforms.scene.value = this.scene.texture
    if (uniforms.shine) uniforms.shine.value = this.halves[0]?.texture
    this.quad.material = this.last
    renderer.setRenderTarget(null)
    renderer.render(this.quad, this.camera)
  }

  private run(material: T.ShaderMaterial, from: T.WebGLRenderTarget, to: T.WebGLRenderTarget, first = false) {
    const { uniforms } = material
    if (uniforms.from) uniforms.from.value = from.texture
    uniforms.px?.value.set(1 / from.width, 1 / from.height)
    if (uniforms.first) uniforms.first.value = first ? 1 : 0
    this.quad.material = material
    this.renderer.setRenderTarget(to)
    this.renderer.render(this.quad, this.camera)
  }
}
