const VERT = `attribute vec2 p; void main() { gl_Position = vec4(p, 0., 1.); }`
const FRAG = `precision highp float;
uniform vec2 size; uniform float at;
float h(vec2 p) { p = fract(p * vec2(.1031, .1130)); p += dot(p, p.yx + 33.33); return fract((p.x + p.y) * p.x * 7.31); }
float n(float x) { float i = floor(x), f = fract(x); f = f * f * (3. - 2. * f); return mix(h(vec2(i, 7.)), h(vec2(i + 1., 7.)), f); }
float path(float x) { return .5 + .34 * (n(x * 1.3) - .5) + .14 * (n(x * 4.7 + 9.) - .5) + .04 * (n(x * 19. + 3.) - .5); }
void main() {
  vec2 cell = vec2(5., 9.) * max(1., size.y / 1000.);
  vec2 g = floor(gl_FragCoord.xy / cell), rows = size / cell;
  float x = g.x / rows.y + at, y = g.y / rows.y, price = path(x);
  // resting orders: rows that hold for a while and thin out near the price
  float hold = floor(x * 2.2 + h(vec2(g.y, 1.)) * 5.);
  float wall = pow(h(vec2(g.y, hold)), 9.) * (.75 + .25 * h(g + floor(at * 40.)));
  float far = abs(y - price);
  float v = wall * smoothstep(.012, .07, far) + .13 * h(vec2(g.y, floor(x * 30.))) * exp(-far * 5.);
  vec3 c = vec3(.035, .051, .078);
  c += v * mix(vec3(.05, .34, .5), vec3(.45, .95, 1.), v);
  c += smoothstep(.75, 1., v) * vec3(.5, .35, .1);
  // the last price
  float fine = path(gl_FragCoord.x / cell.x / rows.y + at);
  c = mix(c, vec3(.92, .97, 1.), .8 * smoothstep(2.2, .6, abs(gl_FragCoord.y - fine * size.y)));
  // quiet where the title stands
  float open = smoothstep(.3, .75, gl_FragCoord.x / size.x);
  gl_FragColor = vec4(mix(vec3(.035, .051, .078), c, .12 + .7 * open), 1.);
}`

export function sky(canvas) {
  const gl = canvas.getContext('webgl', { preserveDrawingBuffer: true, antialias: false, powerPreference: 'low-power' })
  if (!gl) return () => {}
  const made = gl.createProgram()
  for (const [kind, text] of [[gl.VERTEX_SHADER, VERT], [gl.FRAGMENT_SHADER, FRAG]]) {
    const s = gl.createShader(kind)
    gl.shaderSource(s, text)
    gl.compileShader(s)
    gl.attachShader(made, s)
  }
  gl.linkProgram(made)
  if (!gl.getProgramParameter(made, gl.LINK_STATUS)) return () => {}
  gl.useProgram(made)
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer())
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW)
  gl.enableVertexAttribArray(0)
  gl.vertexAttribPointer(gl.getAttribLocation(made, 'p'), 2, gl.FLOAT, false, 0, 0)
  const [size, at] = ['size', 'at'].map((u) => gl.getUniformLocation(made, u))
  let now = 3, frame = 0
  const draw = () => {
    const [w, h] = [innerWidth, innerHeight]
    if (canvas.width !== w || canvas.height !== h) [canvas.width, canvas.height] = [w, h]
    gl.viewport(0, 0, w, h)
    gl.uniform2f(size, w, h)
    gl.uniform1f(at, now)
    gl.drawArrays(gl.TRIANGLES, 0, 3)
  }
  addEventListener('resize', draw)
  draw()
  return (to) => {
    cancelAnimationFrame(frame)
    const from = now, start = performance.now(), time = matchMedia('(prefers-reduced-motion: reduce)').matches ? 1 : 900
    const step = (t) => {
      const k = Math.min(1, Math.max(0, (t - start) / time))
      now = from + (3 + to * 1.7 - from) * (1 - (1 - k) ** 3)
      draw()
      if (k < 1) frame = requestAnimationFrame(step)
    }
    frame = requestAnimationFrame(step)
  }
}
