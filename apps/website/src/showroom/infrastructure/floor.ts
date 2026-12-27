// The desk itself: black and satin. It mirrors what stands on it and catches the light of the lamps.
import * as T from 'three'

const glsl = String.raw
const POOLS = 16

export class Floor {
  readonly mesh: T.Mesh
  private readonly mirror = new T.WebGLRenderTarget(512, 512, {
    type: T.HalfFloatType,
    generateMipmaps: true,
    minFilter: T.LinearMipmapLinearFilter,
  })
  private readonly eye = new T.PerspectiveCamera()
  private readonly places = Array.from({ length: POOLS }, () => new T.Vector4(0, 0, 0, 1))
  private readonly colours = Array.from({ length: POOLS }, () => new T.Color(0))
  private readonly material = new T.ShaderMaterial({
    transparent: true,
    depthWrite: false,
    blending: T.CustomBlending,
    blendSrc: T.OneFactor,
    blendDst: T.OneMinusSrcAlphaFactor,
    uniforms: {
      mirror: { value: this.mirror.texture },
      project: { value: new T.Matrix4() },
      places: { value: this.places },
      colours: { value: this.colours },
      mirrors: { value: 1 },
    },
    vertexShader: glsl`
      uniform mat4 project; varying vec4 m; varying vec3 w;
      void main() {
        vec4 p = modelMatrix * vec4(position, 1.);
        w = p.xyz; m = project * p;
        gl_Position = projectionMatrix * viewMatrix * p;
      }`,
    fragmentShader: glsl`
      uniform sampler2D mirror; uniform vec4 places[${POOLS}]; uniform vec3 colours[${POOLS}]; uniform float mirrors;
      varying vec4 m; varying vec3 w;
      void main() {
        vec3 c = vec3(0.);
        for (int i = 0; i < ${POOLS}; i++) {
          vec3 d = places[i].xyz - w;
          float q = dot(d, d);
          // light that falls on the desk: less the flatter and the further
          c += colours[i] * d.y / (q * sqrt(q) + .15) * places[i].w;
        }
        c *= .05;
        if (mirrors > .5) {
          vec2 at = m.xy / m.w;
          vec3 r = vec3(0.);
          for (int i = 0; i < 7; i++) {
            float k = float(i);
            r += textureLod(mirror, at + vec2(0., -.012 * k), 1.2 + .45 * k).rgb * (1. - k / 9.);
          }
          vec3 v = normalize(cameraPosition - w);
          c += r / 4.7 * mix(.55, .1, pow(max(v.y, 0.), .6));
        }
        float far = smoothstep(9., 3.2, length((w.xz - vec2(0., .8)) * vec2(.8, 1.)));
        gl_FragColor = vec4(c * far, far * .96);
      }`,
  })

  constructor() {
    this.mesh = new T.Mesh(new T.PlaneGeometry(24, 24).rotateX(-Math.PI / 2), this.material)
    this.mesh.renderOrder = -1
  }

  /** A lamp above the desk; its colour is changed in place. */
  pool(i: number, x: number, y: number, z: number, power: number) {
    this.places[i]?.set(x, y, z, power)
    return this.colours[i] ?? new T.Color()
  }

  resize(width: number, height: number, mirrors: boolean) {
    if (this.material.uniforms.mirrors) this.material.uniforms.mirrors.value = mirrors ? 1 : 0
    if (mirrors) this.mirror.setSize(Math.ceil(width / 2.5), Math.ceil(height / 2.5))
  }

  /** Draws what the desk mirrors: the scene, seen from below the desk. */
  reflect(renderer: T.WebGLRenderer, scene: T.Scene, camera: T.PerspectiveCamera, target: T.Vector3) {
    this.eye.fov = Math.min(100, camera.fov * 1.7)
    this.eye.aspect = this.mirror.width / this.mirror.height
    this.eye.near = 0.5
    this.eye.far = 60
    this.eye.updateProjectionMatrix()
    this.eye.position.set(camera.position.x, -camera.position.y, camera.position.z)
    this.eye.lookAt(target.x, -target.y, target.z)
    this.eye.updateMatrixWorld()
    const project = this.material.uniforms.project?.value as T.Matrix4
    project.set(0.5, 0, 0, 0.5, 0, 0.5, 0, 0.5, 0, 0, 0.5, 0.5, 0, 0, 0, 1)
    project.multiply(this.eye.projectionMatrix).multiply(this.eye.matrixWorldInverse)
    this.mesh.visible = false
    renderer.setRenderTarget(this.mirror)
    renderer.setClearColor(0, 0)
    renderer.clear()
    renderer.render(scene, this.eye)
    this.mesh.visible = true
  }
}
