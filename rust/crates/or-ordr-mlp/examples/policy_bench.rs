//! What the flat CPU policy saved, measured on one decision of the shape a late round has.
//!
//! `cargo run --release -p or-ordr-mlp --example policy_bench`
//!
//! Two paths over the same data: the one this lane used to take (one `Vec<f32>` per legal action,
//! a `[1, actions, W]` Burn tensor for the rows, another for the state, and the host copy back), and
//! the one it takes now (one shared `CpuPolicy`, one `PolicyScratch`, one compressed `FeatureRows`).
//! The numbers printed are per decision; the run log's own `rollout_s` is the end-to-end version of
//! the same saving, with the simulator's `feature_vector` cost still in it.

use std::time::Instant;

use burn::backend::NdArray;
use burn::prelude::*;
use or_ordr_learn::FEATURE_WIDTH;
use or_ordr_mlp::{CpuPolicy, FeatureRows, PolicyScratch, PolicyValueNet};

const ACTIONS: usize = 60;
const OVERRIDES: usize = 40;
const ITERATIONS: usize = 300;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let policy = CpuPolicy::fresh()?;
    let device = Device::<NdArray>::default();
    let net = PolicyValueNet::<NdArray>::from_params(&policy.params(), &device)?;

    // A template with the state block filled (the ten scalars plus twenty army slots) and sixty
    // actions that each override forty of their own slots: measured on a checkpoint's late rounds,
    // this is the shape of a real decision.
    let mut template = vec![0.0f32; FEATURE_WIDTH];
    for (slot, val) in template[..10].iter_mut().enumerate() {
        *val = 0.5 + slot as f32 * 0.25;
    }
    for (offset, val) in template[30..50].iter_mut().enumerate() {
        *val = (30 + offset) as f32 * 0.01;
    }
    template[1016..1024].fill(0.25);
    let mut features = FeatureRows::from_template(template.clone())?;
    for action in 0..ACTIONS {
        let mut row = template.clone();
        for k in 0..OVERRIDES {
            let slot = 60 + (action % 20) * OVERRIDES + k;
            row[slot] = 0.01 * (k as f32 + 1.0);
        }
        features.push_row(&row)?;
    }
    let uncompressed = ACTIONS * FEATURE_WIDTH * std::mem::size_of::<f32>();
    println!(
        "decision: {ACTIONS} actions, {OVERRIDES} override slots each, template {} B; \
         compressed holds {} B ({:.1}x less than the {uncompressed} B of {ACTIONS} rows)",
        template.len() * std::mem::size_of::<f32>(),
        features.heap_bytes(),
        uncompressed as f64 / features.heap_bytes() as f64
    );

    let started = Instant::now();
    let mut burned_logits = Vec::new();
    for _ in 0..ITERATIONS {
        let mut rows: Vec<Vec<f32>> = Vec::with_capacity(ACTIONS);
        for action in 0..ACTIONS {
            let mut row = vec![0.0f32; FEATURE_WIDTH];
            features.row_into(action, &mut row);
            rows.push(row);
        }
        let mut flat = Vec::with_capacity(ACTIONS * FEATURE_WIDTH);
        for row in &rows {
            flat.extend_from_slice(row);
        }
        let tensor: Tensor<NdArray, 3> = Tensor::from_data(
            TensorData::new(flat, [1, ACTIONS, FEATURE_WIDTH]),
            &device,
        );
        burned_logits = net
            .logits(tensor)
            .reshape([ACTIONS])
            .into_data()
            .convert::<f32>()
            .to_vec::<f32>()
            .unwrap_or_default();
        let mean: Vec<f32> = (0..FEATURE_WIDTH)
            .map(|slot| rows.iter().map(|row| row[slot]).sum::<f32>() / ACTIONS as f32)
            .collect();
        let state: Tensor<NdArray, 2> =
            Tensor::from_data(TensorData::new(mean, [1, FEATURE_WIDTH]), &device);
        let _ = net.value(state).into_data().convert::<f32>();
    }
    let burned = started.elapsed().as_secs_f64();

    let mut scratch = PolicyScratch::new();
    let started = Instant::now();
    let mut flat_logits = Vec::new();
    for _ in 0..ITERATIONS {
        policy.logits_into(&features, &mut scratch)?;
        flat_logits.clear();
        flat_logits.extend_from_slice(&scratch.logits);
        let _ = policy.value(&features, &mut scratch)?;
    }
    let flat = started.elapsed().as_secs_f64();

    let mut worst = 0.0f32;
    for (burned, flat) in burned_logits.iter().zip(flat_logits.iter()) {
        worst = worst.max((burned - flat).abs());
    }
    println!(
        "burn tensor path: {:.3} ms/decision",
        burned * 1000.0 / ITERATIONS as f64
    );
    println!(
        "flat cpu policy : {:.3} ms/decision ({:.2}x faster), worst logit difference {worst:.2e}",
        flat * 1000.0 / ITERATIONS as f64,
        burned / flat
    );
    Ok(())
}
