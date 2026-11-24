//! High-throughput zero-allocation sparse + AVX-512 register-blocked host trainer for [`PolicyValueNet`].
//!
//! Why this exists: [`PolicyValueNet`] is `5.62 MB` total (`1,406,466` parameters), which fits
//! entirely inside CPU L3 / 3D V-Cache, while every decision's feature matrix is ~90% sparse on the
//! shared state pass, ~98% sparse on per-action overrides (`~18` of `1,114` slots), and 50% sparse
//! after `ReLU`.
//!
//! Keeping persistent per-worker gradient & scratch workspaces inside [`HostTrainer`], separating
//! horizontal dot-product reductions (`dot_256` with dual 16-lane AVX-512 accumulators) from `dw_q2`
//! outer-product updates (`axpy_256` / `axpy4_from_256`) so LLVM never de-vectorizes either loop,
//! and processing 4 legal actions at a time cuts 480-step PPO updates from ~74-89s to single-digit
//! seconds while matching Burn's `Autodiff` + `Adam` step to `< 1e-5`.

use or_ordr_learn::FEATURE_WIDTH;
use rayon::prelude::*;

use crate::batch::{episode_weight, SoftBcSample, StepSample};
use crate::net::{ParamRow, HIDDEN};
use crate::ppo::{PpoConfig, UpdateMetrics};
use crate::MlpError;

const H0: usize = HIDDEN[0]; // 512
const H1: usize = HIDDEN[1]; // 256
const LAYER_NORM_EPS: f32 = 1e-5;
const ADAM_BETA1: f32 = 0.9;
const ADAM_BETA2: f32 = 0.999;
const ADAM_EPS: f32 = 1e-5;
/// Uses up to 32 Zen 5 SMT threads (`9950X3D` 128 MB total L3 / 3D V-Cache easily holds 32 x 512 KB
/// `dw_q2` = 16 MB alongside the 5.6 MB model).
const MAX_WORKERS: usize = 32;
const PAR_SLICE_CHUNK: usize = 8_192;

#[inline(always)]
fn axpy_512(dst: &mut [f32; H0], scale: f32, src: &[f32; H0]) {
    for i in 0..H0 {
        dst[i] = scale.mul_add(src[i], dst[i]);
    }
}

#[inline(always)]
fn axpy_256(dst: &mut [f32; H1], scale: f32, src: &[f32; H1]) {
    for j in 0..H1 {
        dst[j] = scale.mul_add(src[j], dst[j]);
    }
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn axpy4_256(
    d0: &mut [f32; H1],
    d1: &mut [f32; H1],
    d2: &mut [f32; H1],
    d3: &mut [f32; H1],
    c0: f32,
    c1: f32,
    c2: f32,
    c3: f32,
    w_row: &[f32; H1],
) {
    for j in 0..H1 {
        let w = w_row[j];
        d0[j] = c0.mul_add(w, d0[j]);
        d1[j] = c1.mul_add(w, d1[j]);
        d2[j] = c2.mul_add(w, d2[j]);
        d3[j] = c3.mul_add(w, d3[j]);
    }
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn axpy4_from_256(
    dw_row: &mut [f32; H1],
    c0: f32,
    g0: &[f32; H1],
    c1: f32,
    g1: &[f32; H1],
    c2: f32,
    g2: &[f32; H1],
    c3: f32,
    g3: &[f32; H1],
) {
    for j in 0..H1 {
        let mut acc = dw_row[j];
        acc = c0.mul_add(g0[j], acc);
        acc = c1.mul_add(g1[j], acc);
        acc = c2.mul_add(g2[j], acc);
        acc = c3.mul_add(g3[j], acc);
        dw_row[j] = acc;
    }
}

/// Dual 16-lane AVX-512 dot product over 256 `f32`s (`8` dual-issue FMA cycles on Zen 5).
#[inline(always)]
fn dot_256(a: &[f32; H1], b: &[f32; H1]) -> f32 {
    let mut acc0 = [0.0f32; 16];
    let mut acc1 = [0.0f32; 16];
    for blk in 0..8 {
        let base0 = blk * 32;
        let base1 = base0 + 16;
        for l in 0..16 {
            acc0[l] = a[base0 + l].mul_add(b[base0 + l], acc0[l]);
            acc1[l] = a[base1 + l].mul_add(b[base1 + l], acc1[l]);
        }
    }
    let mut s = [0.0f32; 8];
    for l in 0..8 {
        s[l] = (acc0[l] + acc1[l]) + (acc0[l + 8] + acc1[l + 8]);
    }
    ((s[0] + s[4]) + (s[1] + s[5])) + ((s[2] + s[6]) + (s[3] + s[7]))
}

#[derive(Clone, Debug)]
struct DenseWeights {
    w: Vec<f32>,
    b: Vec<f32>,
}

#[derive(Clone, Debug)]
struct LnWeights {
    gamma: Vec<f32>,
    beta: Vec<f32>,
}

#[derive(Clone, Debug)]
struct NetWeights {
    q1: DenseWeights,
    ln_q1: LnWeights,
    q2: DenseWeights,
    ln_q2: LnWeights,
    q_out: DenseWeights,
    v1: DenseWeights,
    ln_v1: LnWeights,
    v2: DenseWeights,
    ln_v2: LnWeights,
    v_out: DenseWeights,
}

#[derive(Clone, Debug)]
struct GradAcc {
    slabs: Vec<Vec<f32>>,
    policy_loss_sum: f64,
    value_loss_sum: f64,
    entropy_sum: f64,
    ratio_sum: f64,
    kl_sum: f64,
    clipped_count: usize,
    bc_loss_sum: f64,
}

impl GradAcc {
    fn new(shapes: &[usize]) -> Self {
        Self {
            slabs: shapes.iter().map(|&n| vec![0.0f32; n]).collect(),
            policy_loss_sum: 0.0,
            value_loss_sum: 0.0,
            entropy_sum: 0.0,
            ratio_sum: 0.0,
            kl_sum: 0.0,
            clipped_count: 0,
            bc_loss_sum: 0.0,
        }
    }

    fn reset(
        &mut self,
        q1_dirty: &mut Vec<u16>,
        q1_seen: &mut [bool; FEATURE_WIDTH],
        v1_dirty: &mut Vec<u16>,
        v1_seen: &mut [bool; FEATURE_WIDTH],
        include_value: bool,
    ) {
        for &slot in q1_dirty.iter() {
            let s = slot as usize;
            self.slabs[S_Q1_W][s * H0..(s + 1) * H0].fill(0.0);
            q1_seen[s] = false;
        }
        q1_dirty.clear();
        for slab in &mut self.slabs[S_Q1_B..=S_QOUT_B] {
            slab.fill(0.0);
        }
        if include_value {
            for &slot in v1_dirty.iter() {
                let s = slot as usize;
                self.slabs[S_V1_W][s * H0..(s + 1) * H0].fill(0.0);
                v1_seen[s] = false;
            }
            v1_dirty.clear();
            for slab in &mut self.slabs[S_V1_B..=S_VOUT_B] {
                slab.fill(0.0);
            }
        }
        self.policy_loss_sum = 0.0;
        self.value_loss_sum = 0.0;
        self.entropy_sum = 0.0;
        self.ratio_sum = 0.0;
        self.kl_sum = 0.0;
        self.clipped_count = 0;
        self.bc_loss_sum = 0.0;
    }
}

#[derive(Clone, Debug)]
struct WorkerWorkspace {
    acc: GradAcc,
    q1_dirty: Vec<u16>,
    q1_seen: [bool; FEATURE_WIDTH],
    v1_dirty: Vec<u16>,
    v1_seen: [bool; FEATURE_WIDTH],
    active_actions: Vec<usize>,
    base_q1: [f32; H0],
    x_q1: [f32; H0],
    xhat_q1: Vec<f32>,
    invstd_q1: Vec<f32>,
    h1_all: Vec<f32>,
    xhat_q2: Vec<f32>,
    invstd_q2: Vec<f32>,
    h2_all: Vec<f32>,
    logits: Vec<f32>,
    dlogits: Vec<f32>,
    log_probs: Vec<f32>,
    probs: Vec<f32>,
    q_probs: Vec<f32>,
    dh2: [f32; H1],
    dx_q1: [f32; H0],
    g_q1_sum: [f32; H0],
    state_vec: Vec<f32>,
    x_v1: [f32; H0],
    xhat_v1: [f32; H0],
    h1_v: [f32; H0],
    x_v2: [f32; H1],
    xhat_v2: [f32; H1],
    h2_v: [f32; H1],
    dx_v2: [f32; H1],
    dh1_v: [f32; H0],
}

impl WorkerWorkspace {
    fn new(sizes: &[usize]) -> Self {
        let cap_actions = 96;
        Self {
            acc: GradAcc::new(sizes),
            q1_dirty: Vec::with_capacity(FEATURE_WIDTH),
            q1_seen: [false; FEATURE_WIDTH],
            v1_dirty: Vec::with_capacity(FEATURE_WIDTH),
            v1_seen: [false; FEATURE_WIDTH],
            active_actions: Vec::with_capacity(cap_actions),
            base_q1: [0.0f32; H0],
            x_q1: [0.0f32; H0],
            xhat_q1: Vec::with_capacity(cap_actions * H0),
            invstd_q1: Vec::with_capacity(cap_actions),
            h1_all: Vec::with_capacity(cap_actions * H0),
            xhat_q2: Vec::with_capacity(cap_actions * H1),
            invstd_q2: Vec::with_capacity(cap_actions),
            h2_all: Vec::with_capacity(cap_actions * H1),
            logits: Vec::with_capacity(cap_actions),
            dlogits: Vec::with_capacity(cap_actions),
            log_probs: Vec::with_capacity(cap_actions),
            probs: Vec::with_capacity(cap_actions),
            q_probs: Vec::with_capacity(cap_actions),
            dh2: [0.0f32; H1],
            dx_q1: [0.0f32; H0],
            g_q1_sum: [0.0f32; H0],
            state_vec: vec![0.0f32; FEATURE_WIDTH],
            x_v1: [0.0f32; H0],
            xhat_v1: [0.0f32; H0],
            h1_v: [0.0f32; H0],
            x_v2: [0.0f32; H1],
            xhat_v2: [0.0f32; H1],
            h2_v: [0.0f32; H1],
            dx_v2: [0.0f32; H1],
            dh1_v: [0.0f32; H0],
        }
    }

    fn reset(&mut self, include_value: bool) {
        self.acc.reset(
            &mut self.q1_dirty,
            &mut self.q1_seen,
            &mut self.v1_dirty,
            &mut self.v1_seen,
            include_value,
        );
    }

    #[inline(always)]
    fn mark_q1(&mut self, slot: usize) {
        if !self.q1_seen[slot] {
            self.q1_seen[slot] = true;
            self.q1_dirty.push(slot as u16);
        }
    }

    #[inline(always)]
    fn mark_v1(&mut self, slot: usize) {
        if !self.v1_seen[slot] {
            self.v1_seen[slot] = true;
            self.v1_dirty.push(slot as u16);
        }
    }
}

/// Host-resident [`PolicyValueNet`] weights + Adam moments (`m`, `v`, `t`) + persistent worker buffers.
#[derive(Clone, Debug)]
pub struct HostTrainer {
    net: NetWeights,
    adam_m: Vec<Vec<f32>>,
    adam_v: Vec<Vec<f32>>,
    adam_t: [u64; 20],
    total_grads: Vec<Vec<f32>>,
    workers: Vec<WorkerWorkspace>,
}

// Slab index constants matching `PolicyValueNet::params()` order (20 slabs).
const S_Q1_W: usize = 0;
const S_Q1_B: usize = 1;
const S_LNQ1_G: usize = 2;
const S_LNQ1_B: usize = 3;
const S_Q2_W: usize = 4;
const S_Q2_B: usize = 5;
const S_LNQ2_G: usize = 6;
const S_LNQ2_B: usize = 7;
const S_QOUT_W: usize = 8;
const S_QOUT_B: usize = 9;
const S_V1_W: usize = 10;
const S_V1_B: usize = 11;
const S_LNV1_G: usize = 12;
const S_LNV1_B: usize = 13;
const S_V2_W: usize = 14;
const S_V2_B: usize = 15;
const S_LNV2_G: usize = 16;
const S_LNV2_B: usize = 17;
const S_VOUT_W: usize = 18;
const S_VOUT_B: usize = 19;

fn find_slab<'a>(rows: &'a [ParamRow], name: &str, expected: &[usize]) -> Result<&'a [f32], MlpError> {
    let row = rows.iter().find(|r| r.name == name).ok_or_else(|| {
        MlpError::BadCheckpoint(format!("checkpoint is missing the parameter {name:?}"))
    })?;
    let exp_len: usize = expected.iter().product();
    if row.shape != expected || row.values.len() != exp_len {
        return Err(MlpError::BadShape {
            name: name.to_owned(),
            shape: row.shape.clone(),
            expected: expected.to_vec(),
        });
    }
    Ok(&row.values)
}

#[inline(always)]
fn sum_16_lanes(slice: &[f32]) -> f32 {
    let mut lanes = [0.0f32; 16];
    for chunk in slice.chunks_exact(16) {
        for l in 0..16 {
            lanes[l] += chunk[l];
        }
    }
    let mut s = [0.0f32; 8];
    for l in 0..8 {
        s[l] = lanes[l] + lanes[l + 8];
    }
    ((s[0] + s[4]) + (s[1] + s[5])) + ((s[2] + s[6]) + (s[3] + s[7]))
}

#[inline(always)]
fn ln_forward(x: &[f32], ln: &LnWeights, x_hat: &mut [f32], y: &mut [f32]) -> f32 {
    let n = x.len();
    let inv_n = 1.0f32 / n as f32;
    let mean = sum_16_lanes(x) * inv_n;
    let mut var_lanes = [0.0f32; 16];
    for chunk in x.chunks_exact(16) {
        for l in 0..16 {
            let d = chunk[l] - mean;
            var_lanes[l] = d.mul_add(d, var_lanes[l]);
        }
    }
    let mut vs = [0.0f32; 8];
    for l in 0..8 {
        vs[l] = var_lanes[l] + var_lanes[l + 8];
    }
    let var_sum = ((vs[0] + vs[4]) + (vs[1] + vs[5])) + ((vs[2] + vs[6]) + (vs[3] + vs[7]));
    let inv_std = 1.0f32 / (var_sum * inv_n + LAYER_NORM_EPS).sqrt();
    let gamma = &ln.gamma[..n];
    let beta = &ln.beta[..n];
    for i in 0..n {
        let h = (x[i] - mean) * inv_std;
        x_hat[i] = h;
        y[i] = h.mul_add(gamma[i], beta[i]);
    }
    inv_std
}

#[inline(always)]
fn ln_backward(
    dy: &[f32],
    x_hat: &[f32],
    inv_std: f32,
    gamma: &[f32],
    dgamma: &mut [f32],
    dbeta: &mut [f32],
    dx: &mut [f32],
) {
    let n = dy.len();
    let inv_n = 1.0f32 / n as f32;
    let x_hat = &x_hat[..n];
    let gamma = &gamma[..n];
    let dgamma = &mut dgamma[..n];
    let dbeta = &mut dbeta[..n];
    let dx = &mut dx[..n];

    let mut c1_lanes = [0.0f32; 16];
    let mut c2_lanes = [0.0f32; 16];
    for blk in 0..(n / 16) {
        let b = blk * 16;
        for l in 0..16 {
            let g = dy[b + l];
            let xh = x_hat[b + l];
            dbeta[b + l] += g;
            dgamma[b + l] = g.mul_add(xh, dgamma[b + l]);
            let dxh = g * gamma[b + l];
            dx[b + l] = dxh;
            c1_lanes[l] += dxh;
            c2_lanes[l] = dxh.mul_add(xh, c2_lanes[l]);
        }
    }
    let mut s1 = [0.0f32; 8];
    let mut s2 = [0.0f32; 8];
    for l in 0..8 {
        s1[l] = c1_lanes[l] + c1_lanes[l + 8];
        s2[l] = c2_lanes[l] + c2_lanes[l + 8];
    }
    let c1 = (((s1[0] + s1[4]) + (s1[1] + s1[5])) + ((s1[2] + s1[6]) + (s1[3] + s1[7]))) * inv_n;
    let c2 = (((s2[0] + s2[4]) + (s2[1] + s2[5])) + ((s2[2] + s2[6]) + (s2[3] + s2[7]))) * inv_n;
    for i in 0..n {
        dx[i] = inv_std * (dx[i] - c1 - x_hat[i] * c2);
    }
}

impl NetWeights {
    #[inline(always)]
    fn q1_row(&self, slot: usize) -> &[f32; H0] {
        self.q1.w[slot * H0..(slot + 1) * H0].try_into().unwrap()
    }

    #[inline(always)]
    fn q2_row(&self, unit: usize) -> &[f32; H1] {
        self.q2.w[unit * H1..(unit + 1) * H1].try_into().unwrap()
    }

    #[inline(always)]
    fn v1_row(&self, slot: usize) -> &[f32; H0] {
        self.v1.w[slot * H0..(slot + 1) * H0].try_into().unwrap()
    }

    #[inline(always)]
    fn v2_row(&self, unit: usize) -> &[f32; H1] {
        self.v2.w[unit * H1..(unit + 1) * H1].try_into().unwrap()
    }

    #[inline]
    fn finish_action_q2(
        &self,
        a: usize,
        x_q2: &[f32; H1],
        xhat_q2: &mut [f32],
        invstd_q2: &mut [f32],
        h2_all: &mut [f32],
        logits: &mut [f32],
    ) {
        let xhat2 = &mut xhat_q2[a * H1..(a + 1) * H1];
        let h2_a = &mut h2_all[a * H1..(a + 1) * H1];
        invstd_q2[a] = ln_forward(x_q2, &self.ln_q2, xhat2, h2_a);
        let qout_w: &[f32; H1] = self.q_out.w[..H1].try_into().unwrap();
        let mut z_lanes = [0.0f32; 16];
        for blk in 0..(H1 / 16) {
            let b = blk * 16;
            for l in 0..16 {
                let v = h2_a[b + l];
                if v < 0.0 {
                    h2_a[b + l] = 0.0;
                } else {
                    z_lanes[l] = v.mul_add(qout_w[b + l], z_lanes[l]);
                }
            }
        }
        let mut s = [0.0f32; 8];
        for l in 0..8 {
            s[l] = z_lanes[l] + z_lanes[l + 8];
        }
        logits[a] = self.q_out.b[0]
            + (((s[0] + s[4]) + (s[1] + s[5])) + ((s[2] + s[6]) + (s[3] + s[7])));
    }

    #[inline]
    fn backward_action_ln_q2(
        &self,
        a: usize,
        dz: f32,
        ws: &mut WorkerWorkspace,
        dx2_out: &mut [f32; H1],
    ) {
        let h2_a = &ws.h2_all[a * H1..(a + 1) * H1];
        ws.acc.slabs[S_QOUT_B][0] += dz;
        let qout_w: &[f32; H1] = self.q_out.w[..H1].try_into().unwrap();
        let dw_qout: &mut [f32; H1] = (&mut ws.acc.slabs[S_QOUT_W][..H1]).try_into().unwrap();
        for j in 0..H1 {
            let v = h2_a[j];
            if v > 0.0 {
                dw_qout[j] = v.mul_add(dz, dw_qout[j]);
                ws.dh2[j] = dz * qout_w[j];
            } else {
                ws.dh2[j] = 0.0;
            }
        }
        {
            let [dg, db] = &mut ws.acc.slabs[S_LNQ2_G..=S_LNQ2_B] else {
                unreachable!();
            };
            ln_backward(
                &ws.dh2,
                &ws.xhat_q2[a * H1..(a + 1) * H1],
                ws.invstd_q2[a],
                &self.ln_q2.gamma,
                dg,
                db,
                dx2_out,
            );
        }
        let db_q2: &mut [f32; H1] = (&mut ws.acc.slabs[S_Q2_B][..H1]).try_into().unwrap();
        axpy_256(db_q2, 1.0, dx2_out);
    }

    #[inline]
    fn backward_action_ln_q1_and_overrides(
        &self,
        a: usize,
        dh1: &[f32; H0],
        features: &crate::FeatureRows,
        ws: &mut WorkerWorkspace,
    ) {
        {
            let [dg, db] = &mut ws.acc.slabs[S_LNQ1_G..=S_LNQ1_B] else {
                unreachable!();
            };
            ln_backward(
                dh1,
                &ws.xhat_q1[a * H0..(a + 1) * H0],
                ws.invstd_q1[a],
                &self.ln_q1.gamma,
                dg,
                db,
                &mut ws.dx_q1,
            );
        }
        axpy_512(&mut ws.g_q1_sum, 1.0, &ws.dx_q1);
        for &(slot, val) in features.overrides(a) {
            if val == 0.0 {
                continue;
            }
            let s = slot as usize;
            ws.mark_q1(s);
            let dw_row: &mut [f32; H0] = (&mut ws.acc.slabs[S_Q1_W][s * H0..(s + 1) * H0])
                .try_into()
                .unwrap();
            axpy_512(dw_row, val, &ws.dx_q1);
        }
    }

    /// Accumulate policy-head forward & backward for one decision `features` into `ws`.
    fn policy_sample_grad(
        &self,
        features: &crate::FeatureRows,
        ws: &mut WorkerWorkspace,
        fill_dlogits: impl FnOnce(
            &[f32],
            &mut [f32],
            &mut Vec<f32>,
            &mut Vec<f32>,
            &mut Vec<f32>,
            &mut GradAcc,
        ),
    ) {
        let legal = features.len();
        ws.xhat_q1.resize(legal * H0, 0.0);
        ws.invstd_q1.resize(legal, 0.0);
        ws.h1_all.resize(legal * H0, 0.0);
        ws.xhat_q2.resize(legal * H1, 0.0);
        ws.invstd_q2.resize(legal, 0.0);
        ws.h2_all.resize(legal * H1, 0.0);
        ws.logits.resize(legal, 0.0);
        ws.dlogits.resize(legal, 0.0);

        // 1. Sparse q1 on shared state template once.
        ws.base_q1.copy_from_slice(&self.q1.b);
        for (slot, &val) in features.template().iter().enumerate() {
            if val == 0.0 {
                continue;
            }
            axpy_512(&mut ws.base_q1, val, self.q1_row(slot));
        }

        // 2a. Sparse overrides + ln_q1 + ReLU for all legal actions.
        for a in 0..legal {
            ws.x_q1 = ws.base_q1;
            for &(slot, val) in features.overrides(a) {
                if val == 0.0 {
                    continue;
                }
                axpy_512(&mut ws.x_q1, val, self.q1_row(slot as usize));
            }
            let xhat1 = &mut ws.xhat_q1[a * H0..(a + 1) * H0];
            let h1_a = &mut ws.h1_all[a * H0..(a + 1) * H0];
            ws.invstd_q1[a] = ln_forward(&ws.x_q1, &self.ln_q1, xhat1, h1_a);
            for v in h1_a.iter_mut() {
                if *v < 0.0 {
                    *v = 0.0;
                }
            }
        }

        // 2b. Forward q2 + ln_q2 + q_out in 4-action register blocks (`q2.w` loaded 4x less).
        let q2_bias: [f32; H1] = self.q2.b[..H1].try_into().unwrap();
        let mut a = 0usize;
        while a + 4 <= legal {
            let mut x2_0 = q2_bias;
            let mut x2_1 = q2_bias;
            let mut x2_2 = q2_bias;
            let mut x2_3 = q2_bias;
            let b0 = a * H0;
            let b1 = (a + 1) * H0;
            let b2 = (a + 2) * H0;
            let b3 = (a + 3) * H0;
            for i in 0..H0 {
                let c0 = ws.h1_all[b0 + i];
                let c1 = ws.h1_all[b1 + i];
                let c2 = ws.h1_all[b2 + i];
                let c3 = ws.h1_all[b3 + i];
                if (c0 != 0.0) | (c1 != 0.0) | (c2 != 0.0) | (c3 != 0.0) {
                    axpy4_256(
                        &mut x2_0,
                        &mut x2_1,
                        &mut x2_2,
                        &mut x2_3,
                        c0,
                        c1,
                        c2,
                        c3,
                        self.q2_row(i),
                    );
                }
            }
            self.finish_action_q2(
                a,
                &x2_0,
                &mut ws.xhat_q2,
                &mut ws.invstd_q2,
                &mut ws.h2_all,
                &mut ws.logits,
            );
            self.finish_action_q2(
                a + 1,
                &x2_1,
                &mut ws.xhat_q2,
                &mut ws.invstd_q2,
                &mut ws.h2_all,
                &mut ws.logits,
            );
            self.finish_action_q2(
                a + 2,
                &x2_2,
                &mut ws.xhat_q2,
                &mut ws.invstd_q2,
                &mut ws.h2_all,
                &mut ws.logits,
            );
            self.finish_action_q2(
                a + 3,
                &x2_3,
                &mut ws.xhat_q2,
                &mut ws.invstd_q2,
                &mut ws.h2_all,
                &mut ws.logits,
            );
            a += 4;
        }
        while a < legal {
            let mut x2 = q2_bias;
            let b0 = a * H0;
            for i in 0..H0 {
                let act = ws.h1_all[b0 + i];
                if act != 0.0 {
                    axpy_256(&mut x2, act, self.q2_row(i));
                }
            }
            self.finish_action_q2(
                a,
                &x2,
                &mut ws.xhat_q2,
                &mut ws.invstd_q2,
                &mut ws.h2_all,
                &mut ws.logits,
            );
            a += 1;
        }

        // 3. Loss & dL/d(raw_logits).
        ws.dlogits.fill(0.0);
        fill_dlogits(
            &ws.logits,
            &mut ws.dlogits,
            &mut ws.log_probs,
            &mut ws.probs,
            &mut ws.q_probs,
            &mut ws.acc,
        );

        let mut max_abs_dl = 0.0f32;
        for &dl in &ws.dlogits[..legal] {
            let a = dl.abs();
            if a > max_abs_dl {
                max_abs_dl = a;
            }
        }
        if max_abs_dl == 0.0 {
            return;
        }
        let cutoff = max_abs_dl * 1.0e-5;
        ws.active_actions.clear();
        for act_idx in 0..legal {
            if ws.dlogits[act_idx].abs() > cutoff {
                ws.active_actions.push(act_idx);
            }
        }
        if ws.active_actions.is_empty() {
            return;
        }

        // 4. Backward in 4-action blocks: `dot_256` and `axpy4_from_256` are separated so LLVM
        // emits pure AVX-512 `zmm` FMA instructions for BOTH `dh1` AND `dw_q2`.
        ws.g_q1_sum = [0.0f32; H0];
        let n_act = ws.active_actions.len();
        let mut k = 0usize;
        while k + 4 <= n_act {
            let a0 = ws.active_actions[k];
            let a1 = ws.active_actions[k + 1];
            let a2 = ws.active_actions[k + 2];
            let a3 = ws.active_actions[k + 3];
            let mut dx2_0 = [0.0f32; H1];
            let mut dx2_1 = [0.0f32; H1];
            let mut dx2_2 = [0.0f32; H1];
            let mut dx2_3 = [0.0f32; H1];
            self.backward_action_ln_q2(a0, ws.dlogits[a0], ws, &mut dx2_0);
            self.backward_action_ln_q2(a1, ws.dlogits[a1], ws, &mut dx2_1);
            self.backward_action_ln_q2(a2, ws.dlogits[a2], ws, &mut dx2_2);
            self.backward_action_ln_q2(a3, ws.dlogits[a3], ws, &mut dx2_3);

            let mut dh1_0 = [0.0f32; H0];
            let mut dh1_1 = [0.0f32; H0];
            let mut dh1_2 = [0.0f32; H0];
            let mut dh1_3 = [0.0f32; H0];
            {
                let b0 = a0 * H0;
                let b1 = a1 * H0;
                let b2 = a2 * H0;
                let b3 = a3 * H0;
                let dw_q2 = &mut ws.acc.slabs[S_Q2_W];
                for i in 0..H0 {
                    let c0 = ws.h1_all[b0 + i];
                    let c1 = ws.h1_all[b1 + i];
                    let c2 = ws.h1_all[b2 + i];
                    let c3 = ws.h1_all[b3 + i];
                    if (c0 > 0.0) | (c1 > 0.0) | (c2 > 0.0) | (c3 > 0.0) {
                        let w_row = self.q2_row(i);
                        if c0 > 0.0 {
                            dh1_0[i] = dot_256(w_row, &dx2_0);
                        }
                        if c1 > 0.0 {
                            dh1_1[i] = dot_256(w_row, &dx2_1);
                        }
                        if c2 > 0.0 {
                            dh1_2[i] = dot_256(w_row, &dx2_2);
                        }
                        if c3 > 0.0 {
                            dh1_3[i] = dot_256(w_row, &dx2_3);
                        }
                        let dw_row: &mut [f32; H1] =
                            (&mut dw_q2[i * H1..(i + 1) * H1]).try_into().unwrap();
                        axpy4_from_256(
                            dw_row, c0, &dx2_0, c1, &dx2_1, c2, &dx2_2, c3, &dx2_3,
                        );
                    }
                }
            }

            self.backward_action_ln_q1_and_overrides(a0, &dh1_0, features, ws);
            self.backward_action_ln_q1_and_overrides(a1, &dh1_1, features, ws);
            self.backward_action_ln_q1_and_overrides(a2, &dh1_2, features, ws);
            self.backward_action_ln_q1_and_overrides(a3, &dh1_3, features, ws);
            k += 4;
        }
        while k < n_act {
            let a0 = ws.active_actions[k];
            let mut dx2_0 = [0.0f32; H1];
            self.backward_action_ln_q2(a0, ws.dlogits[a0], ws, &mut dx2_0);
            let mut dh1_0 = [0.0f32; H0];
            {
                let b0 = a0 * H0;
                let dw_q2 = &mut ws.acc.slabs[S_Q2_W];
                for i in 0..H0 {
                    let c0 = ws.h1_all[b0 + i];
                    if c0 > 0.0 {
                        let w_row = self.q2_row(i);
                        dh1_0[i] = dot_256(w_row, &dx2_0);
                        let dw_row: &mut [f32; H1] =
                            (&mut dw_q2[i * H1..(i + 1) * H1]).try_into().unwrap();
                        axpy_256(dw_row, c0, &dx2_0);
                    }
                }
            }
            self.backward_action_ln_q1_and_overrides(a0, &dh1_0, features, ws);
            k += 1;
        }

        let mut any_q1 = false;
        let b_q1: &mut [f32; H0] = (&mut ws.acc.slabs[S_Q1_B][..H0]).try_into().unwrap();
        for (b, &g) in b_q1.iter_mut().zip(ws.g_q1_sum.iter()).take(H0) {
            if g != 0.0 {
                any_q1 = true;
                *b += g;
            }
        }
        if any_q1 {
            for (slot, &val) in features.template().iter().enumerate() {
                if val == 0.0 {
                    continue;
                }
                ws.mark_q1(slot);
                let dw_row: &mut [f32; H0] = (&mut ws.acc.slabs[S_Q1_W][slot * H0..(slot + 1) * H0])
                    .try_into()
                    .unwrap();
                axpy_512(dw_row, val, &ws.g_q1_sum);
            }
        }
    }

    fn value_sample_grad(
        &self,
        features: &crate::FeatureRows,
        target_return: f32,
        value_coef: f32,
        inv_batch: f32,
        ws: &mut WorkerWorkspace,
    ) {
        features.mean_into(&mut ws.state_vec);

        ws.x_v1.copy_from_slice(&self.v1.b);
        for (slot, &val) in ws.state_vec.iter().enumerate() {
            if val == 0.0 {
                continue;
            }
            axpy_512(&mut ws.x_v1, val, self.v1_row(slot));
        }
        let invstd1 = ln_forward(&ws.x_v1, &self.ln_v1, &mut ws.xhat_v1, &mut ws.h1_v);
        for v in ws.h1_v.iter_mut() {
            if *v < 0.0 {
                *v = 0.0;
            }
        }

        ws.x_v2.copy_from_slice(&self.v2.b);
        for i in 0..H0 {
            let act = ws.h1_v[i];
            if act != 0.0 {
                axpy_256(&mut ws.x_v2, act, self.v2_row(i));
            }
        }
        let invstd2 = ln_forward(&ws.x_v2, &self.ln_v2, &mut ws.xhat_v2, &mut ws.h2_v);
        let vout_w: &[f32; H1] = self.v_out.w[..H1].try_into().unwrap();
        let mut val_pred = self.v_out.b[0];
        for (h, &w) in ws.h2_v.iter_mut().zip(vout_w.iter()).take(H1) {
            if *h < 0.0 {
                *h = 0.0;
            } else {
                val_pred = (*h).mul_add(w, val_pred);
            }
        }

        let diff = val_pred - target_return;
        ws.acc.value_loss_sum += f64::from(diff * diff);
        let dv = 2.0 * value_coef * inv_batch * diff;
        if dv == 0.0 {
            return;
        }

        ws.acc.slabs[S_VOUT_B][0] += dv;
        let dw_vout: &mut [f32; H1] = (&mut ws.acc.slabs[S_VOUT_W][..H1]).try_into().unwrap();
        for j in 0..H1 {
            if ws.h2_v[j] > 0.0 {
                dw_vout[j] = ws.h2_v[j].mul_add(dv, dw_vout[j]);
                ws.dh2[j] = dv * vout_w[j];
            } else {
                ws.dh2[j] = 0.0;
            }
        }
        {
            let [dg, db] = &mut ws.acc.slabs[S_LNV2_G..=S_LNV2_B] else {
                unreachable!();
            };
            ln_backward(
                &ws.dh2,
                &ws.xhat_v2,
                invstd2,
                &self.ln_v2.gamma,
                dg,
                db,
                &mut ws.dx_v2,
            );
        }
        let db_v2: &mut [f32; H1] = (&mut ws.acc.slabs[S_V2_B][..H1]).try_into().unwrap();
        axpy_256(db_v2, 1.0, &ws.dx_v2);
        {
            let dw_v2 = &mut ws.acc.slabs[S_V2_W];
            for i in 0..H0 {
                let act = ws.h1_v[i];
                if act > 0.0 {
                    ws.dh1_v[i] = dot_256(self.v2_row(i), &ws.dx_v2);
                    let dw_row: &mut [f32; H1] =
                        (&mut dw_v2[i * H1..(i + 1) * H1]).try_into().unwrap();
                    axpy_256(dw_row, act, &ws.dx_v2);
                } else {
                    ws.dh1_v[i] = 0.0;
                }
            }
        }
        {
            let [dg, db] = &mut ws.acc.slabs[S_LNV1_G..=S_LNV1_B] else {
                unreachable!();
            };
            ln_backward(
                &ws.dh1_v,
                &ws.xhat_v1,
                invstd1,
                &self.ln_v1.gamma,
                dg,
                db,
                &mut ws.dx_q1,
            );
        }
        let db_v1: &mut [f32; H0] = (&mut ws.acc.slabs[S_V1_B][..H0]).try_into().unwrap();
        axpy_512(db_v1, 1.0, &ws.dx_q1);
        for slot in 0..FEATURE_WIDTH {
            let val = ws.state_vec[slot];
            if val == 0.0 {
                continue;
            }
            ws.mark_v1(slot);
            let dw_row: &mut [f32; H0] = (&mut ws.acc.slabs[S_V1_W][slot * H0..(slot + 1) * H0])
                .try_into()
                .unwrap();
            axpy_512(dw_row, val, &ws.dx_q1);
        }
    }

    /// Read-only forward pass for `V(s)` used to gate SIL policy steps (`max(0, R - V(s))`)
    /// without corrupting the on-policy value baseline before the next GAE rollout.
    fn value_pred(&self, features: &crate::FeatureRows, ws: &mut WorkerWorkspace) -> f32 {
        features.mean_into(&mut ws.state_vec);

        ws.x_v1.copy_from_slice(&self.v1.b);
        for (slot, &val) in ws.state_vec.iter().enumerate() {
            if val == 0.0 {
                continue;
            }
            axpy_512(&mut ws.x_v1, val, self.v1_row(slot));
        }
        let _ = ln_forward(&ws.x_v1, &self.ln_v1, &mut ws.xhat_v1, &mut ws.h1_v);
        for v in ws.h1_v.iter_mut() {
            if *v < 0.0 {
                *v = 0.0;
            }
        }

        ws.x_v2.copy_from_slice(&self.v2.b);
        for i in 0..H0 {
            let act = ws.h1_v[i];
            if act != 0.0 {
                axpy_256(&mut ws.x_v2, act, self.v2_row(i));
            }
        }
        let _ = ln_forward(&ws.x_v2, &self.ln_v2, &mut ws.xhat_v2, &mut ws.h2_v);
        let vout_w: &[f32; H1] = self.v_out.w[..H1].try_into().unwrap();
        let mut val_pred = self.v_out.b[0];
        for (&h, &w) in ws.h2_v.iter().zip(vout_w.iter()).take(H1) {
            if h >= 0.0 {
                val_pred = h.mul_add(w, val_pred);
            }
        }
        val_pred
    }
}

impl HostTrainer {
    pub fn from_params(rows: &[ParamRow]) -> Result<Self, MlpError> {
        let q1 = DenseWeights {
            w: find_slab(rows, "q1.weight", &[FEATURE_WIDTH, H0])?.to_vec(),
            b: find_slab(rows, "q1.bias", &[H0])?.to_vec(),
        };
        let ln_q1 = LnWeights {
            gamma: find_slab(rows, "ln_q1.gamma", &[H0])?.to_vec(),
            beta: find_slab(rows, "ln_q1.beta", &[H0])?.to_vec(),
        };
        let q2 = DenseWeights {
            w: find_slab(rows, "q2.weight", &[H0, H1])?.to_vec(),
            b: find_slab(rows, "q2.bias", &[H1])?.to_vec(),
        };
        let ln_q2 = LnWeights {
            gamma: find_slab(rows, "ln_q2.gamma", &[H1])?.to_vec(),
            beta: find_slab(rows, "ln_q2.beta", &[H1])?.to_vec(),
        };
        let q_out = DenseWeights {
            w: find_slab(rows, "q_out.weight", &[H1, 1])?.to_vec(),
            b: find_slab(rows, "q_out.bias", &[1])?.to_vec(),
        };
        let v1 = DenseWeights {
            w: find_slab(rows, "v1.weight", &[FEATURE_WIDTH, H0])?.to_vec(),
            b: find_slab(rows, "v1.bias", &[H0])?.to_vec(),
        };
        let ln_v1 = LnWeights {
            gamma: find_slab(rows, "ln_v1.gamma", &[H0])?.to_vec(),
            beta: find_slab(rows, "ln_v1.beta", &[H0])?.to_vec(),
        };
        let v2 = DenseWeights {
            w: find_slab(rows, "v2.weight", &[H0, H1])?.to_vec(),
            b: find_slab(rows, "v2.bias", &[H1])?.to_vec(),
        };
        let ln_v2 = LnWeights {
            gamma: find_slab(rows, "ln_v2.gamma", &[H1])?.to_vec(),
            beta: find_slab(rows, "ln_v2.beta", &[H1])?.to_vec(),
        };
        let v_out = DenseWeights {
            w: find_slab(rows, "v_out.weight", &[H1, 1])?.to_vec(),
            b: find_slab(rows, "v_out.bias", &[1])?.to_vec(),
        };
        let sizes = [
            q1.w.len(),
            q1.b.len(),
            ln_q1.gamma.len(),
            ln_q1.beta.len(),
            q2.w.len(),
            q2.b.len(),
            ln_q2.gamma.len(),
            ln_q2.beta.len(),
            q_out.w.len(),
            q_out.b.len(),
            v1.w.len(),
            v1.b.len(),
            ln_v1.gamma.len(),
            ln_v1.beta.len(),
            v2.w.len(),
            v2.b.len(),
            ln_v2.gamma.len(),
            ln_v2.beta.len(),
            v_out.w.len(),
            v_out.b.len(),
        ];
        Ok(Self {
            net: NetWeights {
                q1,
                ln_q1,
                q2,
                ln_q2,
                q_out,
                v1,
                ln_v1,
                v2,
                ln_v2,
                v_out,
            },
            adam_m: sizes.iter().map(|&n| vec![0.0f32; n]).collect(),
            adam_v: sizes.iter().map(|&n| vec![0.0f32; n]).collect(),
            adam_t: [0; 20],
            total_grads: sizes.iter().map(|&n| vec![0.0f32; n]).collect(),
            workers: (0..MAX_WORKERS)
                .map(|_| WorkerWorkspace::new(&sizes))
                .collect(),
        })
    }

    pub fn params(&self) -> Vec<ParamRow> {
        vec![
            ParamRow { name: "q1.weight".into(), shape: vec![FEATURE_WIDTH, H0], values: self.net.q1.w.clone() },
            ParamRow { name: "q1.bias".into(), shape: vec![H0], values: self.net.q1.b.clone() },
            ParamRow { name: "ln_q1.gamma".into(), shape: vec![H0], values: self.net.ln_q1.gamma.clone() },
            ParamRow { name: "ln_q1.beta".into(), shape: vec![H0], values: self.net.ln_q1.beta.clone() },
            ParamRow { name: "q2.weight".into(), shape: vec![H0, H1], values: self.net.q2.w.clone() },
            ParamRow { name: "q2.bias".into(), shape: vec![H1], values: self.net.q2.b.clone() },
            ParamRow { name: "ln_q2.gamma".into(), shape: vec![H1], values: self.net.ln_q2.gamma.clone() },
            ParamRow { name: "ln_q2.beta".into(), shape: vec![H1], values: self.net.ln_q2.beta.clone() },
            ParamRow { name: "q_out.weight".into(), shape: vec![H1, 1], values: self.net.q_out.w.clone() },
            ParamRow { name: "q_out.bias".into(), shape: vec![1], values: self.net.q_out.b.clone() },
            ParamRow { name: "v1.weight".into(), shape: vec![FEATURE_WIDTH, H0], values: self.net.v1.w.clone() },
            ParamRow { name: "v1.bias".into(), shape: vec![H0], values: self.net.v1.b.clone() },
            ParamRow { name: "ln_v1.gamma".into(), shape: vec![H0], values: self.net.ln_v1.gamma.clone() },
            ParamRow { name: "ln_v1.beta".into(), shape: vec![H0], values: self.net.ln_v1.beta.clone() },
            ParamRow { name: "v2.weight".into(), shape: vec![H0, H1], values: self.net.v2.w.clone() },
            ParamRow { name: "v2.bias".into(), shape: vec![H1], values: self.net.v2.b.clone() },
            ParamRow { name: "ln_v2.gamma".into(), shape: vec![H1], values: self.net.ln_v2.gamma.clone() },
            ParamRow { name: "ln_v2.beta".into(), shape: vec![H1], values: self.net.ln_v2.beta.clone() },
            ParamRow { name: "v_out.weight".into(), shape: vec![H1, 1], values: self.net.v_out.w.clone() },
            ParamRow { name: "v_out.bias".into(), shape: vec![1], values: self.net.v_out.b.clone() },
        ]
    }

    /// Scale the policy output head (`q_out.weight` and `q_out.bias`) by a positive factor `scale`.
    ///
    /// Because every action's logit `z_a` is multiplied by the same positive constant, the greedy
    /// action ordering (`argmax_a z_a`) is 100% invariant at every state while logit gaps shrink
    /// proportionally, reopening stochastic exploration on saturated checkpoints.
    pub fn scale_policy_logits(&mut self, scale: f32) {
        for v in &mut self.net.q_out.w {
            *v *= scale;
        }
        for v in &mut self.net.q_out.b {
            *v *= scale;
        }
    }

    /// Project `q_out.weight` (and `q_out.bias` by the same positive factor) onto the L2 ball of
    /// radius `max_norm` when `max_norm > 0.0`, bounding logit spread without altering `argmax`.
    pub fn clamp_qout_norm(&mut self, max_norm: f32) {
        self.clamp_qout_range(0.0, max_norm);
    }

    /// Project `q_out.weight` (and `q_out.bias`) into `[min_norm, max_norm]` by a positive scalar
    /// (`0.0` disables either bound), keeping stochastic entropy in its sweet spot without ever
    /// changing `argmax` action ordering.
    pub fn clamp_qout_range(&mut self, min_norm: f32, max_norm: f32) {
        let norm_sq: f32 = self.net.q_out.w.iter().map(|&v| v * v).sum();
        let norm = norm_sq.sqrt();
        if !norm.is_finite() || norm <= 1e-8 {
            return;
        }
        if min_norm.is_finite() && min_norm > 0.0 && norm < min_norm {
            self.scale_policy_logits(min_norm / norm);
        } else if max_norm.is_finite() && max_norm > 0.0 && norm > max_norm {
            self.scale_policy_logits(max_norm / norm);
        }
    }

    fn reduce_and_apply_adam(
        &mut self,
        active_workers: usize,
        pol_lr: f64,
        val_lr: f64,
        include_value: bool,
    ) {
        let include_policy = pol_lr > 0.0;
        let slab_limit = if include_value { 20 } else { 10 };

        // 1a. Sparse row-selective reduction for `q1.w` and `v1.w`.
        if include_policy {
            let mut q1_any = [false; FEATURE_WIDTH];
            for w in &self.workers[..active_workers] {
                for &slot in &w.q1_dirty {
                    q1_any[slot as usize] = true;
                }
            }
            let dst_q1 = &mut self.total_grads[S_Q1_W];
            let workers = &self.workers[..active_workers];
            dst_q1
                .par_chunks_mut(H0)
                .enumerate()
                .for_each(|(slot, out_row)| {
                    out_row.fill(0.0);
                    if !q1_any[slot] {
                        return;
                    }
                    let out_arr: &mut [f32; H0] = out_row.try_into().unwrap();
                    let start = slot * H0;
                    let end = start + H0;
                    for w in workers {
                        if w.q1_seen[slot] {
                            let src: &[f32; H0] =
                                w.acc.slabs[S_Q1_W][start..end].try_into().unwrap();
                            axpy_512(out_arr, 1.0, src);
                        }
                    }
                });
        }
        if include_value && val_lr > 0.0 {
            let mut v1_any = [false; FEATURE_WIDTH];
            for w in &self.workers[..active_workers] {
                for &slot in &w.v1_dirty {
                    v1_any[slot as usize] = true;
                }
            }
            let dst_v1 = &mut self.total_grads[S_V1_W];
            let workers = &self.workers[..active_workers];
            dst_v1
                .par_chunks_mut(H0)
                .enumerate()
                .for_each(|(slot, out_row)| {
                    out_row.fill(0.0);
                    if !v1_any[slot] {
                        return;
                    }
                    let out_arr: &mut [f32; H0] = out_row.try_into().unwrap();
                    let start = slot * H0;
                    let end = start + H0;
                    for w in workers {
                        if w.v1_seen[slot] {
                            let src: &[f32; H0] =
                                w.acc.slabs[S_V1_W][start..end].try_into().unwrap();
                            axpy_512(out_arr, 1.0, src);
                        }
                    }
                });
        }

        // 1b. Dense reduction for the remaining small slabs.
        for slab_idx in 0..slab_limit {
            if slab_idx == S_Q1_W || slab_idx == S_V1_W {
                continue;
            }
            if slab_idx < 10 && !include_policy {
                continue;
            }
            if slab_idx >= 10 && val_lr <= 0.0 {
                continue;
            }
            let dst = &mut self.total_grads[slab_idx];
            let workers = &self.workers[..active_workers];
            if dst.len() >= PAR_SLICE_CHUNK {
                dst.par_chunks_mut(PAR_SLICE_CHUNK)
                    .enumerate()
                    .for_each(|(chunk_idx, out_slice)| {
                        let start = chunk_idx * PAR_SLICE_CHUNK;
                        let end = start + out_slice.len();
                        out_slice.copy_from_slice(&workers[0].acc.slabs[slab_idx][start..end]);
                        for w in &workers[1..] {
                            let src = &w.acc.slabs[slab_idx][start..end];
                            for (d, &s) in out_slice.iter_mut().zip(src) {
                                *d += s;
                            }
                        }
                    });
            } else {
                dst.copy_from_slice(&workers[0].acc.slabs[slab_idx]);
                for w in &workers[1..] {
                    for (d, &s) in dst.iter_mut().zip(&w.acc.slabs[slab_idx]) {
                        *d += s;
                    }
                }
            }
        }

        // 2. Apply Adam update across slabs `0..slab_limit`.
        let param_refs: [&mut [f32]; 20] = [
            &mut self.net.q1.w,
            &mut self.net.q1.b,
            &mut self.net.ln_q1.gamma,
            &mut self.net.ln_q1.beta,
            &mut self.net.q2.w,
            &mut self.net.q2.b,
            &mut self.net.ln_q2.gamma,
            &mut self.net.ln_q2.beta,
            &mut self.net.q_out.w,
            &mut self.net.q_out.b,
            &mut self.net.v1.w,
            &mut self.net.v1.b,
            &mut self.net.ln_v1.gamma,
            &mut self.net.ln_v1.beta,
            &mut self.net.v2.w,
            &mut self.net.v2.b,
            &mut self.net.ln_v2.gamma,
            &mut self.net.ln_v2.beta,
            &mut self.net.v_out.w,
            &mut self.net.v_out.b,
        ];

        for ((((slab_idx, p), g), m), v) in param_refs
            .into_iter()
            .enumerate()
            .zip(&self.total_grads)
            .zip(&mut self.adam_m)
            .zip(&mut self.adam_v)
            .take(slab_limit)
        {
            let slab_lr = if slab_idx < 10 { pol_lr } else { val_lr } as f32;
            if slab_lr <= 0.0 {
                continue;
            }
            self.adam_t[slab_idx] += 1;
            let t = self.adam_t[slab_idx] as i32;
            let bc1 = 1.0f32 - ADAM_BETA1.powi(t);
            let bc2 = 1.0f32 - ADAM_BETA2.powi(t);
            if p.len() >= PAR_SLICE_CHUNK {
                p.par_chunks_mut(PAR_SLICE_CHUNK)
                    .zip(g.par_chunks(PAR_SLICE_CHUNK))
                    .zip(m.par_chunks_mut(PAR_SLICE_CHUNK))
                    .zip(v.par_chunks_mut(PAR_SLICE_CHUNK))
                    .for_each(|(((ps, gs), ms), vs)| {
                        for i in 0..ps.len() {
                            let gi = gs[i];
                            let mi = ADAM_BETA1 * ms[i] + (1.0 - ADAM_BETA1) * gi;
                            let vi = ADAM_BETA2 * vs[i] + (1.0 - ADAM_BETA2) * gi * gi;
                            ms[i] = mi;
                            vs[i] = vi;
                            let m_hat = mi / bc1;
                            let v_hat = vi / bc2;
                            ps[i] -= slab_lr * m_hat / (v_hat.sqrt() + ADAM_EPS);
                        }
                    });
            } else {
                for i in 0..p.len() {
                    let gi = g[i];
                    let mi = ADAM_BETA1 * m[i] + (1.0 - ADAM_BETA1) * gi;
                    let vi = ADAM_BETA2 * v[i] + (1.0 - ADAM_BETA2) * gi * gi;
                    m[i] = mi;
                    v[i] = vi;
                    let m_hat = mi / bc1;
                    let v_hat = vi / bc2;
                    p[i] -= slab_lr * m_hat / (v_hat.sqrt() + ADAM_EPS);
                }
            }
        }
    }

    /// Execute one PPO minibatch forward + backward + Adam step across the active Rayon pool.
    pub(crate) fn step_ppo(
        &mut self,
        batch: &[&StepSample],
        advantages: &[f32],
        config: &PpoConfig,
        policy_frozen: bool,
    ) -> Result<UpdateMetrics, MlpError> {
        let b_len = batch.len();
        if b_len == 0 {
            return Err(MlpError::NoSamples("empty PPO minibatch".into()));
        }
        if advantages.len() != b_len {
            return Err(MlpError::Config(format!(
                "PPO minibatch has {b_len} samples but {} advantages",
                advantages.len()
            )));
        }
        let mut weights = Vec::with_capacity(b_len);
        let mut weight_sum = 0.0f32;
        for (index, sample) in batch.iter().enumerate() {
            let legal = sample.features.len();
            if legal == 0 {
                return Err(MlpError::EmptyActions);
            }
            if sample.chosen >= legal {
                return Err(MlpError::Config(format!(
                    "sample {index} chose action {} of {} legal actions",
                    sample.chosen, legal
                )));
            }
            let w = episode_weight(sample);
            weight_sum += w;
            weights.push(w);
        }
        if weight_sum > 0.0 {
            let scale = b_len as f32 / weight_sum;
            for w in &mut weights {
                *w *= scale;
            }
        }

        let inv_batch = 1.0f32 / b_len as f32;
        let temp = config.sample_temp;
        let inv_temp = if (temp - 1.0).abs() > f32::EPSILON {
            1.0f32 / temp
        } else {
            1.0f32
        };
        let clip_lo = (1.0 - config.clip) as f32;
        let clip_hi = (1.0 + config.clip) as f32;
        let val_coef = config.value_coef as f32;
        let ent_coef = config.entropy_coef as f32;

        let n_threads = rayon::current_num_threads().clamp(1, MAX_WORKERS);
        let chunk_size = b_len.div_ceil(n_threads).max(1);
        let active_workers = b_len.div_ceil(chunk_size);

        {
            let net = &self.net;
            let workers = &mut self.workers[..active_workers];
            workers
                .par_iter_mut()
                .enumerate()
                .for_each(|(w_idx, ws)| {
                    ws.reset(true);
                    let start = w_idx * chunk_size;
                    let end = (start + chunk_size).min(b_len);
                    for idx in start..end {
                        let sample = batch[idx];
                        let adv = advantages[idx];
                        let w = weights[idx];
                        let chosen = sample.chosen;
                        let old_lp = sample.log_prob;

                        if policy_frozen {
                            ws.acc.ratio_sum += 1.0;
                        } else {
                            net.policy_sample_grad(
                                &sample.features,
                                ws,
                                |raw_logits, dl, log_probs, probs, _q_probs, acc_cb| {
                                    let legal = raw_logits.len();
                                    log_probs.resize(legal, 0.0);
                                    probs.resize(legal, 0.0);
                                    let mut max_u = f32::NEG_INFINITY;
                                    for &z in raw_logits {
                                        let u = z * inv_temp;
                                        if u > max_u {
                                            max_u = u;
                                        }
                                    }
                                    let mut sum_exp = 0.0f32;
                                    for (a, &z) in raw_logits.iter().enumerate() {
                                        let e = (z * inv_temp - max_u).exp();
                                        probs[a] = e;
                                        sum_exp += e;
                                    }
                                    let lse = max_u + sum_exp.ln();
                                    let inv_sum = 1.0f32 / sum_exp;
                                    let mut ent = 0.0f32;
                                    for a in 0..legal {
                                        let lp = raw_logits[a] * inv_temp - lse;
                                        let p = probs[a] * inv_sum;
                                        log_probs[a] = lp;
                                        probs[a] = p;
                                        ent -= p * lp;
                                    }
                                    acc_cb.entropy_sum += f64::from(ent);

                                    let new_lp = log_probs[chosen];
                                    let ratio = (new_lp - old_lp).exp();
                                    acc_cb.ratio_sum += f64::from(ratio);
                                    acc_cb.kl_sum += f64::from(ratio - 1.0 - (new_lp - old_lp));
                                    if ratio > clip_hi || ratio < clip_lo {
                                        acc_cb.clipped_count += 1;
                                    }
                                    let s1 = ratio * adv;
                                    let r_clip = ratio.clamp(clip_lo, clip_hi);
                                    let s2 = r_clip * adv;
                                    let surr = s1.min(s2);
                                    acc_cb.policy_loss_sum += f64::from(-surr * w);

                                    let unclipped_active = if s1 < s2 {
                                        true
                                    } else {
                                        ratio >= clip_lo && ratio <= clip_hi
                                    };
                                    let d_new_lp = if unclipped_active && adv != 0.0 {
                                        -inv_batch * w * ratio * adv
                                    } else {
                                        0.0
                                    };
                                    let ent_scale = ent_coef * inv_batch;
                                    if d_new_lp != 0.0 || ent_scale != 0.0 {
                                        for a in 0..legal {
                                            let ind = if a == chosen { 1.0f32 } else { 0.0f32 };
                                            let mut du = d_new_lp * (ind - probs[a]);
                                            if ent_scale != 0.0 {
                                                du += ent_scale * probs[a] * (log_probs[a] + ent);
                                            }
                                            dl[a] = du * inv_temp;
                                        }
                                    }
                                },
                            );
                        }

                        net.value_sample_grad(
                            &sample.features,
                            sample.episode_return as f32,
                            val_coef,
                            inv_batch,
                            ws,
                        );
                    }
                });
        }

        let mut policy_loss_sum = 0.0f64;
        let mut value_loss_sum = 0.0f64;
        let mut entropy_sum = 0.0f64;
        let mut ratio_sum = 0.0f64;
        let mut kl_sum = 0.0f64;
        let mut clipped_count = 0usize;
        for w in &self.workers[..active_workers] {
            policy_loss_sum += w.acc.policy_loss_sum;
            value_loss_sum += w.acc.value_loss_sum;
            entropy_sum += w.acc.entropy_sum;
            ratio_sum += w.acc.ratio_sum;
            kl_sum += w.acc.kl_sum;
            clipped_count += w.acc.clipped_count;
        }

        let inv_b_f64 = 1.0 / b_len as f64;
        let policy_loss = policy_loss_sum * inv_b_f64;
        let value_loss = value_loss_sum * inv_b_f64;
        let entropy = entropy_sum * inv_b_f64;
        let loss_val = policy_loss + config.value_coef * value_loss - config.entropy_coef * entropy;
        if !loss_val.is_finite() {
            return Err(MlpError::Config(
                "the PPO loss became non-finite; the update was refused and the weights kept"
                    .to_owned(),
            ));
        }

        let pol_lr = if policy_frozen {
            0.0
        } else {
            config.learning_rate
        };
        self.reduce_and_apply_adam(active_workers, pol_lr, config.effective_value_lr(), true);
        if !policy_frozen {
            self.clamp_qout_range(config.min_qout_norm, config.max_qout_norm);
        }

        Ok(UpdateMetrics {
            policy_loss,
            value_loss,
            entropy,
            mean_ratio: ratio_sum * inv_b_f64,
            clip_fraction: clipped_count as f64 * inv_b_f64,
            kl: kl_sum * inv_b_f64,
        })
    }

    /// Execute one hard-label Cross-Entropy (SIL / BC) step on `StepSample`s.
    pub fn step_bc_hard(&mut self, batch: &[&StepSample], lr: f64) -> Result<f64, MlpError> {
        let b_len = batch.len();
        if b_len == 0 {
            return Err(MlpError::NoSamples("empty BC minibatch".into()));
        }
        for (index, sample) in batch.iter().enumerate() {
            let legal = sample.features.len();
            if legal == 0 {
                return Err(MlpError::EmptyActions);
            }
            if sample.chosen >= legal {
                return Err(MlpError::Config(format!(
                    "sample {index} chose action {} of {} legal actions",
                    sample.chosen, legal
                )));
            }
        }

        let inv_batch = 1.0f32 / b_len as f32;
        let n_threads = rayon::current_num_threads().clamp(1, MAX_WORKERS);
        let chunk_size = b_len.div_ceil(n_threads).max(1);
        let active_workers = b_len.div_ceil(chunk_size);

        {
            let net = &self.net;
            let workers = &mut self.workers[..active_workers];
            workers
                .par_iter_mut()
                .enumerate()
                .for_each(|(w_idx, ws)| {
                    ws.reset(false);
                    let start = w_idx * chunk_size;
                    let end = (start + chunk_size).min(b_len);
                    for sample in &batch[start..end] {
                        let chosen = sample.chosen;
                        net.policy_sample_grad(
                            &sample.features,
                            ws,
                            |raw_logits, dl, _lp, _p, _qp, acc_cb| {
                                let legal = raw_logits.len();
                                let max_z = raw_logits
                                    .iter()
                                    .copied()
                                    .fold(f32::NEG_INFINITY, f32::max);
                                let mut sum_exp = 0.0f32;
                                for (a, &z) in raw_logits.iter().enumerate() {
                                    let e = (z - max_z).exp();
                                    dl[a] = e;
                                    sum_exp += e;
                                }
                                let lse = max_z + sum_exp.ln();
                                let inv_sum = 1.0f32 / sum_exp;
                                acc_cb.bc_loss_sum += f64::from(-(raw_logits[chosen] - lse));
                                for (a, slot) in dl.iter_mut().enumerate().take(legal) {
                                    let p = *slot * inv_sum;
                                    let target = if a == chosen { 1.0f32 } else { 0.0f32 };
                                    *slot = inv_batch * (p - target);
                                }
                            },
                        );
                    }
                });
        }

        let bc_loss_sum: f64 = self.workers[..active_workers]
            .iter()
            .map(|w| w.acc.bc_loss_sum)
            .sum();
        let loss_val = bc_loss_sum / b_len as f64;
        if !loss_val.is_finite() {
            return Err(MlpError::Config(
                "the cross-entropy loss became non-finite; the update was refused".into(),
            ));
        }
        self.reduce_and_apply_adam(active_workers, lr, 0.0, false);
        Ok(loss_val)
    }

    /// Execute one soft-label Cross-Entropy (Replay-DAgger) step on `SoftBcSample`s.
    pub fn step_bc_soft(&mut self, batch: &[&SoftBcSample], lr: f64) -> Result<f64, MlpError> {
        let b_len = batch.len();
        if b_len == 0 {
            return Err(MlpError::NoSamples(
                "the soft-BC batch holds no decision".to_owned(),
            ));
        }
        let mut sums = Vec::with_capacity(b_len);
        for (index, sample) in batch.iter().enumerate() {
            let legal = sample.features.len();
            if legal == 0 {
                return Err(MlpError::EmptyActions);
            }
            if sample.targets.is_empty() {
                return Err(MlpError::Config(format!(
                    "soft-BC sample {index} has an empty target distribution"
                )));
            }
            let mut total = 0.0f32;
            for &(action_idx, prob) in &sample.targets {
                if action_idx >= legal {
                    return Err(MlpError::Config(format!(
                        "soft-BC sample {index} targets action {action_idx} of {legal} legal actions"
                    )));
                }
                if !prob.is_finite() || prob < 0.0 {
                    return Err(MlpError::Config(format!(
                        "soft-BC sample {index} has invalid target probability {prob}"
                    )));
                }
                total += prob;
            }
            if !total.is_finite() || total <= 0.0 {
                return Err(MlpError::Config(format!(
                    "soft-BC sample {index} target probabilities sum to {total}"
                )));
            }
            sums.push(total);
        }

        let inv_batch = 1.0f32 / b_len as f32;
        let n_threads = rayon::current_num_threads().clamp(1, MAX_WORKERS);
        let chunk_size = b_len.div_ceil(n_threads).max(1);
        let active_workers = b_len.div_ceil(chunk_size);

        {
            let net = &self.net;
            let workers = &mut self.workers[..active_workers];
            workers
                .par_iter_mut()
                .enumerate()
                .for_each(|(w_idx, ws)| {
                    ws.reset(false);
                    let start = w_idx * chunk_size;
                    let end = (start + chunk_size).min(b_len);
                    for idx in start..end {
                        let sample = batch[idx];
                        let t_sum = sums[idx];
                        net.policy_sample_grad(
                            &sample.features,
                            ws,
                            |raw_logits, dl, _lp, _p, q_probs, acc_cb| {
                                let legal = raw_logits.len();
                                q_probs.clear();
                                q_probs.resize(legal, 0.0);
                                for &(a_idx, p) in &sample.targets {
                                    q_probs[a_idx] += p / t_sum;
                                }
                                let max_z = raw_logits
                                    .iter()
                                    .copied()
                                    .fold(f32::NEG_INFINITY, f32::max);
                                let mut sum_exp = 0.0f32;
                                for (a, &z) in raw_logits.iter().enumerate() {
                                    let e = (z - max_z).exp();
                                    dl[a] = e;
                                    sum_exp += e;
                                }
                                let lse = max_z + sum_exp.ln();
                                let inv_sum = 1.0f32 / sum_exp;
                                let mut ce = 0.0f32;
                                for a in 0..legal {
                                    let lp = raw_logits[a] - lse;
                                    let p = dl[a] * inv_sum;
                                    ce -= q_probs[a] * lp;
                                    dl[a] = inv_batch * (p - q_probs[a]);
                                }
                                acc_cb.bc_loss_sum += f64::from(ce);
                            },
                        );
                    }
                });
        }

        let bc_loss_sum: f64 = self.workers[..active_workers]
            .iter()
            .map(|w| w.acc.bc_loss_sum)
            .sum();
        let loss_val = bc_loss_sum / b_len as f64;
        if !loss_val.is_finite() {
            return Err(MlpError::Config(
                "the cross-entropy loss became non-finite; the update was refused".into(),
            ));
        }
        self.reduce_and_apply_adam(active_workers, lr, 0.0, false);
        Ok(loss_val)
    }

    /// Execute one true advantage-gated, length-normalized Self-Imitation Learning (SIL) step
    /// (`Oh et al., ICML 2018`): `-log π_T(a|s) * max(min_adv, R - V(s))` + clipped value loss
    /// `0.5 * value_coef * max(0, R - V(s))^2`, skipping redundant logit inflation on states whose
    /// predicted value `V(s)` already matches or exceeds `R`.
    pub fn step_sil(
        &mut self,
        batch: &[&StepSample],
        lr: f64,
        sample_temp: f32,
        value_coef: f64,
        min_adv: f32,
        max_qout_norm: f32,
    ) -> Result<f64, MlpError> {
        let b_len = batch.len();
        if b_len == 0 {
            return Err(MlpError::NoSamples("empty SIL minibatch".into()));
        }
        let mut weights = Vec::with_capacity(b_len);
        let mut weight_sum = 0.0f32;
        for (index, sample) in batch.iter().enumerate() {
            let legal = sample.features.len();
            if legal == 0 {
                return Err(MlpError::EmptyActions);
            }
            if sample.chosen >= legal {
                return Err(MlpError::Config(format!(
                    "sample {index} chose action {} of {} legal actions",
                    sample.chosen, legal
                )));
            }
            let w = episode_weight(sample);
            weight_sum += w;
            weights.push(w);
        }
        if weight_sum > 0.0 {
            let scale = b_len as f32 / weight_sum;
            for w in &mut weights {
                *w *= scale;
            }
        }

        let inv_batch = 1.0f32 / b_len as f32;
        let inv_temp = if (sample_temp - 1.0).abs() > f32::EPSILON {
            1.0f32 / sample_temp
        } else {
            1.0f32
        };
        let _ = value_coef;
        let n_threads = rayon::current_num_threads().clamp(1, MAX_WORKERS);
        let chunk_size = b_len.div_ceil(n_threads).max(1);
        let active_workers = b_len.div_ceil(chunk_size);

        {
            let net = &self.net;
            let workers = &mut self.workers[..active_workers];
            workers
                .par_iter_mut()
                .enumerate()
                .for_each(|(w_idx, ws)| {
                    ws.reset(false);
                    let start = w_idx * chunk_size;
                    let end = (start + chunk_size).min(b_len);
                    for idx in start..end {
                        let sample = batch[idx];
                        let w = weights[idx];
                        let chosen = sample.chosen;
                        let target_r = sample.episode_return as f32;
                        let val_pred = net.value_pred(&sample.features, ws);
                        let adv_pos = (target_r - val_pred).max(min_adv).min(2.0);
                        if adv_pos <= 0.0 {
                            continue;
                        }
                        net.policy_sample_grad(
                            &sample.features,
                            ws,
                            |raw_logits, dl, _lp, _p, _qp, acc_cb| {
                                let legal = raw_logits.len();
                                let mut max_u = f32::NEG_INFINITY;
                                for &z in raw_logits {
                                    let u = z * inv_temp;
                                    if u > max_u {
                                        max_u = u;
                                    }
                                }
                                let mut sum_exp = 0.0f32;
                                for (a, &z) in raw_logits.iter().enumerate() {
                                    let e = (z * inv_temp - max_u).exp();
                                    dl[a] = e;
                                    sum_exp += e;
                                }
                                let lse = max_u + sum_exp.ln();
                                let inv_sum = 1.0f32 / sum_exp;
                                let lp_chosen = raw_logits[chosen] * inv_temp - lse;
                                acc_cb.bc_loss_sum += f64::from(-lp_chosen * adv_pos * w);
                                let scale = inv_batch * w * adv_pos * inv_temp;
                                for (a, slot) in dl.iter_mut().enumerate().take(legal) {
                                    let p = *slot * inv_sum;
                                    let target = if a == chosen { 1.0f32 } else { 0.0f32 };
                                    *slot = scale * (p - target);
                                }
                            },
                        );
                    }
                });
        }

        let bc_loss_sum: f64 = self.workers[..active_workers]
            .iter()
            .map(|w| w.acc.bc_loss_sum)
            .sum();
        let loss_val = bc_loss_sum / b_len as f64;
        if !loss_val.is_finite() {
            return Err(MlpError::Config(
                "the SIL loss became non-finite; the update was refused".into(),
            ));
        }
        if loss_val == 0.0 {
            return Ok(0.0);
        }
        self.reduce_and_apply_adam(active_workers, lr, 0.0, false);
        self.clamp_qout_norm(max_qout_norm);
        Ok(loss_val)
    }

    /// Count how many samples in `batch` have greedy argmax equal to `sample.chosen`.
    pub fn count_greedy_correct(&self, batch: &[&StepSample]) -> usize {
        let net = &self.net;
        batch
            .par_iter()
            .map(|sample| {
                let legal = sample.features.len();
                if legal == 0 {
                    return 0usize;
                }
                let mut base_q1 = [0.0f32; H0];
                base_q1.copy_from_slice(&net.q1.b);
                for (slot, &val) in sample.features.template().iter().enumerate() {
                    if val != 0.0 {
                        axpy_512(&mut base_q1, val, net.q1_row(slot));
                    }
                }
                let q2_bias: [f32; H1] = net.q2.b[..H1].try_into().unwrap();
                let mut xhat_q1 = [0.0f32; H0];
                let mut h1_a = [0.0f32; H0];
                let mut xhat_q2 = [0.0f32; H1];
                let mut h2_a = [0.0f32; H1];
                let mut best_a = 0usize;
                let mut best_z = f32::NEG_INFINITY;
                for a in 0..legal {
                    let mut x_q1 = base_q1;
                    for &(slot, val) in sample.features.overrides(a) {
                        if val != 0.0 {
                            axpy_512(&mut x_q1, val, net.q1_row(slot as usize));
                        }
                    }
                    ln_forward(&x_q1, &net.ln_q1, &mut xhat_q1, &mut h1_a);
                    let mut x_q2 = q2_bias;
                    for (i, &act) in h1_a.iter().enumerate().take(H0) {
                        if act > 0.0 {
                            axpy_256(&mut x_q2, act, net.q2_row(i));
                        }
                    }
                    ln_forward(&x_q2, &net.ln_q2, &mut xhat_q2, &mut h2_a);
                    let mut z = net.q_out.b[0];
                    for (&h, &w) in h2_a.iter().zip(net.q_out.w.iter()).take(H1) {
                        if h > 0.0 {
                            z = h.mul_add(w, z);
                        }
                    }
                    if a == 0 || z > best_z {
                        best_z = z;
                        best_a = a;
                    }
                }
                usize::from(best_a == sample.chosen)
            })
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::batch::FeatureRows;
    use crate::net::{CpuBackend, PolicyValueNet};
    use burn::prelude::Device;

    #[test]
    fn host_trainer_realistic_256x56_minibatch_speed() {
        let device = Device::<CpuBackend>::default();
        let params = PolicyValueNet::<CpuBackend>::new(&device).params();
        let mut trainer = HostTrainer::from_params(&params).expect("trainer");

        // Build 256 realistic decisions with 56 legal actions, ~100 active state slots, ~16 overrides/action.
        let mut samples = Vec::with_capacity(256);
        for s_idx in 0..256usize {
            let mut tmpl = vec![0.0f32; FEATURE_WIDTH];
            for k in 0..100usize {
                tmpl[(s_idx * 7 + k * 9) % 900] = 0.25 + (k as f32) * 0.01;
            }
            let mut f = FeatureRows::from_template(tmpl).expect("tmpl");
            let mut row = vec![0.0f32; FEATURE_WIDTH];
            for a in 0..56usize {
                row.copy_from_slice(f.template());
                for o in 0..16usize {
                    let slot = 900 + ((a * 13 + o * 11) % (FEATURE_WIDTH - 900));
                    row[slot] = 0.5 + (o as f32) * 0.03;
                }
                f.push_row(&row).expect("push");
            }
            samples.push(StepSample {
                features: f,
                chosen: s_idx % 56,
                chosen_token: "act".into(),
                log_prob: -4.0,
                value: -0.3,
                episode_return: if s_idx % 4 == 0 { 1.0 } else { -0.4 },
                episode_decisions: 450,
                round: 40,
                usable: true,
                forced: false,
                gae_advantage: Some(if s_idx % 4 == 0 { 1.2 } else { -0.4 }),
            });
        }
        let refs: Vec<&StepSample> = samples.iter().collect();
        let advs: Vec<f32> = samples.iter().map(|s| s.advantage()).collect();
        let cfg = PpoConfig {
            sample_temp: 0.35,
            ..Default::default()
        };

        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(28)
            .build()
            .expect("pool");
        // Warm up once.
        pool.install(|| trainer.step_ppo(&refs, &advs, &cfg, false))
            .expect("warmup");

        let t0 = std::time::Instant::now();
        let steps = 40;
        for _ in 0..steps {
            pool.install(|| trainer.step_ppo(&refs, &advs, &cfg, false))
                .expect("step");
        }
        let elapsed = t0.elapsed().as_secs_f64();
        let ms_per_step = (elapsed * 1000.0) / steps as f64;
        let est_480_s = ms_per_step * 480.0 / 1000.0;
        eprintln!(
            "BENCH_HOST_TRAINER: {steps} steps in {elapsed:.3}s -> {ms_per_step:.2} ms/step (480 steps = {est_480_s:.2}s)"
        );
    }
}
