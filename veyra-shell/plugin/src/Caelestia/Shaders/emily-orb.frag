#version 440

layout(location = 0) in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;

layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
    float uTime;
    float uEnergy;
    float uMode;
    float uIntro;
    float uLevel;
};

vec2 rot2(vec2 v, float a) {
    float c = cos(a);
    float s = sin(a);
    return vec2(v.x * c - v.y * s, v.x * s + v.y * c);
}

vec3 iridescentHue(float t) {
    vec3 c0 = vec3(0.05, 0.92, 1.00); // electric cyan
    vec3 c1 = vec3(0.18, 0.45, 1.00); // azure
    vec3 c2 = vec3(0.58, 0.24, 1.00); // violet
    vec3 c3 = vec3(1.00, 0.18, 0.64); // magenta
    vec3 c4 = vec3(0.16, 1.00, 0.82); // mint aqua
    float x = fract(t) * 5.0;
    if (x < 1.0) return mix(c0, c1, smoothstep(0.0, 1.0, x));
    if (x < 2.0) return mix(c1, c2, smoothstep(0.0, 1.0, x - 1.0));
    if (x < 3.0) return mix(c2, c3, smoothstep(0.0, 1.0, x - 2.0));
    if (x < 4.0) return mix(c3, c4, smoothstep(0.0, 1.0, x - 3.0));
    return mix(c4, c0, smoothstep(0.0, 1.0, x - 4.0));
}

void main() {
    vec2 p = (qt_TexCoord0 - 0.5) * 2.0;
    float r = length(p);
    float ang = atan(p.y, p.x);

    float energy = clamp(uEnergy, 0.25, 1.0);
    float intro = clamp(uIntro, 0.0, 1.0);
    float level = clamp(uLevel, 0.0, 1.0);

    // Smooth per-state weights: 0 = Idle, 1 = Listening, 2 = Thinking, 3 = Speaking, 4 = Alert
    float wListen = clamp(1.0 - abs(uMode - 1.0), 0.0, 1.0);
    float wThink  = clamp(1.0 - abs(uMode - 2.0), 0.0, 1.0);
    float wSpeak  = clamp(1.0 - abs(uMode - 3.0), 0.0, 1.0);
    float wAlert  = smoothstep(3.2, 4.0, uMode);
    float wIdle   = clamp(1.0 - (wListen + wThink + wSpeak + wAlert), 0.0, 1.0);

    // Distinct silhouette radius per state:
    // - Idle: gentle calm breathing
    // - Listening: expands reactively with live mic energy
    // - Thinking: contracts slightly into a focused core while orbital arcs spin outside
    // - Speaking: lively vocal expansion driven by live TTS loudness
    float baseR = 0.68;
    float radiusScale =
        wIdle   * (1.00 + 0.018 * sin(uTime * 1.8)) +
        wListen * (1.03 + 0.025 * sin(uTime * 4.8) + 0.095 * level) +
        wThink  * (0.91 + 0.020 * sin(uTime * 3.6)) +
        wSpeak  * (1.02 + 0.030 * sin(uTime * 6.5) + 0.105 * level) +
        wAlert  * (1.00 + 0.035 * abs(sin(uTime * 5.0)));
    float effR = baseR * radiusScale;

    // State-specific outer aura tint so every phase is unmistakable at a glance
    vec3 idleAura   = iridescentHue(ang / 6.2831853 + uTime * 0.10);
    vec3 listenAura = mix(vec3(0.05, 0.96, 0.72), vec3(0.10, 0.78, 1.00), 0.5 + 0.5 * sin(ang * 2.0 - uTime * 2.6));
    vec3 thinkAura  = mix(vec3(0.56, 0.26, 1.00), vec3(1.00, 0.76, 0.28), 0.5 + 0.5 * cos(ang * 2.0 + uTime * 3.4));
    vec3 speakAura  = mix(vec3(1.00, 0.34, 0.58), vec3(0.18, 0.92, 1.00), 0.5 + 0.5 * sin(ang * 2.0 + uTime * 3.0));
    vec3 alertAura  = vec3(1.00, 0.38, 0.28);

    vec3 auraTint = idleAura * wIdle
                  + listenAura * wListen
                  + thinkAura * wThink
                  + speakAura * wSpeak
                  + alertAura * wAlert;

    float outDist = max(r - effR, 0.0);
    float outerFade = 1.0 - smoothstep(effR, 0.99, r);
    float bloomBoost = energy + (wListen + wSpeak) * level * 0.35;
    float bloom = exp(-outDist * mix(7.2, 4.2, clamp(bloomBoost, 0.0, 1.0))) * outerFade * mix(0.36, 0.82, clamp(bloomBoost, 0.0, 1.0));

    // --- Outer State Choreographies ---
    vec3 outerFx = vec3(0.0);

    // 1) Listening: 2 inward-contracting emerald-cyan acoustic intake rings (drawn into the mic)
    if (wListen > 0.005) {
        float lAmp = 0.45 + 0.75 * level;
        for (int k = 0; k < 2; ++k) {
            float phase = fract(-uTime * 0.62 + float(k) * 0.5); // 1 -> 0 contracts inward
            float ringR = mix(effR, 0.97, phase);
            float ring = exp(-abs(r - ringR) * mix(34.0, 22.0, level)) * sin(phase * 3.14159265);
            outerFx += listenAura * ring * outerFade * wListen * lAmp * 0.95;
        }
    }

    // 2) Thinking: dual counter-rotating orbital comet arcs around the focused sphere
    if (wThink > 0.005) {
        float orbitR1 = effR + 0.115;
        float orbitR2 = effR + 0.195;

        float a1 = fract((ang - uTime * 2.35) / 6.2831853);
        float arc1 = smoothstep(0.32, 0.96, a1) * (1.0 - smoothstep(0.96, 1.0, a1));
        float head1 = exp(-pow(1.0 - a1, 2.0) * 140.0);
        float ring1 = exp(-abs(r - orbitR1) * 48.0);
        outerFx += mix(vec3(0.62, 0.34, 1.00), vec3(1.00, 0.88, 0.55), head1) * ring1 * (arc1 * 0.95 + head1 * 1.4) * outerFade * wThink;

        float a2 = fract((-ang - uTime * 1.75 + 1.57) / 6.2831853);
        float arc2 = smoothstep(0.42, 0.96, a2) * (1.0 - smoothstep(0.96, 1.0, a2));
        float head2 = exp(-pow(1.0 - a2, 2.0) * 120.0);
        float ring2 = exp(-abs(r - orbitR2) * 52.0);
        outerFx += mix(vec3(0.96, 0.28, 0.78), vec3(0.42, 0.92, 1.00), head2) * ring2 * (arc2 * 0.85 + head2 * 1.2) * outerFade * wThink;
    }

    // 3) Speaking: 3 cascading outward soundwave rings driven by live TTS loudness
    if (wSpeak > 0.005) {
        float sAmp = 0.42 + 0.95 * level;
        for (int k = 0; k < 3; ++k) {
            float phase = fract(uTime * 0.78 + float(k) * 0.33333);
            float ringR = mix(effR, 0.98, phase);
            float ringW = mix(36.0, 20.0, level);
            float ring = exp(-abs(r - ringR) * ringW) * (1.0 - phase) * smoothstep(0.0, 0.12, phase);
            vec3 ringCol = mix(vec3(1.00, 0.42, 0.56), vec3(0.24, 0.95, 1.00), float(k) * 0.42);
            outerFx += ringCol * ring * outerFade * wSpeak * sAmp * 1.15;
        }
    }

    // --- Sphere Interior ---
    float rn = min(r / effR, 1.0);
    float z = sqrt(max(0.0, 1.0 - rn * rn));
    float sphereMask = 1.0 - smoothstep(effR - 0.022, effR + 0.010, r);

    vec2 sp = (p / effR) / (0.60 + 0.60 * z);
    // Entrance unwind + Thinking logarithmic vortex swirl
    float swirlAngle = (1.0 - intro) * 3.8 * (1.15 - 0.5 * rn)
                     + wThink * (uTime * 1.65 + (1.0 - rn) * 3.2);
    sp = rot2(sp, swirlAngle);

    vec3 interior = vec3(0.018, 0.028, 0.088) + auraTint * (0.045 + 0.04 * (wListen + wSpeak) * level);

    // 5 volumetric Siri plasma ribbons with state-tuned palettes and speeds
    vec3 plasma = vec3(0.0);
    float waveAmp = mix(0.28, 0.56, energy) + (wListen + wSpeak) * level * 0.24;
    float flowSpeed = mix(0.85, 1.80, energy) + wThink * 0.95 + wSpeak * (0.45 + 0.65 * level);

    for (int i = 0; i < 5; ++i) {
        float fi = float(i);
        float rotAngle = fi * 1.256637 + uTime * (0.28 + fi * 0.07) * (mod(fi, 2.0) < 0.5 ? 1.0 : -0.82);
        vec2 q = rot2(sp, rotAngle);

        float warp1 = sin(q.x * (2.6 + fi * 0.35) + uTime * flowSpeed * (1.05 + fi * 0.13) + fi * 1.7);
        float warp2 = cos(q.x * (4.1 - fi * 0.25) - uTime * flowSpeed * (0.78 + fi * 0.09) + q.y * 1.8);
        float curveY = q.y + waveAmp * (0.62 * warp1 + 0.38 * warp2);

        float pinch = 0.09 + 0.05 * sin(q.x * 2.2 + uTime * 1.1 + fi);
        float d = max(abs(curveY) - pinch * 0.25, 0.0);

        float coreGlow = 0.024 / (d * d + 0.018);
        float softMist = 0.24 * exp(-d * 3.1);

        vec3 baseCol;
        if (i == 0) baseCol = vec3(0.02, 0.94, 1.00);
        else if (i == 1) baseCol = vec3(0.56, 0.24, 1.00);
        else if (i == 2) baseCol = vec3(1.00, 0.18, 0.64);
        else if (i == 3) baseCol = vec3(0.16, 1.00, 0.84);
        else baseCol = vec3(0.18, 0.52, 1.00);

        vec3 listenCol = (mod(fi, 2.0) < 0.5) ? vec3(0.04, 1.00, 0.76) : vec3(0.12, 0.82, 1.00);
        vec3 thinkCol  = (i == 2 || i == 4) ? vec3(1.00, 0.78, 0.30) : vec3(0.62, 0.24, 1.00);
        vec3 speakCol  = (i == 0 || i == 3) ? vec3(1.00, 0.36, 0.52) : ((i == 2) ? vec3(1.00, 0.76, 0.28) : vec3(0.14, 0.92, 1.00));

        vec3 ribbonCol = baseCol * wIdle
                       + mix(baseCol, listenCol, 0.78) * wListen
                       + mix(baseCol, thinkCol, 0.82) * wThink
                       + mix(baseCol, speakCol, 0.80) * wSpeak
                       + vec3(1.00, 0.42, 0.28) * wAlert;

        float ribbonWeight = mix(0.45, 0.85, energy) * (1.0 - wListen * 0.25);
        plasma += ribbonCol * (coreGlow * ribbonWeight + softMist * 0.62);
    }

    // Listening interior: crisp live 3-harmonic voice oscilloscope wave across the orb center
    if (wListen > 0.005) {
        vec2 lp = p / effR;
        float envX = pow(max(0.0, 1.0 - lp.x * lp.x), 1.35);
        float amp = (0.08 + 0.42 * level) * envX;
        float wave1 = sin(lp.x * 7.5 - uTime * 7.2) * amp;
        float wave2 = sin(lp.x * 12.5 + uTime * 9.5 + 1.2) * amp * 0.58;
        float wave3 = cos(lp.x * 5.0 - uTime * 5.0 - 0.8) * amp * 0.42;

        float wGlow1 = exp(-abs(lp.y - wave1) * 26.0);
        float wGlow2 = exp(-abs(lp.y - wave2) * 32.0);
        float wGlow3 = exp(-abs(lp.y - wave3) * 36.0);

        vec3 oscCol = vec3(0.65, 1.00, 0.94) * wGlow1 * (0.95 + 0.90 * level)
                    + vec3(0.12, 0.96, 1.00) * wGlow2 * (0.65 + 0.70 * level)
                    + vec3(0.10, 1.00, 0.68) * wGlow3 * (0.50 + 0.60 * level);
        plasma += oscCol * wListen;
    }

    // Center luminous breathing core (strongest during Speaking & Thinking)
    float corePower = mix(0.26, 0.55, energy)
                    + wSpeak * (0.35 + 0.85 * level)
                    + wThink * (0.25 + 0.20 * sin(uTime * 5.2));
    float centerGlow = exp(-rn * rn * mix(2.4, 3.8, wThink)) * corePower;
    vec3 coreTint = vec3(0.68, 0.86, 1.00) * wIdle
                  + vec3(0.55, 1.00, 0.90) * wListen
                  + vec3(1.00, 0.86, 0.52) * wThink
                  + vec3(1.00, 0.82, 0.78) * wSpeak
                  + vec3(1.00, 0.72, 0.58) * wAlert;
    plasma += coreTint * centerGlow;

    vec3 mappedPlasma = 1.0 - exp(-plasma * 1.28);
    vec3 sphereCol = interior + mappedPlasma * (0.88 + 0.24 * z);

    // 3D iridescent Fresnel glass rim + dome specular
    vec3 normal3 = normalize(vec3(p / effR, max(z, 0.001)));
    float fresnel = pow(1.0 - z, 2.5);
    sphereCol += auraTint * fresnel * (0.95 + 0.35 * (wListen + wSpeak) * level);

    vec3 lightDir = normalize(vec3(-0.46, -0.54, 0.70));
    float specSharp = pow(max(dot(normal3, lightDir), 0.0), 26.0);
    float specSoft = pow(max(dot(normal3, lightDir), 0.0), 5.0);
    sphereCol += vec3(1.0) * (specSharp * 0.52 + specSoft * 0.11);

    float edgeHighlight = exp(-abs(r - effR) * 65.0) * (0.45 + 0.25 * (wListen + wSpeak) * level);
    sphereCol += mix(vec3(0.85, 0.96, 1.0), auraTint, 0.55) * edgeHighlight;

    vec3 outerCol = auraTint * bloom + outerFx;
    float outerAlpha = clamp(bloom + max(max(outerFx.r, outerFx.g), outerFx.b), 0.0, 1.0);
    float alpha = clamp(max(sphereMask, outerAlpha), 0.0, 1.0);
    vec3 finalRgb = mix(outerCol, sphereCol, sphereMask) + outerCol * (1.0 - sphereMask) * 0.28;

    fragColor = vec4(finalRgb * alpha, alpha) * qt_Opacity;
}
