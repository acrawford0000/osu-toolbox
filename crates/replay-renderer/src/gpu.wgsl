// Each instance covers a capsule, sprite or slider tile in physical pixels.
// Zero atlas width selects shapes, with height holding a tile's segment count.
@group(0) @binding(0) var atlas: texture_2d<f32>;
@group(0) @binding(1) var linear_sampler: sampler;

@group(0) @binding(2) var<storage, read> segments: array<vec4f>;

struct Quad {
    @builtin(position) position: vec4f,
    @location(0) local: vec2f,
    @location(1) @interpolate(flat) shape: vec3f,
    @location(2) @interpolate(flat) tint: vec4f,
    @location(3) @interpolate(flat) region: vec4f,
}

@vertex
fn vertex(
    @builtin(vertex_index) vertex_id: u32,
    @location(0) endpoints: vec4f,
    @location(1) radii_and_scale: vec4f,
    @location(2) tint: vec4f,
    @location(3) rect: vec4u,
) -> Quad {
    if rect.z != 0u {
        let uv = vec2f(f32(vertex_id & 1u), f32((vertex_id >> 1u) & 1u));
        let offset = (2.0 * uv - 1.0) * endpoints.zw;
        let axis = radii_and_scale.xy;
        let pixel = endpoints.xy + offset.x * axis + offset.y * vec2f(-axis.y, axis.x);
        let clip = pixel * radii_and_scale.zw + vec2f(-1.0, 1.0);
        return Quad(vec4f(clip, 0.0, 1.0), uv, vec3f(0.0), tint, vec4f(rect));
    }
    if rect.w != 0u {
        let uv = vec2f(f32(vertex_id & 1u), f32((vertex_id >> 1u) & 1u));
        let pixel = endpoints.xy + uv * endpoints.zw;
        let clip = pixel * radii_and_scale.zw + vec2f(-1.0, 1.0);
        let border = vec3f(f32(rect.x & 255u), f32(rect.x >> 8u), f32(rect.y)) / 255.0;
        return Quad(vec4f(clip, 0.0, 1.0), pixel, vec3f(radii_and_scale.xy, f32(rect.w)),
                    tint, vec4f(border, -1.0));
    }
    let segment = endpoints.zw - endpoints.xy;
    let span = length(segment);
    let axis = select(vec2f(1.0, 0.0), segment / max(span, 0.0001), span > 0.0001);
    let normal = vec2f(-axis.y, axis.x);
    let pad = radii_and_scale.x + 0.5;
    let x = select(-pad, span + pad, (vertex_id & 1u) != 0u);
    let y = select(-pad, pad, (vertex_id & 2u) != 0u);
    let pixel = endpoints.xy + axis * x + normal * y;
    let clip = pixel * radii_and_scale.zw + vec2f(-1.0, 1.0);
    return Quad(vec4f(clip, 0.0, 1.0), vec2f(x, y), vec3f(span, radii_and_scale.xy), tint, vec4f(0.0));
}

// Match standard-art.ts and gpu-shaders.ts. Work in premultiplied
// colours within the layer, then return straight alpha for ALPHA_BLENDING.
fn band(body: vec3f, level: f32) -> vec3f {
    let t = level / 12.0;
    let color = mix(body / 1.1, body * 1.125 + 0.25, t * sqrt(t));
    return round(saturate(color) * 255.0) / 255.0;
}

fn segment_at(index: u32) -> vec4f {
    return segments[index];
}

fn distance_squared(pixel: vec2f, segment: vec4f) -> f32 {
    let offset = pixel - segment.xy;
    let delta = segment.zw;
    let t = saturate(dot(offset, delta) / max(dot(delta, delta), 0.000001));
    let diff = offset - t * delta;
    return dot(diff, diff);
}

fn tile_span(input: Quad) -> vec2u {
    return vec2u(input.shape.yz);
}

fn closest(input: Quad, span: vec2u, r: f32) -> f32 {
    let first = span.x;
    let end = first + span.y;
    var nearest = (r + 0.5) * (r + 0.5);
    // Both straight tiles and warm compute-cache hits have one segment.
    if span.y == 1u {
        return min(nearest, distance_squared(input.local, segment_at(first)));
    }
    // Issue independent reads and projections together before reducing.
    // The scalar tail stays inside this tile's span, even for one segment.
    var i = first;
    for (; i + 8u <= end; i += 8u) {
        let a = distance_squared(input.local, segment_at(i));
        let b = distance_squared(input.local, segment_at(i + 1u));
        let c = distance_squared(input.local, segment_at(i + 2u));
        let d = distance_squared(input.local, segment_at(i + 3u));
        let e = distance_squared(input.local, segment_at(i + 4u));
        let f = distance_squared(input.local, segment_at(i + 5u));
        let g = distance_squared(input.local, segment_at(i + 6u));
        let h = distance_squared(input.local, segment_at(i + 7u));
        nearest = min(nearest, min(min(min(a, b), min(c, d)), min(min(e, f), min(g, h))));
    }
    for (; i < end; i++) {
        nearest = min(nearest, distance_squared(input.local, segment_at(i)));
    }
    return nearest;
}

fn slider(input: Quad) -> vec4f {
    let r = input.shape.x;
    let d = sqrt(closest(input, tile_span(input), r));
    if d >= r + 0.5 { return vec4f(0.0); }
    let inner = r * (52.0 / 64.0);
    let inside = saturate(0.5 + inner - d);
    let edge = saturate(0.5 + r * (59.0 / 64.0) - d);
    if inside == 0.0 && edge == 1.0 {
        return vec4f(input.region.rgb, input.tint.a);
    }
    var shade = 0.0;
    if edge < 1.0 {
        for (var i = 0; i < 5; i++) {
            let mask = saturate(0.5 + r * (1.0 - f32(i) / 64.0) - d);
            shade += (1.0 - shade) * mask * (16.0 / 255.0);
        }
    }
    let outline = mix(vec4f(0.0, 0.0, 0.0, shade), vec4f(input.region.rgb, 1.0), edge);
    if inside == 0.0 {
        return vec4f(outline.rgb / max(outline.a, 0.000001), outline.a * input.tint.a);
    }
    let level = clamp(floor(13.0 * (1.0 - d / inner) + 0.5), 1.0, 12.0);
    let t = saturate(0.5 + inner * (1.0 - level / 13.0) - d);
    let body = mix(band(input.tint.rgb, level - 1.0), band(input.tint.rgb, level), t);
    if inside == 1.0 { return vec4f(body, 0.7 * input.tint.a); }
    let layer = mix(outline * (1.0 - inside), vec4f(body, 1.0), inside);
    return vec4f(layer.rgb / max(layer.a, 0.000001), layer.a * (1.0 - 0.3 * inside) * input.tint.a);
}

@fragment
fn fragment(input: Quad) -> @location(0) vec4f {
    if input.region.w < 0.0 {
        return slider(input);
    }
    if input.region.z > 0.0 {
        return sprite(input);
    }
    let nearest = clamp(input.local.x, 0.0, input.shape.x);
    let radius = length(input.local - vec2f(nearest, 0.0));
    let outside = saturate(input.shape.y + 0.5 - radius);
    let hole = saturate(input.shape.z + 0.5 - radius);
    return vec4f(input.tint.rgb, (outside - hole) * input.tint.a);
}

fn sprite(input: Quad) -> vec4f {
    // Clamp to texel centers to avoid filtering across adjacent regions.
    let size = input.region.zw;
    let texel = input.region.xy + clamp(input.local * size, vec2f(0.5), size - 0.5);
    let uv = texel / vec2f(textureDimensions(atlas, 0));
    let color = textureSampleLevel(atlas, linear_sampler, uv, 0.0);
    return vec4f(color.rgb * input.tint.rgb, color.a * input.tint.a);
}

// Canvas skinTexture(image, null) keeps the emitted RGB but uses its peak
// for coverage. Black lighting texels must not darken the host background.
@fragment
fn lighting(input: Quad) -> @location(0) vec4f {
    let color = sprite(input);
    let rgb = color.rgb * color.a;
    return vec4f(rgb, max(max(rgb.r, rgb.g), rgb.b));
}
