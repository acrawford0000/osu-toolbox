// A 16-byte job has packed pixel origin, first segment, count and slot.
// One invocation owns four consecutive pixels. No two jobs write the same slot.
@group(0) @binding(3) var<storage, read> jobs: array<vec4u>;
@group(0) @binding(4) var<storage, read_write> output_indices: array<u32>;
@group(1) @binding(0) var<storage, read> indices: array<u32>;

@compute @workgroup_size(8, 8)
fn cache_tiles(@builtin(global_invocation_id) id: vec3u) {
    let job = jobs[id.z];
    let origin = vec2u(job.x & 65535u, job.x >> 16u);
    let pixel = vec2f(origin + vec2u(4u * id.x, id.y)) + 0.5;
    var best = vec4f(1e30);
    var chosen = vec4u(0u);
    for (var i = 0u; i < job.z; i++) {
        let s = segment_at(job.y + i);
        let distances = vec4f(distance_squared(pixel, s),
            distance_squared(pixel + vec2f(1.,0.), s),
            distance_squared(pixel + vec2f(2.,0.), s),
            distance_squared(pixel + vec2f(3.,0.), s));
        chosen = select(chosen, vec4u(i), distances < best);
        best = min(best, distances);
    }
    output_indices[job.w * 256u + id.y * 8u + id.x] =
        chosen.x | (chosen.y << 8u) | (chosen.z << 16u) | (chosen.w << 24u);
}

fn tile_span(input: Quad) -> vec2u {
    let span = uncached_span(input);
    if span.y <= 256u { return span; }
    let slot = span.y - 257u;
    let pos = vec2u(input.position.xy) % 32u;
    let word = indices[slot * 256u + pos.y * 8u + pos.x / 4u];
    let offset = (word >> (8u * (pos.x % 4u))) & 255u;
    return vec2u(span.x + offset, 1u);
}
