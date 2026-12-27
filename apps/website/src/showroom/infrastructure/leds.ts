// The LEDs of the desk: they shine by themselves, take their colours from the picture of the effects, and add their
// light to what is behind them, also to the page.
import * as T from 'three'
import type { Rgb } from '../../lighting/domain/colour'

const glsl = String.raw

/** Colours of a row (or several rows) of LEDs as a texture, so that they run into each other. */
export class LedRows {
  readonly texture: T.DataTexture
  private readonly data: Uint8Array

  constructor(
    readonly perRow: number,
    readonly rows: number,
    closed: boolean,
  ) {
    this.data = new Uint8Array(perRow * rows * 4)
    this.texture = new T.DataTexture(this.data, perRow, rows)
    this.texture.colorSpace = T.SRGBColorSpace
    this.texture.magFilter = this.texture.minFilter = T.LinearFilter
    this.texture.wrapS = closed ? T.RepeatWrapping : T.ClampToEdgeWrapping
  }

  set(leds: readonly Rgb[]) {
    leds.forEach((c, i) => {
      this.data.set(c, i * 4)
      this.data[i * 4 + 3] = 255
    })
    this.texture.needsUpdate = true
  }
}

/** Adds light: nothing behind it gets darker, and the picture does not become less transparent. */
export const adds = {
  transparent: true,
  depthWrite: false,
  blending: T.CustomBlending,
  blendSrc: T.OneFactor,
  blendDst: T.OneFactor,
  blendSrcAlpha: T.ZeroFactor,
  blendDstAlpha: T.OneFactor,
} as const

/** A tube or ring whose `uv.x` runs along the LEDs. */
export function ledMaterial(rows: LedRows, row: number, power: number) {
  return new T.ShaderMaterial({
    uniforms: { leds: { value: rows.texture }, row: { value: (row + 0.5) / rows.rows }, power: { value: power } },
    vertexShader: glsl`varying vec2 v; void main() { v = uv; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.); }`,
    fragmentShader: glsl`
      uniform sampler2D leds; uniform float row, power; varying vec2 v;
      void main() {
        vec3 c = texture2D(leds, vec2(v.x, row)).rgb;
        gl_FragColor = vec4(c * power + dot(c, vec3(.33)) * .25 * power, 1.);
      }`,
  })
}

/** Fan blades of frosted plastic: they carry the light of the ring inwards. */
export function bladeMaterial(rows: LedRows, row: number, radius: number) {
  return new T.ShaderMaterial({
    uniforms: {
      leds: { value: rows.texture },
      row: { value: (row + 0.5) / rows.rows },
      radius: { value: radius },
      spin: { value: 0 },
    },
    vertexShader: glsl`
      uniform float spin; varying vec2 p; varying float lean;
      void main() {
        float s = sin(spin), c = cos(spin);
        vec3 q = vec3(position.x * c - position.y * s, position.x * s + position.y * c, position.z);
        p = q.xy; lean = position.z;
        gl_Position = projectionMatrix * modelViewMatrix * vec4(q, 1.);
      }`,
    fragmentShader: glsl`
      uniform sampler2D leds; uniform float row, radius; varying vec2 p; varying float lean;
      void main() {
        float r = length(p) / radius;
        vec3 c = texture2D(leds, vec2(atan(p.y, p.x) / 6.28319 + .5, row)).rgb;
        gl_FragColor = vec4(vec3(.008) + c * (.05 + .75 * r * r * r) * (.65 + 4. * lean), 1.);
      }`,
    side: T.DoubleSide,
  })
}

/** Soft light around a lamp, always turned to the camera. */
export function halo(size: number) {
  const material = new T.ShaderMaterial({
    ...adds,
    uniforms: { colour: { value: new T.Color() }, size: { value: size } },
    vertexShader: glsl`
      uniform float size; varying vec2 v;
      void main() {
        v = position.xy * 2.;
        gl_Position = projectionMatrix * (modelViewMatrix * vec4(0., 0., 0., 1.) + vec4(position.xy * size, 0., 0.));
      }`,
    fragmentShader: glsl`
      uniform vec3 colour; varying vec2 v;
      void main() { float d = max(0., 1. - length(v)); gl_FragColor = vec4(colour * d * d * d, 0.); }`,
  })
  const mesh = new T.Mesh(new T.PlaneGeometry(1, 1), material)
  mesh.frustumCulled = false
  return { mesh, colour: material.uniforms.colour?.value as T.Color }
}
