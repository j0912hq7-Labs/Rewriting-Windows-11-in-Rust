/* RustWindows11 · Venom Symbiote, Liquid Metal & Non-Newtonian Fluid WebGL2 Engine
   Two-pass RGBA16F SDF -> Studio Matcap/Fresnel/Refraction pipeline with automatic
   single-pass WebGL2 fallback (no float FBO required) and static fallback for reduced motion. */
(() => {
  'use strict';

  const canvas = document.querySelector('#venom-canvas') || document.querySelector('#alloy');
  if (!canvas) return;

  canvas.style.touchAction = 'pan-y';

  const Q = new URLSearchParams(location.search);
  const still = matchMedia('(prefers-reduced-motion: reduce)');

  const PRESETS = {
    'obsidian-symbiote': {
      rareMix: 0.24,
      obsidianDepth: 0.92,
      specularBoost: 1.18,
      fresnelPower: 3.4,
      emberScale: 0.62,
      rimTint: [0.80, 0.87, 0.98],
      emberTint: [1.0, 0.36, 0.12],
      viscosity: 0.56,
      shearThreshold: 0.36,
      tension: 0.64,
      emberGlow: 0.52,
    },
    'liquid-titanium': {
      rareMix: 0.74,
      obsidianDepth: 0.48,
      specularBoost: 1.32,
      fresnelPower: 2.7,
      emberScale: 0.34,
      rimTint: [0.86, 0.91, 1.0],
      emberTint: [1.0, 0.44, 0.18],
      viscosity: 0.42,
      shearThreshold: 0.30,
      tension: 0.76,
      emberGlow: 0.32,
    },
    'palladium-ember': {
      rareMix: 0.46,
      obsidianDepth: 0.76,
      specularBoost: 1.24,
      fresnelPower: 3.1,
      emberScale: 1.0,
      rimTint: [0.84, 0.88, 0.96],
      emberTint: [1.0, 0.39, 0.14],
      viscosity: 0.52,
      shearThreshold: 0.32,
      tension: 0.60,
      emberGlow: 0.82,
    },
    'iridium-obsidian': {
      rareMix: 0.38,
      obsidianDepth: 0.88,
      specularBoost: 1.15,
      fresnelPower: 3.8,
      emberScale: 0.42,
      rimTint: [0.74, 0.83, 0.97],
      emberTint: [0.98, 0.35, 0.12],
      viscosity: 0.74,
      shearThreshold: 0.46,
      tension: 0.52,
      emberGlow: 0.40,
    },
  };

  let activePreset = 'obsidian-symbiote';
  const physics = {
    viscosity: PRESETS[activePreset].viscosity,
    shearThreshold: PRESETS[activePreset].shearThreshold,
    tension: PRESETS[activePreset].tension,
    emberGlow: PRESETS[activePreset].emberGlow,
  };

  const stateInfo = {
    mode: 'static',
    preset: activePreset,
    physics: { ...physics },
    paused: false,
    visible: false,
    shear: 0,
    frameTimeMs: 0,
    contextLost: false,
  };

  const clamp = (x, a, b) => Math.min(b, Math.max(a, x));
  const lerp = (a, b, t) => a + (b - a) * t;
  const smoothstep = (a, b, x) => {
    const t = clamp((x - a) / (b - a), 0, 1);
    return t * t * (3 - 2 * t);
  };

  window.VenomEngine = {
    setPreset(name) {
      if (!PRESETS[name]) return false;
      activePreset = name;
      const p = PRESETS[name];
      physics.viscosity = p.viscosity;
      physics.shearThreshold = p.shearThreshold;
      physics.tension = p.tension;
      physics.emberGlow = p.emberGlow;
      stateInfo.preset = name;
      stateInfo.physics = { ...physics };
      return true;
    },
    setPhysics(opts = {}) {
      if (!opts || typeof opts !== 'object') return false;
      if (Number.isFinite(opts.viscosity)) physics.viscosity = clamp(opts.viscosity, 0.1, 1.0);
      if (Number.isFinite(opts.shearThreshold)) physics.shearThreshold = clamp(opts.shearThreshold, 0.1, 1.0);
      if (Number.isFinite(opts.tension)) physics.tension = clamp(opts.tension, 0.1, 1.0);
      if (Number.isFinite(opts.emberGlow)) physics.emberGlow = clamp(opts.emberGlow, 0.0, 1.0);
      stateInfo.physics = { ...physics };
      return true;
    },
    getState() {
      return {
        ...stateInfo,
        physics: { ...physics },
        presets: Object.keys(PRESETS),
      };
    },
  };

  if (navigator.connection?.saveData || Q.has('plain')) return;

  // Shared GLSL helpers & sculpted symbiote SDF library
  const VS = `#version 300 es
  void main() {
    vec2 p = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2);
    gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0);
  }`;

  const CORE_GLSL = `
  precision highp float;
  precision highp sampler2D;

  float ss(float a, float b, float x) {
    float t = clamp((x - a) / (b - a), 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
  }

  // Curved tapered symbiote barb / tendril SDF with analytic normal & skin bleed
  void evalBarb(vec2 p, vec4 a, vec4 b, vec4 c, float pxTol, out float dOut, out vec2 nOut, out float skinOut) {
    vec2 ax = a.zw;
    float L = max(length(ax), 1e-3);
    vec2 u = ax / L;
    vec2 z = p - a.xy;
    float h = clamp(dot(z, u) / L, 0.0, 1.0);
    float w = h * h;
    h = clamp(dot(z - c.xy * w, u) / L, 0.0, 1.0);
    w = h * h;
    h = clamp(dot(z - c.xy * w, u) / L, 0.0, 1.0);
    w = h * h;

    vec2 v = z - ax * h - c.xy * w;
    float l = length(v);
    float g = 1.0 - h;
    float g3 = g * g * g;
    float h4 = h * h * h * h;
    float rm = max(b.y, pxTol);
    float ra = max(b.x - rm, 0.0);
    float rb = max(b.z - rm, 0.0);
    // Neck thinning + tip taper (non-Newtonian filament pinch)
    float r = rm + ra * (b.w * g + (1.0 - b.w) * g3 * g) + rb * h4 * h;
    float slope = clamp((5.0 * rb * h4 - ra * (b.w + 4.0 * (1.0 - b.w) * g3)) / L, -1.6, 1.6);
    slope *= min(1.0, L / (b.x * 1.4 + 0.01));

    dOut = (l - r) / sqrt(1.0 + slope * slope * 0.5);
    vec2 rad = v / max(l, 1e-4) * clamp(l / max(r, 1e-4), 0.0, 1.0);
    nOut = (rad - u * slope) / sqrt(1.0 + slope * slope);

    // Sharp anisotropic edge highlight near razor tip
    vec2 up = vec2(-u.y, u.x);
    up *= (dot(up, vec2(-0.62, -0.78)) < 0.0) ? -1.0 : 1.0;
    nOut = mix(up * 0.92 - u * slope * 0.22, nOut, ss(1.2, 4.4, r / max(pxTol, 1e-4)));
    skinOut = c.z;
  }

  // Smooth-union with normal and material/skin blending
  void sminBody(inout float d, inout vec2 n, inout float skin, float e, vec2 m, float sVal, float k) {
    k = max(k, 0.002);
    float h = max(k - abs(d - e), 0.0) / k;
    float w = e < d ? 1.0 - 0.5 * h : 0.5 * h;
    d = min(d, e) - h * h * k * 0.25;
    n = mix(n, m, w);
    skin = mix(skin, sVal, w);
  }

  // Swept curved capsule ribbon for organic symbiote crown & rare-metal veins (NO spherical blobs, zero tip pinch artifacts)
  void evalRibbon(vec2 p, vec2 p0, vec2 p1, vec2 ctrl, float r0, float r1, float pinch, out float dOut, out vec2 nOut) {
    vec2 d1 = p1 - p0;
    float len = max(length(d1), 1e-4);
    vec2 u = d1 / len;
    // Robust 5-step projection onto quadratic arch
    float h = clamp(dot(p - p0, u) / len, 0.0, 1.0);
    for (int it = 0; it < 4; it++) {
      float arch = 4.0 * h * (1.0 - h);
      vec2 sp = p0 + d1 * h + ctrl * arch;
      vec2 tp = d1 + ctrl * (4.0 - 8.0 * h);
      float denom = max(dot(tp, tp), 1e-4);
      h = clamp(h + dot(p - sp, tp) / denom * 0.65, 0.0, 1.0);
    }

    float arch = 4.0 * h * (1.0 - h);
    vec2 spine = p0 + d1 * h + ctrl * arch;
    vec2 tang = normalize(d1 + ctrl * (4.0 - 8.0 * h) + 1e-5);
    vec2 v = p - spine;
    float l = length(v);
    float g = 1.0 - h;
    float wPinch = min(pinch, 0.16);
    float waist = 1.0 - wPinch * arch;
    float tSmooth = h * h * (3.0 - 2.0 * h);
    float r = mix(r0, max(r1, 0.018), tSmooth) * waist;
    float dr = ((max(r1, 0.018) - r0) * 6.0 * h * g * waist - mix(r0, max(r1, 0.018), tSmooth) * wPinch * (4.0 - 8.0 * h)) / len;
    dr = clamp(dr, -1.2, 1.2);

    dOut = (l - r) / sqrt(1.0 + dr * dr * 0.5);
    vec2 rad = v / max(l, 1e-4) * clamp(l / max(r, 1e-4), 0.0, 1.0);
    nOut = (rad - tang * dr) / sqrt(1.0 + dr * dr);
  }

  // Evaluate the main sculptural Venom symbiote + liquid metal monolith in normalized [-1, 1] coords
  void evalCoreMass(vec2 p, float T, vec4 ptr, vec4 phys, out float d, out vec2 n, out float skin, out float ridgeOut) {
    // ptr = (px, py, shear, tensionFactor)
    // phys = (viscosity, tension, shearImpulse, unused)
    float shear = ptr.z;
    float kPool = mix(0.17, 0.062, phys.y) * (1.0 - 0.34 * clamp(shear, 0.0, 1.0));
    float breath = 0.016 * sin(T * 1.15) + 0.009 * cos(T * 1.85);
    vec2 pull = (ptr.xy - p) * exp(-dot(ptr.xy - p, ptr.xy - p) * 2.6) * (0.06 + 0.14 * shear);
    vec2 q = p - pull * 0.40;

    d = 10.0;
    n = vec2(0.0);
    skin = 1.0;

    // 1. Grounded non-Newtonian obsidian meniscus pool (heavy sculpted base)
    vec2 baseC = vec2(0.0, -0.37);
    vec2 bScale = vec2(0.47 + breath, 0.115 - 0.010 * sin(T * 1.4));
    vec2 bv = (q - baseC) / bScale;
    float bl = length(bv);
    float bWave = 0.032 * sin(q.x * 8.0 + T * 1.3) + 0.018 * cos(q.x * 14.0 - T * 1.7);
    float bd = (bl - 1.0 + bWave * 0.22) * min(bScale.x, bScale.y);
    vec2 bnDir = (bv / bScale);
    bnDir = bnDir / max(length(bnDir), 1e-4);
    vec2 bn = (bnDir * clamp(bl, 0.0, 0.96)) + vec2(bWave * 0.22, -0.08 * clamp(bl, 0.0, 1.0));
    bn *= min(1.0, 0.96 / max(length(bn), 1e-4));
    sminBody(d, n, skin, bd, bn, 0.92, kPool);

    // 2. Dense visceral symbiote core monolith (unifies torso so there is no hollow pocket)
    float e; vec2 m;
    evalRibbon(
      q,
      vec2(-0.02, -0.34),
      vec2(0.10 + 0.025 * sin(T * 0.85), 0.26 + 0.02 * cos(T * 1.05)),
      vec2(-0.05, 0.04),
      0.27, 0.16, 0.14, e, m
    );
    sminBody(d, n, skin, e, m, 1.0, kPool * 0.98);

    // 3. Sweeping rare-metal liquid titanium crescent blade wrapping torso (skin < 0 -> rare metal)
    evalRibbon(
      q,
      vec2(-0.34, -0.24),
      vec2(0.24 + 0.025 * cos(T * 1.05), 0.52 + 0.03 * sin(T * 0.85)),
      vec2(-0.06, 0.16 + 0.02 * sin(T * 1.2)),
      0.115, 0.016, 0.14, e, m
    );
    sminBody(d, n, skin, e, m, -0.96, kPool * 0.58);

    // 4. Right predatory symbiote fin / shoulder sweep
    evalRibbon(
      q,
      vec2(0.16, -0.32),
      vec2(0.42 + 0.025 * sin(T * 1.2), 0.36 + 0.025 * cos(T * 1.1)),
      vec2(0.13, 0.08),
      0.15, 0.022, 0.16, e, m
    );
    sminBody(d, n, skin, e, m, 0.96, kPool * 0.72);

    // 5. Left coiled obsidian tendril crest reaching upward-left
    evalRibbon(
      q,
      vec2(-0.18, -0.30),
      vec2(-0.40 + 0.025 * sin(T * 1.4), 0.38 + 0.025 * cos(T * 1.0)),
      vec2(-0.14, 0.12),
      0.135, 0.024, 0.16, e, m
    );
    sminBody(d, n, skin, e, m, 0.90, kPool * 0.72);

    // 6. Upper crown obsidian spire (asymmetric apex)
    evalRibbon(
      q,
      vec2(0.0, 0.04),
      vec2(-0.14 + 0.02 * cos(T * 1.3), 0.58 + 0.02 * sin(T * 1.1)),
      vec2(-0.09, 0.08),
      0.095, 0.020, 0.15, e, m
    );
    sminBody(d, n, skin, e, m, 0.92, kPool * 0.62);

    // 7. Lower rare-metal cross-blade (catches cold titanium studio slit)
    evalRibbon(
      q,
      vec2(-0.32, -0.14),
      vec2(0.36, -0.16 + 0.025 * cos(T * 1.25)),
      vec2(0.02, -0.11),
      0.078, 0.026, 0.14, e, m
    );
    sminBody(d, n, skin, e, m, -0.98, kPool * 0.50);

    // 8. Diagonal liquid-titanium fascia wrapping across chest
    evalRibbon(
      q,
      vec2(-0.18, 0.18),
      vec2(0.24, -0.06 + 0.02 * sin(T * 1.1)),
      vec2(0.04, 0.05),
      0.082, 0.026, 0.14, e, m
    );
    sminBody(d, n, skin, e, m, -0.88, kPool * 0.62);

    // 9. Lower-left lateral symbiote spur
    evalRibbon(
      q,
      vec2(-0.28, -0.34),
      vec2(-0.54 + 0.02 * sin(T * 1.5), -0.06 + 0.02 * cos(T * 1.2)),
      vec2(-0.09, 0.05),
      0.074, 0.020, 0.14, e, m
    );
    sminBody(d, n, skin, e, m, 0.96, kPool * 0.56);

    // 10. Lower-right lateral symbiote spur
    evalRibbon(
      q,
      vec2(0.28, -0.34),
      vec2(0.54 + 0.02 * cos(T * 1.4), -0.02 + 0.02 * sin(T * 1.3)),
      vec2(0.10, 0.04),
      0.072, 0.020, 0.14, e, m
    );
    sminBody(d, n, skin, e, m, 0.96, kPool * 0.56);

    // 11. Organic helical symbiote muscle striations (singularity-free, preserve 2.5D dome slope!)
    float phase = q.y * 10.5 + q.x * 7.5 + T * 1.35 + 1.3 * sin(q.x * 5.2 - q.y * 4.4);
    float conv = sin(phase) * cos(q.x * 9.0 - q.y * 6.0 - T * 0.95);
    float ridgeMask = ss(0.03, -0.14, d);
    float ridgeAmt = (0.011 + 0.022 * shear) * conv * ridgeMask;
    d += ridgeAmt * 0.34;
    vec2 striationDir = normalize(vec2(7.5 + 6.7 * cos(q.x * 5.2 - q.y * 4.4), 10.5) + 1e-4);
    n += striationDir * ridgeAmt * 3.2;
    float nl = length(n);
    if (nl > 0.982) n *= 0.982 / nl;
    ridgeOut = clamp(0.5 + 0.5 * conv, 0.0, 1.0) * ridgeMask;
  }
  `;

  // Pass 1 (Two-Pass): Compute RGBA16F field (d, nx, ny, skin/ridge) + RGBA8 nearest barb IDs
  const FIELD_FS = `#version 300 es
  ${CORE_GLSL}
  uniform vec2 V;
  uniform float T;
  uniform vec4 ptr;
  uniform vec4 phys;
  uniform int nb;
  uniform vec4 Ba[12];
  uniform vec4 Bb[12];
  uniform vec4 Bc[12];

  layout(location = 0) out vec4 outFld;
  layout(location = 1) out vec4 outId;

  void main() {
    // Map fragment to centered normalized coordinates [-1, 1] (y up)
    vec2 uv = gl_FragCoord.xy / V;
    vec2 p = (uv - 0.5) * 2.0;
    p.x *= V.x / max(V.y, 1.0);

    float d, skin, ridge;
    vec2 n;
    evalCoreMass(p, T, ptr, phys, d, n, skin, ridge);

    // Find 2 nearest high-shear barbs for crisp full-res evaluation in SHOW pass
    float e1 = 8.0, e2 = 8.0;
    int i1 = -1, i2 = -1;
    float pxTol = 2.0 / max(V.y, 1.0);
    for (int i = 0; i < 12; i++) {
      if (i >= nb) break;
      vec4 a = Ba[i];
      if (length(p - a.xy) > length(a.zw) + Bb[i].x + length(Bc[i].xy) + 0.28) continue;
      float eb, sk;
      vec2 nbv;
      evalBarb(p, a, Bb[i], Bc[i], pxTol, eb, nbv, sk);
      if (eb < e1) {
        e2 = e1; i2 = i1;
        e1 = eb; i1 = i;
      } else if (eb < e2) {
        e2 = eb; i2 = i;
      }
    }

    // Encode skin + ridge cleanly into outFld.w ([-1, 1]) and outId.r
    outFld = vec4(d, n.x, n.y, clamp(skin, -1.0, 1.0));
    outId = vec4(clamp(ridge, 0.0, 1.0), float(i1 + 1) / 255.0, float(i2 + 1) / 255.0, 1.0);
  }`;

  // Pass 2 (Two-Pass): Full-res lighting, matcap refraction, barbs, floor ripples & Rust-ember rim
  const SHOW_FS = `#version 300 es
  ${CORE_GLSL}
  uniform vec2 V;
  uniform float T;
  uniform vec4 ptr;
  uniform vec4 phys;
  uniform vec4 matCfg;   // (rareMix, obsidianDepth, specularBoost, fresnelPower)
  uniform vec4 emberCfg; // (emberGlow, emberR, emberG, emberB)
  uniform vec4 rimCol;   // (r, g, b, unused)
  uniform vec4 rip[4];   // (rx, ry, age, amp)
  uniform int nb;
  uniform vec4 Ba[12];
  uniform vec4 Bb[12];
  uniform vec4 Bc[12];
  uniform sampler2D fld;
  uniform sampler2D idt;
  uniform sampler2D matVenom;
  uniform sampler2D matRare;

  out vec4 pixel;

  vec3 sampleMatcap(sampler2D tex, vec2 n, vec2 p, float anisoScale) {
    float l = length(n);
    vec2 nn = n * min(1.0, 0.992 / max(l, 1e-4));
    vec2 m = nn + vec2(0.18, 0.14) * p * (1.0 - l * l)
             + anisoScale * (1.0 - l * l) * vec2(sin(p.y * 8.0 + T * 0.55), cos(p.x * 7.5 - T * 0.45));
    m *= min(1.0, 0.985 / max(length(m), 1e-4));
    return texture(tex, 0.5 + m * 0.485).rgb;
  }

  vec3 shadeSurface(vec2 p, float d, vec2 n, float skin, float ridge, float pxTol) {
    float l = clamp(length(n), 0.0, 0.999);
    float z = sqrt(max(1.0 - l * l, 0.0));
    vec3 N = normalize(vec3(n, max(z, 0.06)));
    vec3 Vdir = normalize(vec3(-p * 0.12, 1.0));
    float ndv = clamp(dot(N, Vdir), 0.0, 1.0);
    float fresnel = pow(1.0 - ndv, matCfg.w);

    vec3 cVenom = sampleMatcap(matVenom, n, p, 0.022);
    vec3 cRare = sampleMatcap(matRare, n, p, 0.030);

    // skin > 0 => deep obsidian symbiote; skin < 0 => rare liquid titanium/rhodium core
    float baseRare = ss(0.35, -0.55, skin) * (0.45 + 0.55 * matCfg.x);
    float presetRare = max(0.0, matCfg.x - 0.30) * 1.45 * (0.45 + 0.55 * ss(1.05, 0.0, skin));
    float rareWeight = clamp(baseRare + presetRare + ridge * 0.24 * matCfg.x, 0.0, 1.0);
    vec3 col = mix(cVenom * (1.08 - 0.24 * matCfg.y), cRare * matCfg.z * 1.38, rareWeight);

    // Cold titanium grazing edge
    col += rimCol.rgb * fresnel * (0.46 + 0.32 * ptr.z);

    // Anisotropic directional micro-specular on ridge crests
    float crest = pow(max(0.0, dot(N, normalize(vec3(-0.48, 0.68, 0.55)))), 16.0);
    col += vec3(0.92, 0.96, 1.0) * crest * (0.36 + 0.34 * rareWeight);

    // Controlled molten Rust-ember rim accent (< 8% area, along lower-right & upper-right grazing crest + high shear tips)
    float rimEmber = ss(-0.10, 0.65, n.x) * ss(0.75, -0.45, n.y);
    float shearCrest = clamp(ptr.z, 0.0, 1.2) * (ridge * 0.75 + 0.35);
    float emberMask = clamp(fresnel * rimEmber * 2.25 + fresnel * shearCrest * 1.15, 0.0, 1.0);
    col += emberCfg.yzw * emberMask * emberCfg.x * 1.28;

    // Subtle internal AO near deep crevices
    float ao = ss(-0.18, 0.0, d);
    col *= mix(0.76, 1.0, ao);
    return col;
  }

  void main() {
    vec2 uv = gl_FragCoord.xy / V;
    vec2 p = (uv - 0.5) * 2.0;
    p.x *= V.x / max(V.y, 1.0);
    float pxTol = 2.0 / max(V.y, 1.0);

    vec4 f = texture(fld, uv);
    vec4 idTex = texture(idt, uv);
    float d = f.x;
    vec2 n = f.yz;
    float skin = f.w;
    float ridge = idTex.r;

    // Re-evaluate nearest 2 shear-thickening barbs at full native DPR for razor tips
    int i1 = int(idTex.g * 255.0 + 0.5) - 1;
    int i2 = int(idTex.b * 255.0 + 0.5) - 1;
    float kBarb = mix(0.085, 0.032, phys.y);

    for (int slot = 0; slot < 2; slot++) {
      int idx = (slot == 0) ? i1 : i2;
      if (idx < 0 || idx >= nb) continue;
      for (int i = 0; i < 12; i++) {
        if (i == idx) {
          float eb, sk;
          vec2 nbv;
          evalBarb(p, Ba[i], Bb[i], Bc[i], pxTol, eb, nbv, sk);
          sminBody(d, n, skin, eb, nbv, sk, kBarb);
          break;
        }
      }
    }

    float bodyAlpha = clamp(0.5 - d / (pxTol * 1.35), 0.0, 1.0);

    // Subtle obsidian pool shadow + strike ripples beneath the monolith
    float floorY = -0.49;
    float poolDist = length(vec2(p.x * 0.85, (p.y - floorY) * 3.1));
    float shadowAlpha = ss(0.74, 0.12, poolDist) * 0.62;
    vec3 floorCol = vec3(0.015, 0.018, 0.026);

    float ripGlow = 0.0;
    for (int i = 0; i < 4; i++) {
      if (rip[i].w <= 0.0) continue;
      vec2 re = (p - rip[i].xy) * vec2(1.0, 2.2);
      float rl = length(re);
      float radius = rip[i].z * 0.72;
      float ring = cos((rl - radius) * 34.0) * exp(-abs(rl - radius) * 14.0) * exp(-rip[i].z * 2.1);
      ripGlow += max(ring, 0.0) * rip[i].w * ss(0.0, 0.08, rip[i].z) * ss(0.95, 0.1, rl);
    }
    floorCol += rimCol.rgb * ripGlow * 0.35 + emberCfg.yzw * ripGlow * emberCfg.x * 0.16;

    vec3 bodyCol = (bodyAlpha > 0.001) ? shadeSurface(p, d, n, skin, ridge, pxTol) : vec3(0.0);

    // Soft outer corona / Fresnel aura around high-shear edge
    float aura = exp(-max(d, 0.0) * 28.0) * (0.06 + 0.12 * ptr.z);
    vec3 auraCol = mix(rimCol.rgb * 0.38, emberCfg.yzw * 0.42, clamp(ptr.z * 0.5, 0.0, 0.4)) * aura;

    float bgAlpha = clamp(shadowAlpha + ripGlow * 0.28 + aura * 0.65, 0.0, 0.88);
    vec3 bgCol = floorCol * shadowAlpha + auraCol;

    vec3 finalCol = mix(bgCol, bodyCol, bodyAlpha);
    float finalAlpha = max(bodyAlpha, bgAlpha);

    // Subtle film-grain dither to eliminate dark banding
    float dither = (fract(52.9829 * fract(dot(gl_FragCoord.xy, vec2(0.06711, 0.005837)))) - 0.5) * 0.006;
    finalCol = clamp(finalCol + dither * finalAlpha, 0.0, 1.0);
    pixel = vec4(finalCol * finalAlpha, finalAlpha);
  }`;

  // Single-Pass Fallback WebGL2 Shader (no float FBO required)
  const SINGLE_PASS_FS = `#version 300 es
  ${CORE_GLSL}
  uniform vec2 V;
  uniform float T;
  uniform vec4 ptr;
  uniform vec4 phys;
  uniform vec4 matCfg;
  uniform vec4 emberCfg;
  uniform vec4 rimCol;
  uniform vec4 rip[4];
  uniform int nb;
  uniform vec4 Ba[8];
  uniform vec4 Bb[8];
  uniform vec4 Bc[8];
  uniform sampler2D matVenom;
  uniform sampler2D matRare;

  out vec4 pixel;

  vec3 sampleMatcap(sampler2D tex, vec2 n, vec2 p, float anisoScale) {
    float l = length(n);
    vec2 nn = n * min(1.0, 0.992 / max(l, 1e-4));
    vec2 m = nn + vec2(0.18, 0.14) * p * (1.0 - l * l)
             + anisoScale * (1.0 - l * l) * vec2(sin(p.y * 8.0 + T * 0.55), cos(p.x * 7.5 - T * 0.45));
    m *= min(1.0, 0.985 / max(length(m), 1e-4));
    return texture(tex, 0.5 + m * 0.485).rgb;
  }

  void main() {
    vec2 uv = gl_FragCoord.xy / V;
    vec2 p = (uv - 0.5) * 2.0;
    p.x *= V.x / max(V.y, 1.0);
    float pxTol = 2.0 / max(V.y, 1.0);

    float d, skin, ridge;
    vec2 n;
    evalCoreMass(p, T, ptr, phys, d, n, skin, ridge);

    float kBarb = mix(0.085, 0.032, phys.y);
    for (int i = 0; i < 8; i++) {
      if (i >= nb) break;
      vec4 a = Ba[i];
      if (length(p - a.xy) > length(a.zw) + Bb[i].x + length(Bc[i].xy) + 0.25) continue;
      float eb, sk;
      vec2 nbv;
      evalBarb(p, a, Bb[i], Bc[i], pxTol, eb, nbv, sk);
      sminBody(d, n, skin, eb, nbv, sk, kBarb);
    }

    float bodyAlpha = clamp(0.5 - d / (pxTol * 1.4), 0.0, 1.0);
    float floorY = -0.49;
    float poolDist = length(vec2(p.x * 0.85, (p.y - floorY) * 3.1));
    float shadowAlpha = ss(0.74, 0.12, poolDist) * 0.62;
    vec3 floorCol = vec3(0.015, 0.018, 0.026);

    float ripGlow = 0.0;
    for (int i = 0; i < 4; i++) {
      if (rip[i].w <= 0.0) continue;
      vec2 re = (p - rip[i].xy) * vec2(1.0, 2.2);
      float rl = length(re);
      float radius = rip[i].z * 0.72;
      float ring = cos((rl - radius) * 34.0) * exp(-abs(rl - radius) * 14.0) * exp(-rip[i].z * 2.1);
      ripGlow += max(ring, 0.0) * rip[i].w * ss(0.0, 0.08, rip[i].z) * ss(0.95, 0.1, rl);
    }
    floorCol += rimCol.rgb * ripGlow * 0.35 + emberCfg.yzw * ripGlow * emberCfg.x * 0.16;

    vec3 bodyCol = vec3(0.0);
    if (bodyAlpha > 0.001) {
      float l = clamp(length(n), 0.0, 0.999);
      float z = sqrt(max(1.0 - l * l, 0.0));
      vec3 N = normalize(vec3(n, max(z, 0.06)));
      vec3 Vdir = normalize(vec3(-p * 0.12, 1.0));
      float fresnel = pow(1.0 - clamp(dot(N, Vdir), 0.0, 1.0), matCfg.w);

      vec3 cVenom = sampleMatcap(matVenom, n, p, 0.022);
      vec3 cRare = sampleMatcap(matRare, n, p, 0.030);
      float baseRare = ss(0.35, -0.55, skin) * (0.45 + 0.55 * matCfg.x);
      float presetRare = max(0.0, matCfg.x - 0.30) * 1.45 * (0.45 + 0.55 * ss(1.05, 0.0, skin));
      float rareWeight = clamp(baseRare + presetRare + ridge * 0.24 * matCfg.x, 0.0, 1.0);
      bodyCol = mix(cVenom * (1.08 - 0.24 * matCfg.y), cRare * matCfg.z * 1.38, rareWeight);
      bodyCol += rimCol.rgb * fresnel * (0.46 + 0.32 * ptr.z);
      float crest = pow(max(0.0, dot(N, normalize(vec3(-0.48, 0.68, 0.55)))), 16.0);
      bodyCol += vec3(0.92, 0.96, 1.0) * crest * (0.36 + 0.34 * rareWeight);
      float rimEmber = ss(-0.10, 0.65, n.x) * ss(0.75, -0.45, n.y);
      float shearCrest = clamp(ptr.z, 0.0, 1.2) * (ridge * 0.75 + 0.35);
      float emberMask = clamp(fresnel * rimEmber * 2.25 + fresnel * shearCrest * 1.15, 0.0, 1.0);
      bodyCol += emberCfg.yzw * emberMask * emberCfg.x * 1.28;
      bodyCol *= mix(0.76, 1.0, ss(-0.18, 0.0, d));
    }

    float aura = exp(-max(d, 0.0) * 28.0) * (0.06 + 0.12 * ptr.z);
    vec3 auraCol = mix(rimCol.rgb * 0.38, emberCfg.yzw * 0.42, clamp(ptr.z * 0.5, 0.0, 0.4)) * aura;
    float bgAlpha = clamp(shadowAlpha + ripGlow * 0.28 + aura * 0.65, 0.0, 0.88);
    vec3 finalCol = mix(floorCol * shadowAlpha + auraCol, bodyCol, bodyAlpha);
    float finalAlpha = max(bodyAlpha, bgAlpha);
    float dither = (fract(52.9829 * fract(dot(gl_FragCoord.xy, vec2(0.06711, 0.005837)))) - 0.5) * 0.006;
    finalCol = clamp(finalCol + dither * finalAlpha, 0.0, 1.0);
    pixel = vec4(finalCol * finalAlpha, finalAlpha);
  }`;

  // Procedural fallback matcap data (used before PNGs finish loading or if offline)
  function makeFallbackMatcapBytes(rare) {
    const size = 64;
    const data = new Uint8Array(size * size * 4);
    for (let y = 0; y < size; y++) {
      for (let x = 0; x < size; x++) {
        const nx = (x / (size - 1)) * 2 - 1;
        const ny = 1 - (y / (size - 1)) * 2;
        const l = Math.min(1, Math.hypot(nx, ny));
        const slit = Math.exp(-(((nx + 0.35) / 0.22) ** 2 + ((ny - 0.46) / 0.09) ** 2));
        const rim = smoothstep(0.84, 0.99, l) * (0.2 + 0.8 * Math.max(0, -nx * 0.6 + ny * 0.8));
        const ember = Math.exp(-(((nx - 0.65) / 0.16) ** 2 + ((ny + 0.52) / 0.16) ** 2));
        const base = rare ? 0.06 : 0.012;
        const r = clamp(base + slit * 0.92 + rim * 0.78 + ember * 0.85, 0, 1);
        const g = clamp(base * 1.1 + slit * 0.95 + rim * 0.84 + ember * 0.30, 0, 1);
        const b = clamp(base * 1.4 + slit * 1.0 + rim * 0.95 + ember * 0.10, 0, 1);
        const idx = (y * size + x) * 4;
        data[idx] = Math.round(r * 255);
        data[idx + 1] = Math.round(g * 255);
        data[idx + 2] = Math.round(b * 255);
        data[idx + 3] = 255;
      }
    }
    return { size, data };
  }

  // Non-Newtonian Shear Barb & Ripple State
  const MAX_BARBS = 12;
  const ANCHORS = [
    [-0.18, 0.32, -0.45, 0.89],
    [0.08, 0.42, 0.20, 0.98],
    [0.26, 0.20, 0.86, 0.51],
    [0.32, -0.08, 0.94, -0.18],
    [-0.31, 0.06, -0.92, 0.38],
    [-0.36, -0.18, -0.95, -0.22],
    [0.24, -0.28, 0.84, -0.35],
    [-0.04, 0.18, -0.18, 0.95],
  ];
  let bursts = []; // { x, y, nx, ny, age, dur, len, r, curl, seed }
  let ripples = []; // { x, y, age, amp }

  // Pointer kinematics
  const ptr = {
    x: 0.12,
    y: 0.08,
    tx: 0.12,
    ty: 0.08,
    vx: 0,
    vy: 0,
    seen: false,
    shear: 0,
    impulse: 0,
    lastHitTime: -10,
  };

  function spawnStrike(px, py, vx, vy, power) {
    const speed = Math.hypot(vx, vy);
    const dirX = speed > 0.05 ? vx / speed : 0;
    const dirY = speed > 0.05 ? vy / speed : 1;
    // Emit directional barbs from anchors biased toward pointer strike vector
    const count = Math.min(6, 3 + Math.round(power * 3));
    for (let i = 0; i < count; i++) {
      const anc = ANCHORS[(i + Math.floor(Math.random() * ANCHORS.length)) % ANCHORS.length];
      let nx = anc[2] * 0.55 + (px - anc[0]) * 0.45 + dirX * 0.28;
      let ny = anc[3] * 0.55 + (py - anc[1]) * 0.45 + dirY * 0.28;
      const nl = Math.hypot(nx, ny) || 1;
      nx /= nl;
      ny /= nl;
      bursts.push({
        x: anc[0] * 0.85,
        y: anc[1] * 0.85,
        nx,
        ny,
        age: 0,
        dur: 0.65 + (1.0 - physics.viscosity) * 0.55,
        len: (0.24 + 0.22 * power) * (0.85 + 0.3 * Math.random()),
        r: 0.055 + 0.03 * power,
        curl: (Math.random() - 0.5) * 0.14,
        seed: i * 1.37 + Math.random() * 2.0,
      });
    }
    if (bursts.length > MAX_BARBS) bursts = bursts.slice(-MAX_BARBS);
    ripples.push({ x: clamp(px, -0.6, 0.6), y: -0.49, age: 0, amp: clamp(0.4 + power * 0.8, 0.3, 1.3) });
    if (ripples.length > 4) ripples = ripples.slice(-4);
  }

  function onPointer(e, isStrike) {
    const rect = canvas.getBoundingClientRect();
    if (!rect.width || !rect.height) return;
    const nx = ((e.clientX - rect.left) / rect.width - 0.5) * 2.0 * (rect.width / rect.height);
    const ny = (0.5 - (e.clientY - rect.top) / rect.height) * 2.0;
    const dx = nx - ptr.tx;
    const dy = ny - ptr.ty;
    const dist = Math.hypot(dx, dy);
    ptr.tx = clamp(nx, -1.2, 1.2);
    ptr.ty = clamp(ny, -1.2, 1.2);
    ptr.seen = true;

    const vel = dist * 24.0;
    if (isStrike || vel > physics.shearThreshold * 2.6) {
      const power = clamp(isStrike ? 0.95 : (vel - physics.shearThreshold) * 0.45, 0.25, 1.2);
      ptr.impulse = clamp(ptr.impulse + power, 0, 1.4);
      const nowS = performance.now() * 0.001;
      if (isStrike || nowS - ptr.lastHitTime > 0.14) {
        ptr.lastHitTime = nowS;
        spawnStrike(ptr.tx, ptr.ty, dx * 20, dy * 20, power);
      }
    } else {
      ptr.impulse = clamp(ptr.impulse + dist * 0.55, 0, 1.0);
    }
  }

  canvas.addEventListener('pointermove', (e) => onPointer(e, false), { passive: true });
  canvas.addEventListener('pointerdown', (e) => onPointer(e, true), { passive: true });
  canvas.addEventListener('pointerleave', () => {
    ptr.tx = 0.08;
    ptr.ty = 0.04;
    ptr.seen = false;
  }, { passive: true });

  // WebGL2 Engine Setup & Recovery
  let gl = null;
  let engine = null;
  let rafId = 0;
  let lastNow = 0;
  let clock = 0;
  let paused = false;
  let visible = false;
  let qual = 1.0;
  let slowFrames = 0;
  let matVenomImg = null;
  let matRareImg = null;

  function loadImage(src) {
    return new Promise((resolve) => {
      const img = new Image();
      img.onload = () => resolve(img);
      img.onerror = () => resolve(null);
      img.src = src;
    });
  }

  function createEngine() {
    gl = canvas.getContext('webgl2', {
      alpha: true,
      antialias: false,
      depth: false,
      stencil: false,
      powerPreference: 'high-performance',
      premultipliedAlpha: true,
    });
    if (!gl) return null;

    const compileShader = (type, src) => {
      const s = gl.createShader(type);
      gl.shaderSource(s, src);
      gl.compileShader(s);
      if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) {
        console.warn('venom.js shader compile:', gl.getShaderInfoLog(s));
        gl.deleteShader(s);
        return null;
      }
      return s;
    };

    const makeProgram = (fsSrc) => {
      const vs = compileShader(gl.VERTEX_SHADER, VS);
      const fs = compileShader(gl.FRAGMENT_SHADER, fsSrc);
      if (!vs || !fs) return null;
      const p = gl.createProgram();
      gl.attachShader(p, vs);
      gl.attachShader(p, fs);
      gl.linkProgram(p);
      gl.deleteShader(vs);
      gl.deleteShader(fs);
      if (!gl.getProgramParameter(p, gl.LINK_STATUS)) {
        console.warn('venom.js program link:', gl.getProgramInfoLog(p));
        gl.deleteProgram(p);
        return null;
      }
      return { p, u: {} };
    };

    const U = (prog, name) => (name in prog.u ? prog.u[name] : (prog.u[name] = gl.getUniformLocation(prog.p, name)));

    const vao = gl.createVertexArray();
    gl.bindVertexArray(vao);
    gl.pixelStorei(gl.UNPACK_COLORSPACE_CONVERSION_WEBGL, gl.NONE);

    const makeTex = (filter) => {
      const t = gl.createTexture();
      gl.bindTexture(gl.TEXTURE_2D, t);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, filter);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, filter === gl.NEAREST ? gl.NEAREST : gl.LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
      return t;
    };

    const texVenom = makeTex(gl.LINEAR);
    const texRare = makeTex(gl.LINEAR);
    const fbVenom = makeFallbackMatcapBytes(false);
    const fbRare = makeFallbackMatcapBytes(true);
    gl.bindTexture(gl.TEXTURE_2D, texVenom);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, fbVenom.size, fbVenom.size, 0, gl.RGBA, gl.UNSIGNED_BYTE, fbVenom.data);
    gl.bindTexture(gl.TEXTURE_2D, texRare);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, fbRare.size, fbRare.size, 0, gl.RGBA, gl.UNSIGNED_BYTE, fbRare.data);

    const uploadMatcap = (tex, img) => {
      if (!img || !gl || gl.isContextLost()) return;
      gl.bindTexture(gl.TEXTURE_2D, tex);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, img);
      gl.generateMipmap(gl.TEXTURE_2D);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
    };

    if (matVenomImg) uploadMatcap(texVenom, matVenomImg);
    if (matRareImg) uploadMatcap(texRare, matRareImg);

    // Try Two-Pass RGBA16F first; fallback to Single-Pass if float/half-float FBO unavailable
    const hasFloatExt = !!(gl.getExtension('EXT_color_buffer_float') || gl.getExtension('EXT_color_buffer_half_float'));
    let useTwoPass = hasFloatExt && !Q.has('singlepass');
    let pField = null;
    let pShow = null;
    let pSingle = null;
    let fb = null;
    let texFld = null;
    let texId = null;

    if (useTwoPass) {
      pField = makeProgram(FIELD_FS);
      pShow = makeProgram(SHOW_FS);
      if (!pField || !pShow) {
        useTwoPass = false;
      } else {
        fb = gl.createFramebuffer();
        texFld = makeTex(gl.LINEAR);
        texId = makeTex(gl.NEAREST);
        gl.bindTexture(gl.TEXTURE_2D, texFld);
        gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA16F, 256, 256, 0, gl.RGBA, gl.HALF_FLOAT, null);
        gl.bindTexture(gl.TEXTURE_2D, texId);
        gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, 256, 256, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
        gl.bindFramebuffer(gl.FRAMEBUFFER, fb);
        gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, texFld, 0);
        gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT1, gl.TEXTURE_2D, texId, 0);
        gl.drawBuffers([gl.COLOR_ATTACHMENT0, gl.COLOR_ATTACHMENT1]);
        if (gl.checkFramebufferStatus(gl.FRAMEBUFFER) !== gl.FRAMEBUFFER_COMPLETE) {
          useTwoPass = false;
          gl.deleteFramebuffer(fb);
          gl.deleteTexture(texFld);
          gl.deleteTexture(texId);
          fb = texFld = texId = null;
        }
        gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      }
    }

    if (!useTwoPass) {
      pSingle = makeProgram(SINGLE_PASS_FS);
      if (!pSingle) return null;
    }

    stateInfo.mode = useTwoPass ? 'two-pass' : 'single-pass';
    let W = 1, H = 1, fw = 1, fh = 1;

    function resize() {
      const rect = canvas.getBoundingClientRect();
      const cw = Math.max(120, Math.round(rect.width || canvas.clientWidth || 720));
      const ch = Math.max(120, Math.round(rect.height || canvas.clientHeight || 720));
      const dpr = Math.min(window.devicePixelRatio || 1, 2) * qual;
      const maxSide = 1580;
      const w = Math.min(maxSide, Math.max(64, Math.round(cw * dpr)));
      const h = Math.min(maxSide, Math.max(64, Math.round(ch * dpr)));
      if (w === W && h === H) return;
      W = w;
      H = h;
      canvas.width = W;
      canvas.height = H;
      if (useTwoPass && texFld && texId) {
        const fq = 0.56;
        fw = Math.max(64, Math.round(W * fq));
        fh = Math.max(64, Math.round(H * fq));
        gl.bindTexture(gl.TEXTURE_2D, texFld);
        gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA16F, fw, fh, 0, gl.RGBA, gl.HALF_FLOAT, null);
        gl.bindTexture(gl.TEXTURE_2D, texId);
        gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, fw, fh, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
        gl.bindFramebuffer(gl.FRAMEBUFFER, fb);
        if (gl.checkFramebufferStatus(gl.FRAMEBUFFER) !== gl.FRAMEBUFFER_COMPLETE) {
          // Runtime FBO failure -> switch seamlessly to single-pass
          useTwoPass = false;
          stateInfo.mode = 'single-pass';
          if (!pSingle) pSingle = makeProgram(SINGLE_PASS_FS);
        }
        gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      }
    }

    const baArr = new Float32Array(12 * 4);
    const bbArr = new Float32Array(12 * 4);
    const bcArr = new Float32Array(12 * 4);
    const ripArr = new Float32Array(4 * 4);

    function render(dt) {
      if (gl.isContextLost()) return;
      resize();

      // Update pointer physics & non-Newtonian shear
      const follow = 1 - Math.exp(-dt * (12.0 - 5.0 * physics.viscosity));
      const prevX = ptr.x;
      const prevY = ptr.y;
      ptr.x = lerp(ptr.x, ptr.tx, follow);
      ptr.y = lerp(ptr.y, ptr.ty, follow);
      const speed = Math.hypot(ptr.x - prevX, ptr.y - prevY) / Math.max(dt, 0.001);
      const shearTarget = clamp(ptr.impulse + Math.max(0, speed - physics.shearThreshold) * 0.45, 0, 1.35);
      ptr.shear = lerp(ptr.shear, shearTarget, 1 - Math.exp(-dt * 14.0));
      ptr.impulse *= Math.exp(-dt * (2.6 + 2.2 * (1.0 - physics.viscosity)));
      stateInfo.shear = Math.round(ptr.shear * 1000) / 1000;

      // Advance bursts (shear barbs) & pointer proximity fingers
      const activeBarbs = [];
      for (let i = bursts.length - 1; i >= 0; i--) {
        const b = bursts[i];
        b.age += dt;
        const t = b.age / b.dur;
        if (t >= 1) {
          bursts.splice(i, 1);
          continue;
        }
        // Gather (0..0.14) -> Stab (0.14..0.28) -> Shiver (0.28..0.52) -> Neck-retract (0.52..1.0)
        const up = smoothstep(0.0, 0.22, t);
        const down = smoothstep(0.45, 1.0, t);
        const ext = (1 - (1 - up) ** 2.4) * (1 - down ** 1.45);
        const vib = smoothstep(0.18, 0.28, t) * (1 - smoothstep(0.42, 0.65, t)) * Math.sin(clock * 46.0 + b.seed) * 0.025;
        const len = b.len * ext;
        if (len > 0.01) {
          const perpX = -b.ny;
          const perpY = b.nx;
          activeBarbs.push({
            ax: b.x,
            ay: b.y,
            dx: b.nx * len,
            dy: b.ny * len,
            r0: b.r * lerp(1.0, 0.72, down),
            mid: lerp(0.008, 0.018, down),
            r1: lerp(0.006, 0.022, down),
            share: 0.36,
            bx: perpX * (b.curl * ext + vib),
            by: perpY * (b.curl * ext + vib) - len * 0.14 * down,
            skin: 0.95,
          });
        }
      }

      // Add organic reaching tendrils toward active pointer within proximity radius
      if (ptr.seen) {
        const distCenter = Math.hypot(ptr.x, ptr.y);
        if (distCenter < 0.95 && distCenter > 0.16) {
          const reachStrength = smoothstep(0.95, 0.32, distCenter) * (0.45 + 0.55 * clamp(ptr.shear, 0, 1));
          for (let k = 0; k < 2; k++) {
            const anc = ANCHORS[k * 2];
            let dx = ptr.x - anc[0] * 0.85;
            let dy = ptr.y - anc[1] * 0.85;
            const dl = Math.hypot(dx, dy) || 1;
            const reachLen = Math.min(dl * 0.72, 0.34) * reachStrength;
            if (reachLen > 0.02 && activeBarbs.length < MAX_BARBS) {
              dx /= dl;
              dy /= dl;
              activeBarbs.push({
                ax: anc[0] * 0.82,
                ay: anc[1] * 0.82,
                dx: dx * reachLen,
                dy: dy * reachLen,
                r0: 0.052 * (0.6 + 0.4 * reachStrength),
                mid: 0.010,
                r1: 0.012,
                share: 0.40,
                bx: -dy * 0.03 * Math.sin(clock * 4.2 + k * 2.1),
                by: dx * 0.03 * Math.sin(clock * 4.2 + k * 2.1),
                skin: 0.9,
              });
            }
          }
        }
      }

      const nb = Math.min(useTwoPass ? 12 : 8, activeBarbs.length);
      for (let i = 0; i < nb; i++) {
        const q = activeBarbs[i];
        const o = i * 4;
        baArr[o] = q.ax; baArr[o + 1] = q.ay; baArr[o + 2] = q.dx; baArr[o + 3] = q.dy;
        bbArr[o] = q.r0; bbArr[o + 1] = q.mid; bbArr[o + 2] = q.r1; bbArr[o + 3] = q.share;
        bcArr[o] = q.bx; bcArr[o + 1] = q.by; bcArr[o + 2] = q.skin; bcArr[o + 3] = 0;
      }

      for (let i = ripples.length - 1; i >= 0; i--) {
        ripples[i].age += dt;
        if (ripples[i].age > 1.7) ripples.splice(i, 1);
      }
      ripArr.fill(0);
      for (let i = 0; i < Math.min(4, ripples.length); i++) {
        const r = ripples[i];
        ripArr[i * 4] = r.x;
        ripArr[i * 4 + 1] = r.y;
        ripArr[i * 4 + 2] = r.age;
        ripArr[i * 4 + 3] = r.amp;
      }

      const pr = PRESETS[activePreset];
      const emberStrength = physics.emberGlow * (0.45 + 0.55 * pr.emberScale);

      gl.bindVertexArray(vao);

      if (useTwoPass && pField && pShow) {
        // Pass 1: FIELD
        gl.bindFramebuffer(gl.FRAMEBUFFER, fb);
        gl.viewport(0, 0, fw, fh);
        gl.useProgram(pField.p);
        gl.uniform2f(U(pField, 'V'), fw, fh);
        gl.uniform1f(U(pField, 'T'), clock);
        gl.uniform4f(U(pField, 'ptr'), ptr.x, ptr.y, ptr.shear, physics.tension);
        gl.uniform4f(U(pField, 'phys'), physics.viscosity, physics.tension, ptr.impulse, 0);
        gl.uniform1i(U(pField, 'nb'), nb);
        if (nb > 0) {
          gl.uniform4fv(U(pField, 'Ba'), baArr);
          gl.uniform4fv(U(pField, 'Bb'), bbArr);
          gl.uniform4fv(U(pField, 'Bc'), bcArr);
        }
        gl.drawArrays(gl.TRIANGLES, 0, 3);

        // Pass 2: SHOW
        gl.bindFramebuffer(gl.FRAMEBUFFER, null);
        gl.viewport(0, 0, W, H);
        gl.clearColor(0, 0, 0, 0);
        gl.clear(gl.COLOR_BUFFER_BIT);
        gl.useProgram(pShow.p);
        gl.uniform2f(U(pShow, 'V'), W, H);
        gl.uniform1f(U(pShow, 'T'), clock);
        gl.uniform4f(U(pShow, 'ptr'), ptr.x, ptr.y, ptr.shear, physics.tension);
        gl.uniform4f(U(pShow, 'phys'), physics.viscosity, physics.tension, ptr.impulse, 0);
        gl.uniform4f(U(pShow, 'matCfg'), pr.rareMix, pr.obsidianDepth, pr.specularBoost, pr.fresnelPower);
        gl.uniform4f(U(pShow, 'emberCfg'), emberStrength, pr.emberTint[0], pr.emberTint[1], pr.emberTint[2]);
        gl.uniform4f(U(pShow, 'rimCol'), pr.rimTint[0], pr.rimTint[1], pr.rimTint[2], 1);
        gl.uniform4fv(U(pShow, 'rip'), ripArr);
        gl.uniform1i(U(pShow, 'nb'), nb);
        if (nb > 0) {
          gl.uniform4fv(U(pShow, 'Ba'), baArr);
          gl.uniform4fv(U(pShow, 'Bb'), bbArr);
          gl.uniform4fv(U(pShow, 'Bc'), bcArr);
        }
        gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, texFld); gl.uniform1i(U(pShow, 'fld'), 0);
        gl.activeTexture(gl.TEXTURE1); gl.bindTexture(gl.TEXTURE_2D, texId); gl.uniform1i(U(pShow, 'idt'), 1);
        gl.activeTexture(gl.TEXTURE2); gl.bindTexture(gl.TEXTURE_2D, texVenom); gl.uniform1i(U(pShow, 'matVenom'), 2);
        gl.activeTexture(gl.TEXTURE3); gl.bindTexture(gl.TEXTURE_2D, texRare); gl.uniform1i(U(pShow, 'matRare'), 3);
        gl.drawArrays(gl.TRIANGLES, 0, 3);
      } else if (pSingle) {
        // Single-Pass WebGL2 Fallback
        gl.bindFramebuffer(gl.FRAMEBUFFER, null);
        gl.viewport(0, 0, W, H);
        gl.clearColor(0, 0, 0, 0);
        gl.clear(gl.COLOR_BUFFER_BIT);
        gl.useProgram(pSingle.p);
        gl.uniform2f(U(pSingle, 'V'), W, H);
        gl.uniform1f(U(pSingle, 'T'), clock);
        gl.uniform4f(U(pSingle, 'ptr'), ptr.x, ptr.y, ptr.shear, physics.tension);
        gl.uniform4f(U(pSingle, 'phys'), physics.viscosity, physics.tension, ptr.impulse, 0);
        gl.uniform4f(U(pSingle, 'matCfg'), pr.rareMix, pr.obsidianDepth, pr.specularBoost, pr.fresnelPower);
        gl.uniform4f(U(pSingle, 'emberCfg'), emberStrength, pr.emberTint[0], pr.emberTint[1], pr.emberTint[2]);
        gl.uniform4f(U(pSingle, 'rimCol'), pr.rimTint[0], pr.rimTint[1], pr.rimTint[2], 1);
        gl.uniform4fv(U(pSingle, 'rip'), ripArr);
        gl.uniform1i(U(pSingle, 'nb'), nb);
        if (nb > 0) {
          gl.uniform4fv(U(pSingle, 'Ba'), baArr.subarray(0, 8 * 4));
          gl.uniform4fv(U(pSingle, 'Bb'), bbArr.subarray(0, 8 * 4));
          gl.uniform4fv(U(pSingle, 'Bc'), bcArr.subarray(0, 8 * 4));
        }
        gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, texVenom); gl.uniform1i(U(pSingle, 'matVenom'), 0);
        gl.activeTexture(gl.TEXTURE1); gl.bindTexture(gl.TEXTURE_2D, texRare); gl.uniform1i(U(pSingle, 'matRare'), 1);
        gl.drawArrays(gl.TRIANGLES, 0, 3);
      }
    }

    return {
      render,
      setMatcaps(vImg, rImg) {
        if (vImg) uploadMatcap(texVenom, vImg);
        if (rImg) uploadMatcap(texRare, rImg);
      },
      resize,
    };
  }

  function setLive(on) {
    canvas.classList.toggle('live', on);
    if (canvas.parentElement) canvas.parentElement.classList.toggle('ready', on);
  }

  function draw(now) {
    rafId = 0;
    if (!visible || paused || document.hidden || still.matches || !engine || (gl && gl.isContextLost())) return;
    rafId = requestAnimationFrame(draw);

    const t0 = performance.now();
    const rawDt = lastNow ? (now - lastNow) * 0.001 : 0.016;
    lastNow = now;
    const dt = clamp(rawDt, 0.001, 0.05);
    clock += dt * lerp(1.15, 0.68, physics.viscosity);

    engine.render(dt);

    const elapsed = performance.now() - t0;
    stateInfo.frameTimeMs = stateInfo.frameTimeMs ? lerp(stateInfo.frameTimeMs, elapsed, 0.15) : elapsed;
    if (elapsed > 15.2) {
      slowFrames++;
      if (slowFrames > 18 && qual > 0.72) {
        qual = Math.max(0.70, qual * 0.85);
        slowFrames = 0;
      }
    } else {
      slowFrames = Math.max(0, slowFrames - 0.5);
    }

    if (!canvas.classList.contains('live')) setLive(true);
  }

  function wake() {
    if (still.matches) {
      setLive(false);
      stateInfo.mode = 'static';
      return;
    }
    if (!engine) engine = createEngine();
    if (!engine) {
      setLive(false);
      stateInfo.mode = 'static';
      return;
    }
    if (!rafId && visible && !paused && !document.hidden && !stateInfo.contextLost) {
      lastNow = 0;
      rafId = requestAnimationFrame(draw);
    }
  }

  // Load studio matcaps asynchronously (engine renders immediately with crisp fallback)
  Promise.all([
    loadImage('media/matcap-venom.png'),
    loadImage('media/matcap-rare.png'),
  ]).then(([vImg, rImg]) => {
    matVenomImg = vImg;
    matRareImg = rImg;
    if (engine) engine.setMatcaps(vImg, rImg);
  });

  if (!still.matches) {
    engine = createEngine();
    if (engine) {
      engine.resize();
    }
  }

  if (typeof ResizeObserver !== 'undefined') {
    new ResizeObserver(() => {
      if (engine && !paused && visible) {
        engine.resize();
        wake();
      }
    }).observe(canvas);
  }

  if (typeof IntersectionObserver !== 'undefined') {
    new IntersectionObserver(([e]) => {
      visible = e.isIntersecting;
      stateInfo.visible = visible;
      if (visible && !paused) wake();
    }, { threshold: 0.01 }).observe(canvas);
  } else {
    visible = true;
    stateInfo.visible = true;
  }

  document.addEventListener('visibilitychange', () => {
    if (!document.hidden) wake();
  });

  document.addEventListener('metal-pause', (e) => {
    paused = !!e.detail;
    stateInfo.paused = paused;
    if (!paused) wake();
  });

  still.addEventListener('change', () => {
    if (still.matches) {
      if (rafId) {
        cancelAnimationFrame(rafId);
        rafId = 0;
      }
      setLive(false);
      stateInfo.mode = 'static';
    } else {
      wake();
    }
  });

  canvas.addEventListener('webglcontextlost', (e) => {
    e.preventDefault();
    stateInfo.contextLost = true;
    if (rafId) {
      cancelAnimationFrame(rafId);
      rafId = 0;
    }
    setLive(false);
  });

  canvas.addEventListener('webglcontextrestored', () => {
    stateInfo.contextLost = false;
    engine = createEngine();
    if (engine) {
      engine.setMatcaps(matVenomImg, matRareImg);
      wake();
    }
  });

  // Expose deterministic strike trigger for accessibility / lab demo
  window.VenomEngine.strike = (x = 0.25, y = 0.15, power = 1.0) => {
    ptr.tx = clamp(x, -1, 1);
    ptr.ty = clamp(y, -1, 1);
    ptr.seen = true;
    ptr.impulse = clamp(ptr.impulse + power, 0, 1.4);
    spawnStrike(ptr.tx, ptr.ty, x, y, clamp(power, 0.3, 1.2));
  };

  // Trigger initial wake if already intersecting
  requestAnimationFrame(() => {
    const r = canvas.getBoundingClientRect();
    if (r.width > 0 && r.height > 0 && r.top < window.innerHeight && r.bottom > 0) {
      visible = true;
      stateInfo.visible = true;
      wake();
    }
  });
})();
