//! Legacy counter geometry. Share the exact sprite boxes and transparent
//! padding between the Slint overlay and the streamed GPU pass.
use super::skin::{CounterPlacement, Skin, Sprite};

#[derive(Clone)]
struct Glyph<T> {
    art: T,
    w: f32,
    h: f32,
}

#[derive(Clone)]
pub(super) struct Font<T> {
    glyphs: Vec<Glyph<T>>,
    overlap: f32,
    placement: [CounterPlacement; 3],
}

impl<T> Font<T> {
    pub(super) fn load(
        skin: &Skin,
        combo: bool,
        mut store: impl FnMut(&Sprite) -> Option<T>,
    ) -> Option<Self> {
        let mut sprites = Vec::with_capacity(12);
        let mut budget = 8usize << 20;
        let prefix = if combo {
            skin.combo_prefix.as_deref().unwrap_or("score")
        } else {
            &skin.score_prefix
        };
        let suffixes: &[&str] = if combo { &["x"] } else { &["dot", "percent"] };
        for suffix in ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"]
            .into_iter()
            .chain(suffixes.iter().copied())
        {
            let sprite = skin.images.get(&format!("{prefix}-{suffix}"))?;
            budget = budget.checked_sub(sprite.rgba.len())?;
            sprites.push(sprite);
        }
        let mut glyphs = Vec::with_capacity(sprites.len());
        for sprite in sprites {
            let d = f32::from(sprite.density.max(1));
            glyphs.push(Glyph {
                art: store(sprite)?,
                w: sprite.width as f32 / d,
                h: sprite.height as f32 / d,
            });
        }
        Some(Self {
            glyphs,
            overlap: if combo {
                skin.combo_overlap
            } else {
                skin.score_overlap
            },
            placement: skin.counters,
        })
    }

    // Return the left edge so the estimate sign can sit before the score.
    pub(super) fn layout(
        &self,
        text: &str,
        kind: usize,
        mut draw: impl FnMut(&T, [f32; 4]),
    ) -> Option<f32> {
        let combo = kind == 2;
        let CounterPlacement {
            offset: [dx, dy],
            scale: [sx, sy],
        } = *self.placement.get(kind)?;
        let mut run = [(0usize, 0_f32); 24];
        let (mut count, mut width, mut height) = (0usize, 0_f32, 0_f32);
        for c in text.chars() {
            let i = match c {
                '0'..='9' => c as usize - '0' as usize,
                '.' | '×' => 10,
                '%' => 11,
                _ => return None,
            };
            let g = self.glyphs.get(i)?;
            let cell = if i < 10 && !combo {
                self.glyphs[5].w
            } else {
                g.w
            };
            let entry = run.get_mut(count)?;
            *entry = (i, cell);
            width += (cell - self.overlap).max(1.);
            height = height.max(g.h);
            count += 1;
        }
        let last = run.get(count.checked_sub(1)?)?.1;
        width += last - (last - self.overlap).max(1.);
        let left = if combo {
            dx
        } else {
            dx - sx * (width + if kind == 0 { 10. } else { 17. })
        };
        let top = if combo {
            dy - height * sy
        } else if kind == 1 {
            dy + 9. * sy
        } else {
            dy
        };
        let mut x = left;
        for &(i, cell) in &run[..count] {
            let g = &self.glyphs[i];
            draw(
                &g.art,
                [
                    x + (cell - g.w) * sx * 0.5,
                    top + (height - g.h) * sy,
                    g.w * sx,
                    g.h * sy,
                ],
            );
            x += (cell - self.overlap).max(1.) * sx;
        }
        Some(left)
    }
}

pub(super) type SlintFont = Font<slint::Image>;
impl SlintFont {
    pub(super) fn model(&self, text: &str, kind: usize) -> Option<slint::ModelRc<super::HudGlyph>> {
        let mut glyphs = Vec::with_capacity(text.len());
        self.layout(text, kind, |art, [left, top, w, h]| {
            glyphs.push(super::HudGlyph {
                art: art.clone(),
                left,
                top,
                w,
                h,
            })
        })?;
        Some(slint::ModelRc::new(slint::VecModel::from(glyphs)))
    }
}
