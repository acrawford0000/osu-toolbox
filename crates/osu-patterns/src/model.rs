//! Inference for the static numeric trees exported by tooling/patterns/train.py.
//! The trained acceptance threshold is folded into each label's intercept.
use serde::Deserialize;
use std::sync::LazyLock;

#[derive(Deserialize)]
struct Weights {
    standard: Ensemble,
    mania: Ensemble,
}
#[derive(Deserialize)]
struct Ensemble {
    width: usize,
    labels: Vec<Label>,
}
#[derive(Deserialize)]
struct Label {
    tag: String,
    intercept: f64,
    trees: Vec<Vec<Node>>,
}
#[derive(Deserialize)]
struct Node(usize, f64, usize, usize);

static WEIGHTS: LazyLock<Option<Weights>> =
    LazyLock::new(|| serde_json::from_slice(include_bytes!("native.model")).ok());

fn leaf(tree: &[Node], features: &[f32]) -> Option<f64> {
    let mut index = 0;
    for _ in 0..tree.len() {
        let &Node(field, value, left, right) = tree.get(index)?;
        if left == 0 && right == 0 {
            return Some(value);
        }
        index = if f64::from(*features.get(field)?) <= value {
            left
        } else {
            right
        };
    }
    None
}

pub(super) fn estimate(mania: bool, features: &[f32]) -> Option<Vec<String>> {
    let weights = WEIGHTS.as_ref()?;
    let classifier = if mania {
        &weights.mania
    } else {
        &weights.standard
    };
    if classifier.width != features.len() {
        return None;
    }
    let mut labels = Vec::new();
    for label in &classifier.labels {
        let mut margin = label.intercept;
        for tree in &label.trees {
            margin += leaf(tree, features)?;
        }
        if margin >= 0. {
            labels.push(label.tag.clone())
        }
    }
    Some(labels)
}
