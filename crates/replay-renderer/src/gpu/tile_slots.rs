//! Bound the WebGPU tile cache and the work spent filling it after a seek.
//! Misses, full buckets and exhausted job budgets keep their complete segment span.
use super::{Instance, TILE};

const SLOTS: usize = 4096;
pub(super) const JOBS: usize = 128;
pub(super) const BYTES: u64 = (SLOTS as u64) * 1024;
const _: () = assert!(TILE == 32 && SLOTS.is_power_of_two());

// Four little-endian u32 fields, matching a WGSL vec4u in storage.
type Job = [[u8; 4]; 4];
const _: () = assert!(size_of::<Job>() == 16);

pub(super) struct Slots {
    pending: Vec<Job>,
    tags: Vec<[u32; 3]>,
    busy: Vec<bool>,
}

impl Slots {
    pub(super) fn new() -> Self {
        Self {
            pending: Vec::with_capacity(JOBS),
            tags: vec![[0; 3]; SLOTS],
            busy: vec![false; SLOTS],
        }
    }

    pub(super) fn invalidate(&mut self) {
        self.tags.fill([0; 3]);
    }

    // Rewrite only this frame's copies, never the immutable geometry templates.
    // Append-only segment ranges stay valid until Tracks::reset invalidates all tags.
    pub(super) fn assign(&mut self, instances: &mut [Instance]) -> &[Job] {
        self.busy.fill(false);
        self.pending.clear();
        for quad in instances {
            let [a, b, lo, hi] = quad[10];
            let count = u32::from(u16::from_le_bytes([lo, hi]));
            if a != 0 || b != 0 || count < 6 {
                continue;
            }
            let first = f32::from_le_bytes(quad[5]) as u32;
            // Geometry can be inset within a cell. Compute and fragment
            // addresses always use the same full 32x32 grid.
            let x = f32::from_le_bytes(quad[0]) as u32 & !(TILE - 1);
            let y = f32::from_le_bytes(quad[1]) as u32 & !(TILE - 1);
            let origin = x | (y << 16);
            let tag = [origin, first, count];
            let hash = first.wrapping_mul(0x9e37_79b9) ^ origin.wrapping_mul(0x85eb_ca6b);
            // Prefer a hit, otherwise reserve an unused slot in this bucket.
            // A previously emitted quad must never have its entry overwritten.
            let base = ((hash >> (32 - SLOTS.trailing_zeros())) as usize) & !7;
            let mut free = None;
            for slot in base..base + 8 {
                if self.tags[slot] == tag {
                    free = Some(slot);
                    break;
                }
                if free.is_none() && !self.busy[slot] {
                    free = Some(slot);
                }
            }
            let Some(slot) = free else { continue };
            if self.tags[slot] != tag {
                if self.pending.len() == JOBS {
                    continue;
                }
                self.pending
                    .push([origin, first, count, slot as u32].map(u32::to_le_bytes));
                self.tags[slot] = tag;
            }
            self.busy[slot] = true;
            // Counts 1..=256 denote ordinary tiles. Higher values encode a slot.
            let [lo, hi] = (257 + slot as u16).to_le_bytes();
            quad[10] = [0, 0, lo, hi];
        }
        &self.pending
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tile(first: u16, count: u16) -> Instance {
        let mut quad = [[0; 4]; 11];
        quad[5] = f32::from(first).to_le_bytes();
        let [lo, hi] = count.to_le_bytes();
        quad[10] = [0, 0, lo, hi];
        quad
    }

    #[test]
    fn clipped_quads_keep_compute_origin_aligned() {
        let mut slots = Slots::new();
        let mut a = tile(72, 12);
        a[0] = 63_f32.to_le_bytes();
        a[1] = 71_f32.to_le_bytes();
        let mut b = a;
        b[0] = 32_f32.to_le_bytes();
        b[1] = 64_f32.to_le_bytes();
        let mut frame = [a, b];
        let jobs = slots.assign(&mut frame);
        assert_eq!(jobs.len(), 1);
        assert_eq!(u32::from_le_bytes(jobs[0][0]), 32 | (64 << 16));
        assert_eq!(frame[0][10], frame[1][10]);
    }

    #[test]
    fn hits_preserve_live_opacity_and_reset_forces_rebuild() {
        assert_eq!(BYTES, 4 << 20);
        let mut slots = Slots::new();
        let mut frame = [tile(24, 256); 2];
        let jobs = slots.assign(&mut frame);
        assert_eq!(jobs.len(), 1);
        assert_eq!(u32::from_le_bytes(jobs[0][2]), 256);
        assert_eq!(frame[0], frame[1]);
        let mut faded = tile(24, 256);
        faded[8][3] = 90;
        let mut second = [faded];
        assert!(slots.assign(&mut second).is_empty());
        assert_eq!(second[0][8][3], 90);
        assert_eq!(frame[0][10], second[0][10]);
        slots.invalidate();
        assert_eq!(slots.assign(&mut [faded]).len(), 1);
    }

    #[test]
    fn collisions_and_excess_jobs_retain_original_spans() {
        let mut slots = Slots::new();
        // Same origin and start, but different lengths, all in one bucket.
        let mut frame: Vec<_> = (6..=14).map(|n| tile(0, n)).collect();
        let jobs = slots.assign(&mut frame);
        let mut ids: Vec<_> = jobs.iter().map(|j| j[3]).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 8);
        assert_eq!(frame[8], tile(0, 14));
        let mut many: Vec<_> = (0..200).map(|n| tile(n, 10)).collect();
        let original = many.clone();
        slots.invalidate();
        assert_eq!(slots.assign(&mut many).len(), JOBS);
        assert_eq!(&many[JOBS..], &original[JOBS..]);
        let mut next = original;
        assert_eq!(slots.assign(&mut next).len(), 200 - JOBS);
        assert_eq!(many[..JOBS], next[..JOBS]);
        let mut sprite = tile(0, 100);
        sprite[10][0] = 1;
        let mut other = [sprite, tile(24, 1), tile(0, 0)];
        let before = other;
        assert!(slots.assign(&mut other).is_empty());
        assert_eq!(other, before);
    }
}
