// Both shaders output premultiplied colour for direct Canvas 2D compositing.
// One triangle covers the active part of the scratch buffer. texelFetch keeps
// small sprites isolated from any previous upload to the same texture.
export const spriteVertex = `#version 300 es
void main() {
  vec2 p = vec2(gl_VertexID == 1 ? 2.0 : 0.0, gl_VertexID == 2 ? 2.0 : 0.0);
  gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0);
}`;

export const spriteFragment = `#version 300 es
precision highp float;
uniform sampler2D image;
uniform int spriteHeight;
uniform vec3 tint;
out vec4 result;
void main() {
  ivec2 cell = ivec2(gl_FragCoord.xy);
  vec4 pixel = texelFetch(image, ivec2(cell.x, spriteHeight - 1 - cell.y), 0);
  // A mania light replaces alpha with the brightest premultiplied
  // channel. Black disappears while additive RGB stays unchanged.
  if (tint.r < 0.0)
    result = vec4(pixel.rgb, max(pixel.r, max(pixel.g, pixel.b)));
  else
    result = vec4(pixel.rgb * tint, pixel.a);
}`;

// One instance per segment, with its two endpoints in slider-local units.
// The padded rectangle covers both round caps at any orientation.
export const trackVertex = `#version 300 es
layout(location=0) in vec4 segment;
uniform vec2 extent;
uniform float radius;
uniform float pixel;
out vec2 local;
flat out float span;
void main() {
  vec2 delta = segment.zw - segment.xy;
  span = length(delta);
  vec2 dir = span > 0.0 ? delta / span : vec2(1.0, 0.0);
  float pad = radius + pixel;
  local = vec2((gl_VertexID & 1) == 0 ? -pad : span + pad,
               (gl_VertexID & 2) == 0 ? -pad : pad);
  vec2 p = segment.xy + dir * local.x + vec2(-dir.y, dir.x) * local.y;
  gl_Position = vec4((p / extent * 2.0 - 1.0) * vec2(1.0, -1.0), 0.0, 1.0);
}`;

export const trackFragment = `#version 300 es
precision highp float;
in vec2 local;
flat in float span;
uniform float radius;
uniform float pixel;
uniform vec3 border;
uniform vec3 bands[13];
uniform float argonOpacity;
out vec4 result;

float coverage(float r, float d) {
  return clamp(0.5 + (r * radius - d) / pixel, 0.0, 1.0);
}

void main() {
  float d = length(vec2(local.x - clamp(local.x, 0.0, span), local.y));
  if (d > radius + pixel * 0.5) discard;
  // The closest segment wins. Turns, repeats and self-crossings have
  // exactly one interior, with no accumulated alpha or internal seams.
  gl_FragDepth = d / (radius + pixel);
  if (argonOpacity > 0.0) {
    float inside = coverage(40.0 / 58.0, d);
    result = vec4(border, 1.0) * coverage(50.0 / 58.0, d) * (1.0 - inside);
    result = mix(result, vec4(bands[0], 1.0), inside * argonOpacity);
    return;
  }
  // Match the legacy five shadow strokes and thirteen discrete colour
  // bands. Only the two bands at the nearest transition can contribute.
  const float innerRadius = 52.0 / 64.0;
  float inside = coverage(innerRadius, d);
  float shade = 0.0;
  if (inside < 1.0) {
    for (int i = 0; i < 5; ++i) {
      float mask = coverage(1.0 - float(i) / 64.0, d);
      shade += (1.0 - shade) * mask * (16.0 / 255.0);
    }
  }
  result = mix(vec4(0.0, 0.0, 0.0, shade), vec4(border, 1.0), coverage(59.0 / 64.0, d));
  float level = 13.0 * (1.0 - d / (radius * innerRadius));
  int band = int(clamp(floor(level + 0.5), 1.0, 12.0));
  float t = coverage(innerRadius * (1.0 - float(band) / 13.0), d);
  vec3 colour = mix(bands[band - 1], bands[band], t);
  result = mix(result * (1.0 - inside), vec4(colour, 1.0), inside);
  result *= 1.0 - 0.3 * inside;
}`;
