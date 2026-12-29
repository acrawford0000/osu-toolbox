// Instanced, premultiplied overlay. The atlas holds Inter outlines and the
// player's own HUD art. Shapes cover the continuously moving meter and clock.
@group(0) @binding(0) var atlas: texture_2d<f32>;
@group(0) @binding(1) var linear_filter: sampler;
struct Vertex {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
    @location(1) color: vec4f,
    @location(2) local: vec2f,
    @location(3) params: vec4f,
}
@vertex fn vertex(@builtin(vertex_index) index: u32, @location(0) rect: vec4f,
                  @location(1) source: vec4f, @location(2) color: vec4f,
                  @location(3) params: vec4f) -> Vertex {
    let f = vec2f(f32(index & 1u), f32(index >> 1u));
    let pos = rect.xy + f * rect.zw;
    var out: Vertex;
    out.position = vec4f(pos * vec2f(2,-2) + vec2f(-1,1),0,1);
    out.uv = source.xy + f * source.zw;
    out.color = color;
    out.local = (f - 0.5) * params.xy;
    out.params = params;
    return out;
}
@fragment fn fragment(v: Vertex) -> @location(0) vec4f {
    if v.params.z < 0.0 {
        return textureSampleLevel(atlas,linear_filter,v.uv / vec2f(textureDimensions(atlas)),0.0) * v.color;
    }
    let r = v.params.z;
    let d = abs(v.local) - 0.5 * v.params.xy + r;
    let edge = length(max(d, vec2f(0))) + min(max(d.x,d.y),0.0) - r;
    let coverage = clamp(0.5 - edge, 0.0, 1.0);
    var ink = v.color;
    if v.params.w >= 0.0 {
        let radius = length(v.local);
        let theta = atan2(v.local.x,-v.local.y);
        let fraction = select(theta + 6.2831853, theta, theta >= 0.0) / 6.2831853;
        let filled = clamp((v.params.w - fraction) * radius * 6.2831853 + 0.5, 0.0, 1.0);
        ink = mix(ink,vec4f(0.63,0.65,0.68,0.8),filled);
        ink = mix(ink,vec4f(0.95,0.97,1,1),max(clamp(edge+1.5,0.,1.), clamp(2.-radius,0.,1.)));
    }
    return ink * coverage;
}
