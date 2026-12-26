// Draws the pillow model of the mod with WebGL.
const Pillow = (() => {
  const canvas = document.getElementById("stage"), gl = canvas.getContext("webgl", { alpha: true, antialias: true, premultipliedAlpha: true });
  const view = { yaw: -.35, pitch: .06, target: -.35, zoom: 1 };
  if (!gl) return { texture() {}, face() {}, onpick() {}, compare() {}, mesh() {}, load() {} };
  const PLACE = .37; // of the two pillows, in halves of the window height
  let sized = null; // shape tab: scale to show next to the original
  let count = 0, ready = false, queued = false, before = 0;
  const VS = `attribute vec3 p,n;attribute vec2 t;uniform mat3 r;uniform vec4 s;uniform float z;varying vec3 N;varying vec2 T;
    void main(){vec3 q=r*p*z;N=r*n;T=t;float w=4.6-q.z;gl_Position=vec4((q.x*s.x+s.z*w),(q.y*s.y+s.w*w),(-q.z*.2)*w,w);}`;
  const FS = `precision highp float;varying vec3 N;varying vec2 T;uniform sampler2D m;uniform float d;
    void main(){vec3 n=normalize(N);vec3 c=texture2D(m,T).rgb;
    float l=max(dot(n,normalize(vec3(-.45,.6,.75))),0.);float f=pow(1.-max(n.z,0.),3.);
    float h=pow(max(dot(n,normalize(vec3(-.3,.45,1.))),0.),24.);
    gl_FragColor=vec4((c*(.42+.72*l)+f*.13+h*.05)*d,1.);}`;
  const prog = gl.createProgram();
  [[gl.VERTEX_SHADER, VS], [gl.FRAGMENT_SHADER, FS]].forEach(([k, src]) => {
    const s = gl.createShader(k); gl.shaderSource(s, src); gl.compileShader(s); gl.attachShader(prog, s);
  });
  gl.linkProgram(prog); gl.useProgram(prog);
  const u = n => gl.getUniformLocation(prog, n), uR = u("r"), uS = u("s"), uZ = u("z"), uD = u("d");
  const tex = [gl.createTexture(), gl.createTexture()], vbo = [gl.createBuffer(), gl.createBuffer()], aniso = gl.getExtension("EXT_texture_filter_anisotropic");
  gl.enable(gl.DEPTH_TEST);

  // Slot 0 is the changed shape, 1 the original to compare with.
  function upload(slot, b) {
    gl.bindBuffer(gl.ARRAY_BUFFER, vbo[slot]);
    gl.bufferData(gl.ARRAY_BUFFER, new Uint8Array(b, 8, new Uint32Array(b, 0, 1)[0] * 32), gl.STATIC_DRAW);
  }
  const attrs = [["p", 3, 0], ["n", 3, 12], ["t", 2, 24]].map(([n, c, o]) => {
    const a = gl.getAttribLocation(prog, n); gl.enableVertexAttribArray(a); return [a, c, o];
  });
  const indices = gl.createBuffer();
  function load(b) {
    const [nv, ni] = new Uint32Array(b, 0, 2); count = ni;
    upload(1, b); upload(0, b);
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, indices);
    gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, new Uint8Array(b, 8 + nv * 32, ni * 2), gl.STATIC_DRAW);
    draw();
  }

  function frame(now) {
    const dt = Math.min(now - before, 250); before = now; queued = false;
    if (!innerWidth) return; // the other editor is showing
    const dpr = Math.min(devicePixelRatio, 2), w = innerWidth, h = innerHeight;
    if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
      canvas.width = Math.round(w * dpr); canvas.height = Math.round(h * dpr);
    }
    gl.viewport(0, 0, canvas.width, canvas.height);
    gl.clearColor(0, 0, 0, 0); gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    if (count && ready) {
      const gap = view.target - view.yaw;
      if (Math.abs(gap) > .002) { view.yaw += gap * (1 - Math.exp(-dt / 110)); draw(); } else view.yaw = view.target;
      const turn = yaw => {
        const cy = Math.cos(yaw), sy = Math.sin(yaw), cx = Math.cos(view.pitch), sx = Math.sin(view.pitch);
        gl.uniformMatrix3fv(uR, false, [cy, sx * sy, -cx * sy, 0, cx, sx, sy, -sx * cy, cx * cy]);
      };
      turn(view.yaw);
      const k = 3.55 * view.zoom; // centred in the area left of the panel
      const put = (slot, scale, x, y, light) => {
        gl.bindBuffer(gl.ARRAY_BUFFER, vbo[slot]); gl.bindTexture(gl.TEXTURE_2D, tex[slot]);
        for (const [a, c, o] of attrs) gl.vertexAttribPointer(a, c, gl.FLOAT, false, 32, o);
        gl.uniform1f(uZ, scale); gl.uniform1f(uD, light);
        gl.uniform4f(uS, k * h / w, k, -452 / w + x * h / w, y);
        gl.drawElements(gl.TRIANGLES, count, gl.UNSIGNED_SHORT, 0);
      };
      if (sized === null) { // the front on the left, the back on the right
        put(0, .88, -PLACE * view.zoom, .05, 1);
        turn(view.yaw + Math.PI); put(0, .88, PLACE * view.zoom, .05, 1);
      }
      else { // original on the left, changed on the right, standing on one line
        const base = .42, half = 3.55 / 4.6 * base;
        put(1, base, -.42, -.62 + half, .45);
        put(0, base * sized, .22, -.62 + half * sized, 1);
      }
    }
  }
  function draw() { if (!queued) { queued = true; requestAnimationFrame(frame); } }

  let last = null, down = null;
  canvas.addEventListener("pointerdown", e => { last = down = e; canvas.setPointerCapture(e.pointerId); });
  canvas.addEventListener("pointermove", e => {
    if (!last) return;
    view.target += (e.clientX - last.clientX) * .009; view.yaw = view.target;
    view.pitch = Math.max(-1.1, Math.min(1.1, view.pitch + (e.clientY - last.clientY) * .006));
    last = e; draw();
  });
  ["pointerup", "pointercancel"].forEach(t => canvas.addEventListener(t, () => { last = null; }));
  canvas.addEventListener("wheel", e => { view.zoom = Math.max(.6, Math.min(2.5, view.zoom * Math.exp(-e.deltaY * .001))); document.body.style.setProperty("--zoom", view.zoom); draw(); }, { passive: true });
  addEventListener("resize", draw);

  return {
    texture(source, slot = 0) {
      gl.bindTexture(gl.TEXTURE_2D, tex[slot]);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, source);
      gl.generateMipmap(gl.TEXTURE_2D);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
      if (aniso) gl.texParameteri(gl.TEXTURE_2D, aniso.TEXTURE_MAX_ANISOTROPY_EXT, 8);
      ready = true; draw();
    },
    load,
    mesh(b) { upload(0, b); draw(); },
    compare(scale) { sized = scale; draw(); },
    // A click, not a drag: which side was meant?
    onpick(tell) {
      canvas.addEventListener("click", e => {
        if (sized === null && down && Math.hypot(e.clientX - down.clientX, e.clientY - down.clientY) < 4) tell(e.clientX < (innerWidth - 452) / 2 ? "front" : "back");
      });
    },
    face() { // turns the short way round, so that both sides are seen
      const base = -.35, turn = 2 * Math.PI;
      view.target = base + Math.round((view.yaw - base) / turn) * turn; draw();
    },
  };
})();
