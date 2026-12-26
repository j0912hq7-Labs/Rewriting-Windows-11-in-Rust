/* RustWindows11 · Living Obsidian Liquid Metal & Non-Newtonian Fluid WebGL2 Engine
   Two-pass RGBA16F SDF -> Dual-Lobe GGX / Conductor Fresnel / Thin-Film / Studio-Strip pipeline
   with automatic single-pass WebGL2 fallback and static fallback for reduced motion. */
(() => {
  'use strict';

  const canvas = document.querySelector('#venom-canvas') || document.querySelector('#alloy');
  if (!canvas) return;

  canvas.style.touchAction = 'pan-y';

  const Q = new URLSearchParams(location.search);
  const still = matchMedia('(prefers-reduced-motion: reduce)');

  const PRESETS = {
    'obsidian-symbiote': {
      rareMix: 0.28,
      obsidianDepth: 0.94,
      specularBoost: 1.24,
      fresnelPower: 3.6,
      emberScale: 0.58,
      rimTint: [0.82, 0.89, 1.0],
      emberTint: [1.0, 0.36, 0.12],
      viscosity: 0.56,
      shearThreshold: 0.36,
      tension: 0.64,
      emberGlow: 0.52,
    },
    'liquid-titanium': {
      rareMix: 0.78,
      obsidianDepth: 0.44,
      specularBoost: 1.38,
      fresnelPower: 2.8,
      emberScale: 0.32,
      rimTint: [0.88, 0.93, 1.0],
      emberTint: [1.0, 0.44, 0.18],
      viscosity: 0.42,
      shearThreshold: 0.30,
      tension: 0.76,
      emberGlow: 0.32,
    },
    'palladium-ember': {
      rareMix: 0.50,
      obsidianDepth: 0.76,
      specularBoost: 1.28,
      fresnelPower: 3.2,
      emberScale: 0.96,
      rimTint: [0.85, 0.90, 0.98],
      emberTint: [1.0, 0.39, 0.14],
      viscosity: 0.52,
      shearThreshold: 0.32,
      tension: 0.60,
      emberGlow: 0.82,
    },
    'iridium-obsidian': {
      rareMix: 0.42,
      obsidianDepth: 0.88,
      specularBoost: 1.20,
      fresnelPower: 3.9,
      emberScale: 0.40,
      rimTint: [0.76, 0.85, 0.99],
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

  const subscribers = new Set();
  function notifySubscribers(reason = 'update') {
    const snap = {
      ...stateInfo,
      physics: { ...physics },
      presets: Object.keys(PRESETS),
      reason,
    };
    subscribers.forEach((cb) => {
      try {
        cb(snap);
      } catch {}
    });
  }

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
      notifySubscribers('preset');
      return true;
    },
    setPhysics(opts = {}) {
      if (!opts || typeof opts !== 'object') return false;
      if (Number.isFinite(opts.viscosity)) physics.viscosity = clamp(opts.viscosity, 0.1, 1.0);
      if (Number.isFinite(opts.shearThreshold)) physics.shearThreshold = clamp(opts.shearThreshold, 0.1, 1.0);
      if (Number.isFinite(opts.tension)) physics.tension = clamp(opts.tension, 0.1, 1.0);
      if (Number.isFinite(opts.emberGlow)) physics.emberGlow = clamp(opts.emberGlow, 0.0, 1.0);
      stateInfo.physics = { ...physics };
      notifySubscribers('physics');
      return true;
    },
    getState() {
      return {
        ...stateInfo,
        physics: { ...physics },
        presets: Object.keys(PRESETS),
      };
    },
    subscribe(cb) {
      if (typeof cb !== 'function') return () => {};
      subscribers.add(cb);
      return () => {
        subscribers.delete(cb);
      };
    },
  };

  if (navigator.connection?.saveData || Q.has('plain')) return;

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

  // Curvature / local-radius scaled smooth union: organic core merges, razor-sharp crests & tips
  void sminBody(inout float d, inout vec2 n, inout float skin, inout float rCur,
                float e, vec2 m, float sVal, float rB, float kBase) {
    float rScale = min(abs(rCur), abs(rB));
    float kEff = clamp(min(kBase, 0.45 * rScale + 0.005), 0.002, max(kBase, 0.002));
    float h = max(kEff - abs(d - e), 0.0) / kEff;
    float w = e < d ? 1.0 - 0.5 * h : 0.5 * h;
    d = min(d, e) - h * h * kEff * 0.25;
    n = mix(n, m, w);
    skin = mix(skin, sVal, w);
    rCur = mix(rCur, rB, w);
  }

  // Razor-tapered spiral blade / meniscus arc SDF (zero blunt caps: r = r0 * pow(1-t, 2.2))
  void evalBlade(vec2 p, vec2 p0, vec2 p1, vec2 ctrl, float r0, float r1, float pinch, float pxTol,
                 out float dOut, out vec2 nOut, out float rOut) {
    vec2 d1 = p1 - p0;
    float len = max(length(d1), 1e-4);
    vec2 u = d1 / len;
    float h = clamp(dot(p - p0, u) / len, 0.0, 1.0);
    for (int it = 0; it < 4; it++) {
      float arch = 4.0 * h * (1.0 - h);
      vec2 sp = p0 + d1 * h + ctrl * arch;
      vec2 tp = d1 + ctrl * (4.0 - 8.0 * h);
      float denom = max(dot(tp, tp), 1e-4);
      h = clamp(h + dot(p - sp, tp) / denom * 0.68, 0.0, 1.0);
    }

    float arch = 4.0 * h * (1.0 - h);
    vec2 spine = p0 + d1 * h + ctrl * arch;
    vec2 tang = normalize(d1 + ctrl * (4.0 - 8.0 * h) + 1e-5);
    vec2 v = p - spine;
    float l = length(v);
    float g = max(1.0 - h, 0.0);
    float wPinch = clamp(pinch, 0.0, 0.24);
    float waist = 1.0 - wPinch * arch;

    // Power-law taper to needle tips (r1 == 0 => pure r0 * (1-h)^2.2, zero blunt caps)
    // When pinch < 0.0, apply smooth entry taper at h=0 as well for exposed meniscus arcs
    float entry = (pinch < 0.0) ? ss(0.0, 0.22, h) : 1.0;
    float dEntry = (pinch < 0.0 && h < 0.22) ? (6.0 * (h / 0.22) * (1.0 - h / 0.22) / 0.22) : 0.0;
    float taper = pow(g, 2.2);
    float rBase = r0 * taper + r1 * h * h;
    float rRaw = rBase * entry * waist;
    float r = max(rRaw, 1e-4);
    rOut = rRaw;

    float dTaper = -2.2 * r0 * pow(max(g, 1e-4), 1.2) + 2.0 * r1 * h;
    float dWaist = -wPinch * (4.0 - 8.0 * h);
    float dr = ((dTaper * entry + rBase * dEntry) * waist + rBase * entry * dWaist) / len;
    dr = clamp(dr, -1.35, 1.35);

    dOut = (l - rRaw) / sqrt(1.0 + dr * dr * 0.5);
    vec2 rad = v / max(l, 1e-4) * clamp(l / r, 0.0, 1.0);
    nOut = (rad - tang * dr) / sqrt(1.0 + dr * dr);

    // Crisp beveled ridge normal along razor tips
    vec2 perp = vec2(-tang.y, tang.x);
    perp *= (dot(perp, v) < 0.0) ? -1.0 : 1.0;
    nOut = mix(perp * 0.94 - tang * dr * 0.24, nOut, ss(0.6, 3.2, rRaw / max(pxTol, 1e-4)));
  }

  // Shear-erupting non-Newtonian needle barb with Plateau-Rayleigh filament necking
  void evalBarb(vec2 p, vec4 a, vec4 b, vec4 c, float pxTol, out float dOut, out vec2 nOut, out float skinOut, out float rOut) {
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
    float g = max(1.0 - h, 0.0);
    // Plateau-Rayleigh neck pinch near h ~ 0.68 when neckAmp (c.w) increases
    float neckAmp = clamp(c.w, 0.0, 0.85);
    float neckProfile = exp(-pow((h - 0.68) / 0.16, 2.0));
    float neckFactor = 1.0 - neckAmp * neckProfile;

    float rTip = b.z;
    float rBase = b.x * pow(g, 2.2) + rTip * h * h;
    float rRaw = rBase * neckFactor;
    float r = max(rRaw, 1e-4);
    rOut = rRaw;

    float dBase = (-2.2 * b.x * pow(max(g, 1e-4), 1.2) + 2.0 * rTip * h) * neckFactor;
    float dNeck = rBase * (-neckAmp * neckProfile * (-2.0 * (h - 0.68) / (0.16 * 0.16)));
    float slope = clamp((dBase + dNeck) / L, -1.65, 1.65) * min(1.0, L / (b.x * 1.4 + 0.01));

    dOut = (l - rRaw) / sqrt(1.0 + slope * slope * 0.5);
    vec2 rad = v / max(l, 1e-4) * clamp(l / r, 0.0, 1.0);
    nOut = (rad - u * slope) / sqrt(1.0 + slope * slope);

    vec2 up = vec2(-u.y, u.x);
    up *= (dot(up, v) < 0.0) ? -1.0 : 1.0;
    nOut = mix(up * 0.94 - u * slope * 0.22, nOut, ss(0.6, 3.4, rRaw / max(pxTol, 1e-4)));
    skinOut = c.z;
  }

  // Asymmetrical meniscus-draped obsidian & liquid-titanium sculpture (zero balloon base, zero face/skull cavities)
  void evalCoreMass(vec2 p, float T, vec4 ptr, vec4 phys, float pxTol,
                    out float d, out vec2 n, out float skin, out float ridgeOut, out float rOut, out vec2 flowDir) {
    float shear = clamp(ptr.z, 0.0, 1.35);
    float kPool = mix(0.115, 0.044, phys.y) * (1.0 - 0.38 * clamp(shear, 0.0, 1.0));
    float sway = 0.018 * sin(T * 1.05);
    float lift = 0.016 * cos(T * 1.35);

    // Slow viscous meniscus drag toward cursor
    vec2 toPtr = ptr.xy - p;
    float ptrDist2 = dot(toPtr, toPtr);
    float dragGain = (0.048 + 0.105 * shear) * mix(1.18, 0.72, phys.y);
    vec2 q = p - toPtr * exp(-ptrDist2 * 2.4) * dragGain;

    d = 10.0;
    n = vec2(0.0);
    skin = 1.0;
    float rCur = 0.20;

    float e, rB;
    vec2 m;

    // 1. Muscular asymmetrical obsidian core torso (tapers cleanly into crown spire, zero shoulder bump)
    evalBlade(
      q,
      vec2(-0.08, -0.44 + lift * 0.4),
      vec2(0.12 + sway, 0.34 + lift),
      vec2(-0.06, 0.05),
      0.190, 0.0, -0.10, pxTol, e, m, rB
    );
    d = e; n = m; skin = 1.0; rCur = rB;

    // 2. Swept aerodynamic obsidian meniscus keel (tapered at both ends, zero balloon base)
    evalBlade(
      q,
      vec2(-0.42, -0.40),
      vec2(0.46 + sway * 0.7, -0.26 - lift * 0.4),
      vec2(0.04, -0.09),
      0.106, 0.0, -0.12, pxTol, e, m, rB
    );
    sminBody(d, n, skin, rCur, e, m, 0.92, rB, kPool * 0.76);

    // 3. Upper-right razor obsidian crown spire (tall asymmetrical apex needle, nested cleanly in core)
    evalBlade(
      q,
      vec2(-0.02, -0.02),
      vec2(0.30 + sway * 1.1, 0.68 + lift),
      vec2(-0.08, 0.14),
      0.135, 0.0, 0.12, pxTol, e, m, rB
    );
    sminBody(d, n, skin, rCur, e, m, 0.96, rB, kPool * 0.85);

    // 4. Sweeping diagonal liquid-titanium crescent arc (intentional open negative-space arch on upper-left)
    evalBlade(
      q,
      vec2(-0.28, -0.34),
      vec2(0.22 + sway, 0.56 + lift * 0.8),
      vec2(-0.24, 0.20 + 0.018 * sin(T * 1.1)),
      0.096, 0.0, -0.12, pxTol, e, m, rB
    );
    sminBody(d, n, skin, rCur, e, m, -1.0, rB, kPool * 0.54);

    // 5. Right liquid-titanium wing blade sweeping outward-right (nested inside core)
    evalBlade(
      q,
      vec2(-0.02, -0.16),
      vec2(0.56 + sway, 0.22 - lift * 0.6),
      vec2(0.14, -0.05),
      0.124, 0.0, 0.14, pxTol, e, m, rB
    );
    sminBody(d, n, skin, rCur, e, m, -0.96, rB, kPool * 0.70);

    // 6. Left asymmetrical obsidian fin (nested inside core, sweeping cleanly left)
    evalBlade(
      q,
      vec2(-0.06, -0.24),
      vec2(-0.54 + sway * 0.8, 0.18 - lift),
      vec2(-0.12, 0.04),
      0.110, 0.0, 0.14, pxTol, e, m, rB
    );
    sminBody(d, n, skin, rCur, e, m, 0.94, rB, kPool * 0.68);

    // 7. Diagonal liquid-titanium fascia bridge nested inside core & sweeping right
    evalBlade(
      q,
      vec2(-0.02, -0.06),
      vec2(0.36, -0.18 + 0.016 * cos(T * 1.2)),
      vec2(0.06, 0.06),
      0.072, 0.0, 0.10, pxTol, e, m, rB
    );
    sminBody(d, n, skin, rCur, e, m, -0.98, rB, kPool * 0.62);

    // 8. Lower-left titanium meniscus tail (nested inside core/keel)
    evalBlade(
      q,
      vec2(-0.12, -0.36),
      vec2(-0.56 - sway * 0.6, -0.12),
      vec2(-0.10, -0.08),
      0.074, 0.0, 0.12, pxTol, e, m, rB
    );
    sminBody(d, n, skin, rCur, e, m, -0.90, rB, kPool * 0.54);

    // 9. Helical brushed flow & AA-attenuated shear-thickening micro-wrinkles
    float phase = q.y * 12.5 + q.x * 8.8 + T * 1.25 + 1.35 * sin(q.x * 5.4 - q.y * 4.6);
    float fw = fwidth(phase);
    float aaAtten = 1.0 - smoothstep(0.65, 2.2, fw);
    float conv = sin(phase) * cos(q.x * 9.6 - q.y * 6.4 - T * 0.9);
    float ridgeMask = ss(0.025, -0.13, d);
    float ridgeAmt = (0.009 + 0.025 * shear) * conv * ridgeMask * aaAtten;
    d += ridgeAmt * 0.30;

    flowDir = normalize(vec2(8.8 + 7.2 * cos(q.x * 5.4 - q.y * 4.6), 12.5) + 1e-4);
    n += flowDir * ridgeAmt * 3.1;
    float nl = length(n);
    if (nl > 0.988) n *= 0.988 / nl;
    ridgeOut = clamp(0.5 + 0.5 * conv, 0.0, 1.0);
    rOut = rCur;
  }

  // Dual-Lobe GGX + Conductor Schlick Fresnel + Bismuth/Titanium Thin-Film + Studio Strips
  float D_GGX(float ndh, float alpha) {
    float a2 = alpha * alpha;
    float d = ndh * ndh * (a2 - 1.0) + 1.0;
    return a2 / max(3.14159265 * d * d, 1e-5);
  }

  float D_GGX_Aniso(vec3 N, vec3 T, vec3 B, vec3 H, float ax, float ay) {
    float tdh = dot(T, H);
    float bdh = dot(B, H);
    float ndh = max(dot(N, H), 0.0);
    float a2 = ax * ay;
    vec3 v = vec3(ay * tdh, ax * bdh, a2 * ndh);
    float v2 = dot(v, v);
    float w2 = a2 / max(v2, 1e-5);
    return a2 * w2 * w2 / 3.14159265;
  }

  float G_Smith(float ndv, float ndl, float alpha) {
    float k = alpha * 0.5;
    float gv = ndv / (ndv * (1.0 - k) + k);
    float gl = ndl / (ndl * (1.0 - k) + k);
    return gv * gl;
  }

  vec3 F_Schlick(float cosTheta, vec3 F0) {
    return F0 + (1.0 - F0) * pow(clamp(1.0 - cosTheta, 0.0, 1.0), 5.0);
  }

  vec3 thinFilmTint(float cosTheta, float thickness) {
    float phase = 6.2831853 * (thickness * (0.45 + 0.55 * (1.0 - cosTheta)) + 0.12);
    return 0.5 + 0.5 * cos(phase + vec3(0.0, 2.094395, 4.18879));
  }

  vec3 sampleStudioEnv(sampler2D tex, vec3 N, vec3 Vdir, vec2 p) {
    vec3 R = reflect(-Vdir, N);
    // Blend reflection vector and normal for responsive 2.5D studio strip alignment
    vec2 m = normalize(mix(N.xy, R.xy, 0.38) + vec2(1e-5)) * min(length(N.xy), 0.985);
    m += vec2(0.08, 0.06) * p * (1.0 - dot(N.xy, N.xy));
    m *= min(1.0, 0.985 / max(length(m), 1e-4));
    return texture(tex, 0.5 + m * 0.485).rgb;
  }

  vec3 shadeSculpture(vec2 p, float d, vec2 n, float skin, float ridge, float rFeat, vec2 flowDir,
                      vec4 matCfg, vec4 emberCfg, vec4 rimCol, vec4 ptr,
                      sampler2D matVenom, sampler2D matRare) {
    float l = clamp(length(n), 0.0, 0.996);
    float z = sqrt(max(1.0 - l * l, 0.004));
    vec3 N = normalize(vec3(n, z));
    vec3 Vdir = normalize(vec3(-p * 0.14, 1.0));
    float ndv = clamp(dot(N, Vdir), 0.02, 1.0);

    // Tangent frame from brushed striation flow
    vec3 flow3 = normalize(vec3(flowDir.x, flowDir.y, 0.12));
    vec3 Tdir = normalize(flow3 - N * dot(N, flow3));
    vec3 Bdir = normalize(cross(N, Tdir));

    // Skin mask -> obsidian (0) vs liquid titanium / rhodium (1)
    float baseRare = ss(0.32, -0.52, skin) * (0.45 + 0.55 * matCfg.x);
    float presetRare = max(0.0, matCfg.x - 0.28) * 1.42 * (0.42 + 0.58 * ss(1.02, 0.0, skin));
    float rareWeight = clamp(baseRare + presetRare + ridge * 0.20 * matCfg.x, 0.0, 1.0);

    // Deep obsidian base (albedo 0.004..0.012) & conductor F0 (0.68..0.84)
    vec3 obsidianAlbedo = vec3(0.005, 0.007, 0.011) * (1.15 - 0.30 * matCfg.y);
    vec3 obsF0 = vec3(0.048, 0.056, 0.072);
    vec3 tiF0 = vec3(0.70, 0.76, 0.84) * clamp(matCfg.z * 0.82, 0.68, 0.92);
    vec3 F0 = mix(obsF0, tiF0, rareWeight);

    // Studio environment maps (sharp narrow light strips + black negative fill)
    vec3 envObs = sampleStudioEnv(matVenom, N, Vdir, p);
    vec3 envTi = sampleStudioEnv(matRare, N, Vdir, p);
    vec3 envCol = mix(envObs * (1.12 - 0.20 * matCfg.y), envTi * matCfg.z * 1.38, rareWeight);

    vec3 Fview = F_Schlick(ndv, F0);
    vec3 col = obsidianAlbedo * (1.0 - rareWeight) + envCol * mix(vec3(0.45), Fview, 0.50 + 0.50 * rareWeight);

    // Dual-Lobe GGX across 3 narrow studio strip lights
    float alpha1 = mix(0.024, 0.036, 1.0 - rareWeight); // Lobe 1: liquid mercury mirror
    float alphaT = 0.052;
    float alphaB = mix(0.18, 0.24, rareWeight);        // Lobe 2: anisotropic brushed titanium

    vec3 lights[3];
    lights[0] = normalize(vec3(-0.56, 0.68, 0.48));
    lights[1] = normalize(vec3(0.74, 0.32, 0.59));
    lights[2] = normalize(vec3(-0.18, -0.62, 0.76));

    vec3 lCols[3];
    lCols[0] = vec3(0.96, 0.98, 1.0) * 0.98;
    lCols[1] = rimCol.rgb * 0.76;
    lCols[2] = vec3(0.76, 0.84, 0.96) * 0.42;

    vec3 specSum = vec3(0.0);
    for (int i = 0; i < 3; i++) {
      vec3 L = lights[i];
      float ndl = max(dot(N, L), 0.0);
      if (ndl <= 0.0) continue;
      vec3 H = normalize(L + Vdir);
      float ndh = max(dot(N, H), 0.0);
      float hdv = max(dot(H, Vdir), 0.0);

      // Sharp studio strip shaping in half-vector space (zero wide plastic bloom)
      float stripSharp = smoothstep(0.84, 0.992, ndh);
      float D1 = D_GGX(ndh, alpha1);
      float G1 = G_Smith(ndv, ndl, alpha1);
      vec3 F1 = F_Schlick(hdv, F0);
      vec3 lobe1 = (D1 * G1 * F1) / max(4.0 * ndv * ndl, 0.05) * (0.42 + 0.58 * stripSharp);

      float D2 = D_GGX_Aniso(N, Tdir, Bdir, H, alphaT, alphaB);
      float G2 = G_Smith(ndv, ndl, 0.14);
      vec3 lobe2 = (D2 * G2 * F1) / max(4.0 * ndv * ndl, 0.05) * (0.35 + 0.65 * rareWeight);

      specSum += (lobe1 * 0.28 + lobe2 * 0.22) * lCols[i] * ndl * matCfg.z;
    }
    col += clamp(specSum, 0.0, 2.4);

    // Conductor grazing Fresnel + restrained Bismuth/Titanium thin-film iridescence on crests/edges
    float fresnel = pow(1.0 - ndv, matCfg.w);
    float thinCrest = ss(0.065, 0.006, rFeat);
    vec3 irid = thinFilmTint(ndv, 1.35 + 0.45 * thinCrest + 0.25 * ridge);
    vec3 iridTint = mix(vec3(1.0), mix(vec3(0.76, 0.86, 1.0), irid, 0.45), clamp(fresnel * 1.4 + thinCrest * 0.5, 0.0, 1.0));
    col += rimCol.rgb * iridTint * fresnel * (0.44 + 0.30 * clamp(ptr.z, 0.0, 1.2));

    // Subsurface Rust-ember fissure glow strictly confined to sharp high-strain crevices (1%-5% total area, < 6%)
    float ridgeVein = pow(ss(0.72, 0.98, ridge), 2.2);
    float bandDepth = ss(-0.006, -0.040, d) * ss(-0.15, -0.032, d);
    float crevice = ridgeVein * bandDepth * ss(-0.20, 0.45, n.x);
    float shearCrest = clamp(ptr.z - 0.08, 0.0, 1.0) * pow(ss(0.70, 0.97, ridge), 2.0) * fresnel;
    float emberMask = clamp(crevice * 1.75 + shearCrest * 1.25, 0.0, 1.0);
    col += emberCfg.yzw * emberMask * emberCfg.x * 1.45;

    // Deep crevice AO
    float ao = ss(-0.16, 0.0, d);
    col *= mix(0.72, 1.0, ao);
    return col;
  }
  `;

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
    vec2 uv = gl_FragCoord.xy / V;
    vec2 p = (uv - 0.5) * 2.0;
    p.x *= V.x / max(V.y, 1.0);
    float pxTol = 2.0 / max(V.y, 1.0);

    float d, skin, ridge, rFeat;
    vec2 n, flowDir;
    evalCoreMass(p, T, ptr, phys, pxTol, d, n, skin, ridge, rFeat, flowDir);

    float e1 = 8.0, e2 = 8.0;
    int i1 = -1, i2 = -1;
    for (int i = 0; i < 12; i++) {
      if (i >= nb) break;
      vec4 a = Ba[i];
      if (length(p - a.xy) > length(a.zw) + Bb[i].x + length(Bc[i].xy) + 0.26) continue;
      float eb, sk, rb;
      vec2 nbv;
      evalBarb(p, a, Bb[i], Bc[i], pxTol, eb, nbv, sk, rb);
      if (eb < e1) {
        e2 = e1; i2 = i1;
        e1 = eb; i1 = i;
      } else if (eb < e2) {
        e2 = eb; i2 = i;
      }
    }

    outFld = vec4(d, n.x, n.y, clamp(skin, -1.0, 1.0));
    outId = vec4(clamp(ridge, 0.0, 1.0), float(i1 + 1) / 255.0, float(i2 + 1) / 255.0, clamp(rFeat * 3.0, 0.0, 1.0));
  }`;

  const SHOW_FS = `#version 300 es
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
  uniform vec4 Ba[12];
  uniform vec4 Bb[12];
  uniform vec4 Bc[12];
  uniform int ndrop;
  uniform vec4 Drop[3];
  uniform sampler2D fld;
  uniform sampler2D idt;
  uniform sampler2D matVenom;
  uniform sampler2D matRare;

  out vec4 pixel;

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
    float rFeat = idTex.a / 3.0;

    int i1 = int(idTex.g * 255.0 + 0.5) - 1;
    int i2 = int(idTex.b * 255.0 + 0.5) - 1;
    float kBarb = mix(0.068, 0.022, phys.y);

    for (int slot = 0; slot < 2; slot++) {
      int idx = (slot == 0) ? i1 : i2;
      if (idx < 0 || idx >= nb) continue;
      for (int i = 0; i < 12; i++) {
        if (i == idx) {
          float eb, sk, rb;
          vec2 nbv;
          evalBarb(p, Ba[i], Bb[i], Bc[i], pxTol, eb, nbv, sk, rb);
          sminBody(d, n, skin, rFeat, eb, nbv, sk, rb, kBarb);
          break;
        }
      }
    }

    // Plateau-Rayleigh transient mercury snap droplets (only active during strike/recoil)
    for (int i = 0; i < 3; i++) {
      if (i >= ndrop) break;
      vec4 drp = Drop[i];
      if (drp.z <= 0.001) continue;
      vec2 dv = p - drp.xy;
      float dl = length(dv);
      float ed = dl - drp.z;
      vec2 dn = dv / max(drp.z, 1e-4) * clamp(dl / max(drp.z, 1e-4), 0.0, 1.0);
      sminBody(d, n, skin, rFeat, ed, dn, -1.0, drp.z, 0.008);
    }

    float bodyAlpha = clamp(0.5 - d / (pxTol * 1.25), 0.0, 1.0);

    // Subtle ground contact shadow + strike ripples beneath floating sculpture
    float floorY = -0.54;
    float poolDist = length(vec2(p.x * 0.9, (p.y - floorY) * 3.4));
    float shadowAlpha = ss(0.68, 0.10, poolDist) * 0.56;
    vec3 floorCol = vec3(0.010, 0.013, 0.020);

    float ripGlow = 0.0;
    for (int i = 0; i < 4; i++) {
      if (rip[i].w <= 0.0) continue;
      vec2 re = (p - rip[i].xy) * vec2(1.0, 2.3);
      float rl = length(re);
      float radius = rip[i].z * 0.72;
      float ring = cos((rl - radius) * 36.0) * exp(-abs(rl - radius) * 15.0) * exp(-rip[i].z * 2.2);
      ripGlow += max(ring, 0.0) * rip[i].w * ss(0.0, 0.07, rip[i].z) * ss(0.92, 0.1, rl);
    }
    floorCol += rimCol.rgb * ripGlow * 0.34 + emberCfg.yzw * ripGlow * emberCfg.x * 0.14;

    vec2 flowDir = normalize(vec2(8.8 + 7.2 * cos(p.x * 5.4 - p.y * 4.6), 12.5) + 1e-4);
    vec3 bodyCol = (bodyAlpha > 0.001)
      ? shadeSculpture(p, d, n, skin, ridge, rFeat, flowDir, matCfg, emberCfg, rimCol, ptr, matVenom, matRare)
      : vec3(0.0);

    float aura = exp(-max(d, 0.0) * 34.0) * (0.04 + 0.10 * ptr.z);
    vec3 auraCol = mix(rimCol.rgb * 0.34, emberCfg.yzw * 0.38, clamp(ptr.z * 0.4, 0.0, 0.35)) * aura;

    float bgAlpha = clamp(shadowAlpha + ripGlow * 0.25 + aura * 0.55, 0.0, 0.85);
    vec3 bgCol = floorCol * shadowAlpha + auraCol;

    vec3 finalCol = mix(bgCol, bodyCol, bodyAlpha);
    float finalAlpha = max(bodyAlpha, bgAlpha);

    float dither = (fract(52.9829 * fract(dot(gl_FragCoord.xy, vec2(0.06711, 0.005837)))) - 0.5) * 0.005;
    finalCol = clamp(finalCol + dither * finalAlpha, 0.0, 1.0);
    pixel = vec4(finalCol * finalAlpha, finalAlpha);
  }`;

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
  uniform int ndrop;
  uniform vec4 Drop[3];
  uniform sampler2D matVenom;
  uniform sampler2D matRare;

  out vec4 pixel;

  void main() {
    vec2 uv = gl_FragCoord.xy / V;
    vec2 p = (uv - 0.5) * 2.0;
    p.x *= V.x / max(V.y, 1.0);
    float pxTol = 2.0 / max(V.y, 1.0);

    float d, skin, ridge, rFeat;
    vec2 n, flowDir;
    evalCoreMass(p, T, ptr, phys, pxTol, d, n, skin, ridge, rFeat, flowDir);

    float kBarb = mix(0.068, 0.022, phys.y);
    for (int i = 0; i < 8; i++) {
      if (i >= nb) break;
      vec4 a = Ba[i];
      if (length(p - a.xy) > length(a.zw) + Bb[i].x + length(Bc[i].xy) + 0.24) continue;
      float eb, sk, rb;
      vec2 nbv;
      evalBarb(p, a, Bb[i], Bc[i], pxTol, eb, nbv, sk, rb);
      sminBody(d, n, skin, rFeat, eb, nbv, sk, rb, kBarb);
    }

    for (int i = 0; i < 3; i++) {
      if (i >= ndrop) break;
      vec4 drp = Drop[i];
      if (drp.z <= 0.001) continue;
      vec2 dv = p - drp.xy;
      float dl = length(dv);
      float ed = dl - drp.z;
      vec2 dn = dv / max(drp.z, 1e-4) * clamp(dl / max(drp.z, 1e-4), 0.0, 1.0);
      sminBody(d, n, skin, rFeat, ed, dn, -1.0, drp.z, 0.008);
    }

    float bodyAlpha = clamp(0.5 - d / (pxTol * 1.3), 0.0, 1.0);
    float floorY = -0.54;
    float poolDist = length(vec2(p.x * 0.9, (p.y - floorY) * 3.4));
    float shadowAlpha = ss(0.68, 0.10, poolDist) * 0.56;
    vec3 floorCol = vec3(0.010, 0.013, 0.020);

    float ripGlow = 0.0;
    for (int i = 0; i < 4; i++) {
      if (rip[i].w <= 0.0) continue;
      vec2 re = (p - rip[i].xy) * vec2(1.0, 2.3);
      float rl = length(re);
      float radius = rip[i].z * 0.72;
      float ring = cos((rl - radius) * 36.0) * exp(-abs(rl - radius) * 15.0) * exp(-rip[i].z * 2.2);
      ripGlow += max(ring, 0.0) * rip[i].w * ss(0.0, 0.07, rip[i].z) * ss(0.92, 0.1, rl);
    }
    floorCol += rimCol.rgb * ripGlow * 0.34 + emberCfg.yzw * ripGlow * emberCfg.x * 0.14;

    vec3 bodyCol = (bodyAlpha > 0.001)
      ? shadeSculpture(p, d, n, skin, ridge, rFeat, flowDir, matCfg, emberCfg, rimCol, ptr, matVenom, matRare)
      : vec3(0.0);

    float aura = exp(-max(d, 0.0) * 34.0) * (0.04 + 0.10 * ptr.z);
    vec3 auraCol = mix(rimCol.rgb * 0.34, emberCfg.yzw * 0.38, clamp(ptr.z * 0.4, 0.0, 0.35)) * aura;
    float bgAlpha = clamp(shadowAlpha + ripGlow * 0.25 + aura * 0.55, 0.0, 0.85);
    vec3 finalCol = mix(floorCol * shadowAlpha + auraCol, bodyCol, bodyAlpha);
    float finalAlpha = max(bodyAlpha, bgAlpha);
    float dither = (fract(52.9829 * fract(dot(gl_FragCoord.xy, vec2(0.06711, 0.005837)))) - 0.5) * 0.005;
    finalCol = clamp(finalCol + dither * finalAlpha, 0.0, 1.0);
    pixel = vec4(finalCol * finalAlpha, finalAlpha);
  }`;

  // Crisp studio-strip fallback matcap bytes before PNG load finishes
  function makeFallbackMatcapBytes(rare) {
    const size = 64;
    const data = new Uint8Array(size * size * 4);
    for (let y = 0; y < size; y++) {
      for (let x = 0; x < size; x++) {
        const nx = (x / (size - 1)) * 2 - 1;
        const ny = 1 - (y / (size - 1)) * 2;
        const r2 = Math.min(1, nx * nx + ny * ny);
        const nz = Math.sqrt(Math.max(0, 1 - r2));
        const rx = 2 * nz * nx;
        const ry = 2 * nz * ny;
        const u1 = rx * 0.887 - ry * -0.462;
        const v1 = rx * -0.462 + ry * 0.887;
        const strip1 = (1 - smoothstep(0.025, 0.055, Math.abs(u1 + 0.34))) * (1 - smoothstep(0.45, 0.58, Math.abs(v1 - 0.14)));
        const u2 = rx * 0.814 - ry * 0.581;
        const v2 = rx * 0.581 + ry * 0.814;
        const strip2 = (1 - smoothstep(0.02, 0.04, Math.abs(u2 - 0.52))) * (1 - smoothstep(0.32, 0.44, Math.abs(v2 + 0.08)));
        const base = rare ? 0.018 : 0.005;
        const r = clamp(base + strip1 * 0.92 + strip2 * 0.65, 0, 1);
        const g = clamp(base * 1.15 + strip1 * 0.95 + strip2 * 0.70, 0, 1);
        const b = clamp(base * 1.45 + strip1 * 1.0 + strip2 * 0.78, 0, 1);
        const idx = (y * size + x) * 4;
        data[idx] = Math.round(r * 255);
        data[idx + 1] = Math.round(g * 255);
        data[idx + 2] = Math.round(b * 255);
        data[idx + 3] = 255;
      }
    }
    return { size, data };
  }

  // Non-Newtonian Shear Barb, Plateau-Rayleigh Droplet & Ripple State
  const MAX_BARBS = 12;
  const ANCHORS = [
    [-0.08, 0.04, -0.36, 0.93],
    [0.08, 0.14, 0.34, 0.94],
    [0.14, -0.02, 0.88, 0.47],
    [0.12, -0.14, 0.95, -0.22],
    [-0.14, -0.04, -0.90, 0.42],
    [-0.16, -0.18, -0.92, -0.34],
    [0.08, -0.26, 0.82, -0.44],
    [0.02, 0.08, -0.20, 0.97],
  ];
  let bursts = [];
  let droplets = []; // { x0, y0, vx, vy, age, dur, r }
  let ripples = [];

  const ptr = {
    x: 0.10,
    y: 0.06,
    tx: 0.10,
    ty: 0.06,
    seen: false,
    shear: 0,
    impulse: 0,
    lastHitTime: -10,
  };

  function spawnStrike(px, py, vx, vy, power) {
    const speed = Math.hypot(vx, vy);
    const dirX = speed > 0.05 ? vx / speed : 0.25;
    const dirY = speed > 0.05 ? vy / speed : 0.96;
    const count = Math.min(6, 3 + Math.round(power * 3));
    for (let i = 0; i < count; i++) {
      const anc = ANCHORS[(i + Math.floor(Math.random() * ANCHORS.length)) % ANCHORS.length];
      let nx = anc[2] * 0.55 + (px - anc[0]) * 0.45 + dirX * 0.30;
      let ny = anc[3] * 0.55 + (py - anc[1]) * 0.45 + dirY * 0.30;
      const nl = Math.hypot(nx, ny) || 1;
      nx /= nl;
      ny /= nl;
      const len = (0.24 + 0.22 * power) * (0.85 + 0.3 * Math.random());
      const dur = 0.68 + (1.0 - physics.viscosity) * 0.52;
      bursts.push({
        x: anc[0],
        y: anc[1],
        nx,
        ny,
        age: 0,
        dur,
        len: len * 1.28,
        r: 0.036 + 0.020 * power,
        curl: (Math.random() - 0.5) * 0.11,
        seed: i * 1.37 + Math.random() * 2.0,
      });

      // Spawn 1..3 transient Plateau-Rayleigh snap droplets along strike vector
      if (i < Math.min(3, 1 + Math.round(power * 2))) {
        const launchDist = len * (0.95 + 0.28 * Math.random());
        droplets.push({
          x0: anc[0] * 0.85 + nx * len * 0.65,
          y0: anc[1] * 0.85 + ny * len * 0.65,
          vx: nx * launchDist * 0.52,
          vy: ny * launchDist * 0.52,
          age: 0,
          dur: dur * 0.92,
          r: 0.016 + 0.012 * power,
        });
      }
    }
    if (bursts.length > MAX_BARBS) bursts = bursts.slice(-MAX_BARBS);
    if (droplets.length > 3) droplets = droplets.slice(-3);
    ripples.push({ x: clamp(px, -0.6, 0.6), y: -0.54, age: 0, amp: clamp(0.4 + power * 0.8, 0.3, 1.3) });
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
        notifySubscribers('strike');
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
    const dropArr = new Float32Array(3 * 4);
    const ripArr = new Float32Array(4 * 4);

    function render(dt) {
      if (gl.isContextLost()) return;
      resize();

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

      const activeBarbs = [];
      for (let i = bursts.length - 1; i >= 0; i--) {
        const b = bursts[i];
        b.age += dt;
        const t = b.age / b.dur;
        if (t >= 1) {
          bursts.splice(i, 1);
          continue;
        }
        const up = smoothstep(0.0, 0.22, t);
        const down = smoothstep(0.42, 1.0, t);
        const ext = (1 - (1 - up) ** 2.4) * (1 - down ** 1.45);
        const vib = smoothstep(0.18, 0.28, t) * (1 - smoothstep(0.42, 0.65, t)) * Math.sin(clock * 46.0 + b.seed) * 0.024;
        const neck = smoothstep(0.16, 0.34, t) * (1.0 - smoothstep(0.60, 0.92, t)) * 0.72;
        const len = b.len * ext;
        if (len > 0.01) {
          const perpX = -b.ny;
          const perpY = b.nx;
          activeBarbs.push({
            ax: b.x,
            ay: b.y,
            dx: b.nx * len,
            dy: b.ny * len,
            r0: b.r * lerp(1.0, 0.65, down),
            mid: 0.008,
            r1: 0.0,
            share: 0.36,
            bx: perpX * (b.curl * ext + vib),
            by: perpY * (b.curl * ext + vib) - len * 0.12 * down,
            skin: -0.65,
            neck,
          });
        }
      }

      if (ptr.seen) {
        const distCenter = Math.hypot(ptr.x, ptr.y);
        if (distCenter < 0.95 && distCenter > 0.16) {
          const reachStrength = smoothstep(0.95, 0.32, distCenter) * (0.45 + 0.55 * clamp(ptr.shear, 0, 1));
          for (let k = 0; k < 2; k++) {
            const anc = ANCHORS[k * 2];
            let dx = ptr.x - anc[0] * 0.85;
            let dy = ptr.y - anc[1] * 0.85;
            const dl = Math.hypot(dx, dy) || 1;
            const reachLen = Math.min(dl * 0.70, 0.32) * reachStrength;
            if (reachLen > 0.02 && activeBarbs.length < MAX_BARBS) {
              dx /= dl;
              dy /= dl;
              activeBarbs.push({
                ax: anc[0] * 0.82,
                ay: anc[1] * 0.82,
                dx: dx * reachLen,
                dy: dy * reachLen,
                r0: 0.046 * (0.6 + 0.4 * reachStrength),
                mid: 0.006,
                r1: 0.0,
                share: 0.40,
                bx: -dy * 0.028 * Math.sin(clock * 4.2 + k * 2.1),
                by: dx * 0.028 * Math.sin(clock * 4.2 + k * 2.1),
                skin: 0.88,
                neck: 0.0,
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
        bcArr[o] = q.bx; bcArr[o + 1] = q.by; bcArr[o + 2] = q.skin; bcArr[o + 3] = q.neck || 0;
      }

      // Advance Plateau-Rayleigh snap droplets (present ONLY during transient strike/recoil)
      dropArr.fill(0);
      let ndrop = 0;
      for (let i = droplets.length - 1; i >= 0; i--) {
        const dObj = droplets[i];
        dObj.age += dt;
        const t = dObj.age / dObj.dur;
        if (t >= 1) {
          droplets.splice(i, 1);
          continue;
        }
        // Detach (0..0.38) -> Peak hang -> Damp-recoil back into core (0.38..1.0)
        const arc = Math.sin(Math.PI * Math.pow(t, 0.72));
        const px = dObj.x0 + dObj.vx * arc;
        const py = dObj.y0 + dObj.vy * arc;
        const rad = dObj.r * smoothstep(0.04, 0.18, t) * (1.0 - smoothstep(0.75, 1.0, t));
        if (rad > 0.002 && ndrop < 3) {
          const o = ndrop * 4;
          dropArr[o] = px;
          dropArr[o + 1] = py;
          dropArr[o + 2] = rad;
          dropArr[o + 3] = 1.0;
          ndrop++;
        }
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
      const emberStrength = physics.emberGlow * (0.42 + 0.52 * pr.emberScale);

      gl.bindVertexArray(vao);

      if (useTwoPass && pField && pShow) {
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
        gl.uniform1i(U(pShow, 'ndrop'), ndrop);
        if (ndrop > 0) gl.uniform4fv(U(pShow, 'Drop'), dropArr);
        gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, texFld); gl.uniform1i(U(pShow, 'fld'), 0);
        gl.activeTexture(gl.TEXTURE1); gl.bindTexture(gl.TEXTURE_2D, texId); gl.uniform1i(U(pShow, 'idt'), 1);
        gl.activeTexture(gl.TEXTURE2); gl.bindTexture(gl.TEXTURE_2D, texVenom); gl.uniform1i(U(pShow, 'matVenom'), 2);
        gl.activeTexture(gl.TEXTURE3); gl.bindTexture(gl.TEXTURE_2D, texRare); gl.uniform1i(U(pShow, 'matRare'), 3);
        gl.drawArrays(gl.TRIANGLES, 0, 3);
      } else if (pSingle) {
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
        gl.uniform1i(U(pSingle, 'ndrop'), ndrop);
        if (ndrop > 0) gl.uniform4fv(U(pSingle, 'Drop'), dropArr);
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

  Promise.all([
    loadImage('media/matcap-venom.png?v=20261226v3'),
    loadImage('media/matcap-rare.png?v=20261226v3'),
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

  window.VenomEngine.strike = (x = 0.25, y = 0.15, power = 1.0) => {
    ptr.tx = clamp(x, -1, 1);
    ptr.ty = clamp(y, -1, 1);
    ptr.seen = true;
    ptr.impulse = clamp(ptr.impulse + power, 0, 1.4);
    spawnStrike(ptr.tx, ptr.ty, x, y, clamp(power, 0.3, 1.2));
    notifySubscribers('strike');
  };

  requestAnimationFrame(() => {
    const r = canvas.getBoundingClientRect();
    if (r.width > 0 && r.height > 0 && r.top < window.innerHeight && r.bottom > 0) {
      visible = true;
      stateInfo.visible = true;
      wake();
    }
  });
})();
