// Custom RTX 3080 Ti WGSL Sparse Compute Engine for PolicyValueNet (1114 -> 512 -> 256 -> 1).
//
// Zero dynamic allocation: operates exclusively on pre-allocated arena storage buffers with
// 256-thread workgroups, on-chip shared-memory LayerNorm/ReLU activations, 4-action register
// blocking on q2, dead-softmax-tail pruning (|dl| <= 1e-5 * max_abs_dl), and deterministic
// 64-stripe gradient reduction + fused Adam + q_out norm projection.

const H0: u32 = 512u;
const H1: u32 = 256u;
const LN_EPS: f32 = 1.0e-5;
const MAX_LEGAL: u32 = 1024u;

// Policy parameter offsets (total = 704,001 f32s).
const Q1_W_OFF: u32 = 0u;          // [1114, 512] = 570,368
const Q1_B_OFF: u32 = 570368u;     // [512]
const LNQ1_G_OFF: u32 = 570880u;   // [512]
const LNQ1_B_OFF: u32 = 571392u;   // [512]
const Q2_W_OFF: u32 = 571904u;     // [512, 256] = 131,072
const Q2_B_OFF: u32 = 702976u;     // [256]
const LNQ2_G_OFF: u32 = 703232u;   // [256]
const LNQ2_B_OFF: u32 = 703488u;   // [256]
const QOUT_W_OFF: u32 = 703744u;   // [256]
const QOUT_B_OFF: u32 = 704000u;   // [1]
const POLICY_PARAMS: u32 = 704001u;

// Value parameter offsets (total = 704,001 f32s, overall = 1,408,002 f32s).
const V1_W_OFF: u32 = 704001u;
const V1_B_OFF: u32 = 1274369u;
const LNV1_G_OFF: u32 = 1274881u;
const LNV1_B_OFF: u32 = 1275393u;
const V2_W_OFF: u32 = 1275905u;
const V2_B_OFF: u32 = 1406977u;
const LNV2_G_OFF: u32 = 1407233u;
const LNV2_B_OFF: u32 = 1407489u;
const VOUT_W_OFF: u32 = 1407745u;
const VOUT_B_OFF: u32 = 1408001u;
const TOTAL_PARAMS: u32 = 1408002u;

const MODE_PPO: u32 = 0u;
const MODE_BC_HARD: u32 = 1u;
const MODE_BC_SOFT: u32 = 2u;
const MODE_SIL: u32 = 3u;

struct EngineUniforms {
    mode: u32,
    batch_len: u32,
    step_offset: u32,
    n_stripes: u32,

    inv_batch: f32,
    inv_temp: f32,
    clip_lo: f32,
    clip_hi: f32,

    value_coef: f32,
    entropy_coef: f32,
    min_adv: f32,
    lr: f32,

    bc1_pol: f32,
    bc2_pol: f32,
    bc1_val: f32,
    bc2_val: f32,

    param_limit: u32,
    metrics_slot: u32,
    min_qout_norm: f32,
    max_qout_norm: f32,

    val_lr: f32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
}

@group(0) @binding(0) var<uniform> cfg: EngineUniforms;
@group(0) @binding(1) var<storage, read_write> params: array<f32>;
@group(0) @binding(2) var<storage, read_write> grad_partials: array<f32>;
@group(0) @binding(3) var<storage, read> sample_meta: array<u32>;
@group(0) @binding(4) var<storage, read> state_csr: array<vec2<u32>>;
@group(0) @binding(5) var<storage, read> act_spans: array<vec2<u32>>;
@group(0) @binding(6) var<storage, read> ov_csr: array<vec2<u32>>;
@group(0) @binding(7) var<storage, read> step_inputs: array<vec4<u32>>;
@group(0) @binding(8) var<storage, read_write> metrics_buf: array<f32>;

// Separate bind group for Adam moments (only bound in adam_main / zero_main).
@group(1) @binding(0) var<storage, read_write> adam_m: array<f32>;
@group(1) @binding(1) var<storage, read_write> adam_v: array<f32>;

// On-chip workgroup shared memory (~26.5 KB < 32 KB universal Vulkan guarantee).
var<workgroup> sh_base_q1: array<f32, 512>;
var<workgroup> sh_h1_4: array<f32, 2048>;
var<workgroup> sh_g_q1_sum: array<f32, 512>;
var<workgroup> sh_dx2_4: array<f32, 1024>;
var<workgroup> sh_red: array<f32, 256>;
var<workgroup> sh_red2: array<f32, 256>;
var<workgroup> sh_logits: array<f32, 1024>;
var<workgroup> sh_dlogits: array<f32, 1024>;
var<workgroup> sh_dz_u: array<f32, 1024>;
var<workgroup> sh_active_idx: array<u32, 1024>;

var<workgroup> wg_meta: array<u32, 12>;
var<workgroup> wg_step: vec4<u32>;
var<workgroup> wg_active_count: u32;
var<workgroup> wg_skip_sample: u32;
var<workgroup> wg_sil_adv: f32;
var<workgroup> wg_d_new_lp: f32;
var<workgroup> wg_ent: f32;

fn reduce_sum_256(val: f32, tid: u32) -> f32 {
    sh_red[tid] = val;
    workgroupBarrier();
    if (tid < 128u) { sh_red[tid] = sh_red[tid] + sh_red[tid + 128u]; }
    workgroupBarrier();
    if (tid < 64u) { sh_red[tid] = sh_red[tid] + sh_red[tid + 64u]; }
    workgroupBarrier();
    if (tid < 32u) { sh_red[tid] = sh_red[tid] + sh_red[tid + 32u]; }
    workgroupBarrier();
    if (tid < 16u) { sh_red[tid] = sh_red[tid] + sh_red[tid + 16u]; }
    workgroupBarrier();
    if (tid < 8u) { sh_red[tid] = sh_red[tid] + sh_red[tid + 8u]; }
    workgroupBarrier();
    if (tid < 4u) { sh_red[tid] = sh_red[tid] + sh_red[tid + 4u]; }
    workgroupBarrier();
    if (tid < 2u) { sh_red[tid] = sh_red[tid] + sh_red[tid + 2u]; }
    workgroupBarrier();
    let res = sh_red[0] + sh_red[1];
    workgroupBarrier();
    return res;
}

fn reduce_sum2_256(v1: f32, v2: f32, tid: u32) -> vec2<f32> {
    sh_red[tid] = v1;
    sh_red2[tid] = v2;
    workgroupBarrier();
    if (tid < 128u) {
        sh_red[tid] = sh_red[tid] + sh_red[tid + 128u];
        sh_red2[tid] = sh_red2[tid] + sh_red2[tid + 128u];
    }
    workgroupBarrier();
    if (tid < 64u) {
        sh_red[tid] = sh_red[tid] + sh_red[tid + 64u];
        sh_red2[tid] = sh_red2[tid] + sh_red2[tid + 64u];
    }
    workgroupBarrier();
    if (tid < 32u) {
        sh_red[tid] = sh_red[tid] + sh_red[tid + 32u];
        sh_red2[tid] = sh_red2[tid] + sh_red2[tid + 32u];
    }
    workgroupBarrier();
    if (tid < 16u) {
        sh_red[tid] = sh_red[tid] + sh_red[tid + 16u];
        sh_red2[tid] = sh_red2[tid] + sh_red2[tid + 16u];
    }
    workgroupBarrier();
    if (tid < 8u) {
        sh_red[tid] = sh_red[tid] + sh_red[tid + 8u];
        sh_red2[tid] = sh_red2[tid] + sh_red2[tid + 8u];
    }
    workgroupBarrier();
    if (tid < 4u) {
        sh_red[tid] = sh_red[tid] + sh_red[tid + 4u];
        sh_red2[tid] = sh_red2[tid] + sh_red2[tid + 4u];
    }
    workgroupBarrier();
    if (tid < 2u) {
        sh_red[tid] = sh_red[tid] + sh_red[tid + 2u];
        sh_red2[tid] = sh_red2[tid] + sh_red2[tid + 2u];
    }
    workgroupBarrier();
    let res = vec2<f32>(sh_red[0] + sh_red[1], sh_red2[0] + sh_red2[1]);
    workgroupBarrier();
    return res;
}

fn reduce_max_256(val: f32, tid: u32) -> f32 {
    sh_red[tid] = val;
    workgroupBarrier();
    if (tid < 128u) { sh_red[tid] = max(sh_red[tid], sh_red[tid + 128u]); }
    workgroupBarrier();
    if (tid < 64u) { sh_red[tid] = max(sh_red[tid], sh_red[tid + 64u]); }
    workgroupBarrier();
    if (tid < 32u) { sh_red[tid] = max(sh_red[tid], sh_red[tid + 32u]); }
    workgroupBarrier();
    if (tid < 16u) { sh_red[tid] = max(sh_red[tid], sh_red[tid + 16u]); }
    workgroupBarrier();
    if (tid < 8u) { sh_red[tid] = max(sh_red[tid], sh_red[tid + 8u]); }
    workgroupBarrier();
    if (tid < 4u) { sh_red[tid] = max(sh_red[tid], sh_red[tid + 4u]); }
    workgroupBarrier();
    if (tid < 2u) { sh_red[tid] = max(sh_red[tid], sh_red[tid + 2u]); }
    workgroupBarrier();
    let res = max(sh_red[0], sh_red[1]);
    workgroupBarrier();
    return res;
}

@compute @workgroup_size(256, 1, 1)
fn step_main(
    @builtin(workgroup_id) wg_id: vec3<u32>,
    @builtin(local_invocation_index) tid: u32,
) {
    let stripe = wg_id.x;
    let grad_base = stripe * TOTAL_PARAMS;

    var m_pol_loss: f32 = 0.0;
    var m_val_loss: f32 = 0.0;
    var m_entropy: f32 = 0.0;
    var m_ratio: f32 = 0.0;
    var m_kl: f32 = 0.0;
    var m_clipped: f32 = 0.0;
    var m_bc_loss: f32 = 0.0;
    var m_count: f32 = 0.0;

    var s_pos: u32 = stripe;
    loop {
        if (s_pos >= cfg.batch_len) {
            break;
        }
        if (tid == 0u) {
            wg_step = step_inputs[cfg.step_offset + s_pos];
        }
        workgroupBarrier();
        let sample_idx = wg_step.x;
        let adv_in = bitcast<f32>(wg_step.y);
        let weight_in = bitcast<f32>(wg_step.z);

        if (tid < 12u) {
            wg_meta[tid] = sample_meta[sample_idx * 12u + tid];
        }
        if (tid == 0u) {
            m_count = m_count + 1.0;
            if (cfg.mode == MODE_PPO && cfg.lr <= 0.0) {
                wg_skip_sample = 1u;
                m_ratio = m_ratio + 1.0;
            } else {
                wg_skip_sample = 0u;
            }
            wg_sil_adv = 0.0;
        }
        let legal = workgroupUniformLoad(&wg_meta[5]);
        let u_count = workgroupUniformLoad(&wg_meta[9]);
        let tmpl_start = wg_meta[0];
        let tmpl_len = wg_meta[1];
        let state_start = wg_meta[2];
        let state_len = wg_meta[3];
        let act_start = wg_meta[4];
        let u_map_start = act_start + u_count;
        let chosen = wg_meta[6];
        let old_lp = bitcast<f32>(wg_meta[7]);
        let target_ret = bitcast<f32>(wg_meta[8]);
        let soft_start = wg_meta[10];
        let soft_len = wg_meta[11];

        // In MODE_SIL, evaluate V(s) read-only first and skip policy pass when R - V(s) <= min_adv <= 0.
        if (cfg.mode == MODE_SIL) {
            var xv0 = params[V1_B_OFF + tid];
            var xv1 = params[V1_B_OFF + tid + 256u];
            for (var k = 0u; k < state_len; k = k + 1u) {
                let kv = state_csr[state_start + k];
                let slot = kv.x;
                let val = bitcast<f32>(kv.y);
                xv0 = fma(val, params[V1_W_OFF + slot * 512u + tid], xv0);
                xv1 = fma(val, params[V1_W_OFF + slot * 512u + tid + 256u], xv1);
            }
            let mv1 = reduce_sum_256(xv0 + xv1, tid) * (1.0 / 512.0);
            let dv1_0 = xv0 - mv1;
            let dv1_1 = xv1 - mv1;
            let vv1 = reduce_sum_256(dv1_0 * dv1_0 + dv1_1 * dv1_1, tid);
            let istd_v1 = inverseSqrt(vv1 * (1.0 / 512.0) + LN_EPS);
            sh_base_q1[tid] = max(0.0, fma(dv1_0 * istd_v1, params[LNV1_G_OFF + tid], params[LNV1_B_OFF + tid]));
            sh_base_q1[tid + 256u] = max(0.0, fma(dv1_1 * istd_v1, params[LNV1_G_OFF + tid + 256u], params[LNV1_B_OFF + tid + 256u]));
            workgroupBarrier();

            var xv2 = params[V2_B_OFF + tid];
            for (var i = 0u; i < 512u; i = i + 1u) {
                let act = sh_base_q1[i];
                if (act > 0.0) {
                    xv2 = fma(act, params[V2_W_OFF + i * 256u + tid], xv2);
                }
            }
            let mv2 = reduce_sum_256(xv2, tid) * (1.0 / 256.0);
            let dv2 = xv2 - mv2;
            let vv2 = reduce_sum_256(dv2 * dv2, tid);
            let istd_v2 = inverseSqrt(vv2 * (1.0 / 256.0) + LN_EPS);
            let hv2 = max(0.0, fma(dv2 * istd_v2, params[LNV2_G_OFF + tid], params[LNV2_B_OFF + tid]));
            let v_dot = reduce_sum_256(hv2 * params[VOUT_W_OFF + tid], tid);
            if (tid == 0u) {
                let val_pred = params[VOUT_B_OFF] + v_dot;
                let adv_pos = min(max(target_ret - val_pred, cfg.min_adv), 2.0);
                wg_sil_adv = adv_pos;
                if (adv_pos <= 0.0) {
                    wg_skip_sample = 1u;
                }
            }
        }

        if (workgroupUniformLoad(&wg_skip_sample) == 0u) {
            // 1. Policy shared state template pass: base_q1 = q1.b + tmpl * q1.w
            var bq0 = params[Q1_B_OFF + tid];
            var bq1 = params[Q1_B_OFF + tid + 256u];
            for (var k = 0u; k < tmpl_len; k = k + 1u) {
                let kv = state_csr[tmpl_start + k];
                let slot = kv.x;
                let val = bitcast<f32>(kv.y);
                bq0 = fma(val, params[Q1_W_OFF + slot * 512u + tid], bq0);
                bq1 = fma(val, params[Q1_W_OFF + slot * 512u + tid + 256u], bq1);
            }
            sh_base_q1[tid] = bq0;
            sh_base_q1[tid + 256u] = bq1;
            workgroupBarrier();

            // 2. Policy forward across unique action override rows in 4-action tiles, then scatter to 0..legal.
            let n_tiles = (u_count + 3u) >> 2u;
            for (var tile = 0u; tile < n_tiles; tile = tile + 1u) {
                let base_a = tile * 4u;
                for (var b = 0u; b < 4u; b = b + 1u) {
                    let a_idx = base_a + b;
                    var x0: f32 = 0.0;
                    var x1: f32 = 0.0;
                    if (a_idx < u_count) {
                        x0 = sh_base_q1[tid];
                        x1 = sh_base_q1[tid + 256u];
                        let span = act_spans[act_start + a_idx];
                        for (var k = 0u; k < span.y; k = k + 1u) {
                            let kv = ov_csr[span.x + k];
                            let slot = kv.x;
                            let val = bitcast<f32>(kv.y);
                            x0 = fma(val, params[Q1_W_OFF + slot * 512u + tid], x0);
                            x1 = fma(val, params[Q1_W_OFF + slot * 512u + tid + 256u], x1);
                        }
                    }
                    let m1 = reduce_sum_256(x0 + x1, tid) * (1.0 / 512.0);
                    let d0 = x0 - m1;
                    let d1 = x1 - m1;
                    let v1 = reduce_sum_256(d0 * d0 + d1 * d1, tid);
                    let istd1 = inverseSqrt(v1 * (1.0 / 512.0) + LN_EPS);
                    if (a_idx < u_count) {
                        sh_h1_4[b * 512u + tid] = max(0.0, fma(d0 * istd1, params[LNQ1_G_OFF + tid], params[LNQ1_B_OFF + tid]));
                        sh_h1_4[b * 512u + tid + 256u] = max(0.0, fma(d1 * istd1, params[LNQ1_G_OFF + tid + 256u], params[LNQ1_B_OFF + tid + 256u]));
                    } else {
                        sh_h1_4[b * 512u + tid] = 0.0;
                        sh_h1_4[b * 512u + tid + 256u] = 0.0;
                    }
                }
                workgroupBarrier();

                let qb2 = params[Q2_B_OFF + tid];
                var x2_0 = qb2;
                var x2_1 = qb2;
                var x2_2 = qb2;
                var x2_3 = qb2;
                for (var i = 0u; i < 512u; i = i + 1u) {
                    let c0 = sh_h1_4[i];
                    let c1 = sh_h1_4[512u + i];
                    let c2 = sh_h1_4[1024u + i];
                    let c3 = sh_h1_4[1536u + i];
                    if ((c0 > 0.0) || (c1 > 0.0) || (c2 > 0.0) || (c3 > 0.0)) {
                        let w2 = params[Q2_W_OFF + i * 256u + tid];
                        x2_0 = fma(c0, w2, x2_0);
                        x2_1 = fma(c1, w2, x2_1);
                        x2_2 = fma(c2, w2, x2_2);
                        x2_3 = fma(c3, w2, x2_3);
                    }
                }

                let lg2 = params[LNQ2_G_OFF + tid];
                let lb2 = params[LNQ2_B_OFF + tid];
                let qow = params[QOUT_W_OFF + tid];
                let qob = params[QOUT_B_OFF];

                // Pair (0, 1)
                let m01 = reduce_sum2_256(x2_0, x2_1, tid) * (1.0 / 256.0);
                let d2_0 = x2_0 - m01.x;
                let d2_1 = x2_1 - m01.y;
                let v01 = reduce_sum2_256(d2_0 * d2_0, d2_1 * d2_1, tid);
                let h2_0 = max(0.0, fma(d2_0 * inverseSqrt(v01.x * (1.0 / 256.0) + LN_EPS), lg2, lb2));
                let h2_1 = max(0.0, fma(d2_1 * inverseSqrt(v01.y * (1.0 / 256.0) + LN_EPS), lg2, lb2));
                let z01 = reduce_sum2_256(h2_0 * qow, h2_1 * qow, tid);
                if (tid == 0u) {
                    if (base_a < u_count) { sh_dz_u[base_a] = qob + z01.x; }
                    if (base_a + 1u < u_count) { sh_dz_u[base_a + 1u] = qob + z01.y; }
                }

                // Pair (2, 3)
                if (base_a + 2u < u_count) {
                    let m23 = reduce_sum2_256(x2_2, x2_3, tid) * (1.0 / 256.0);
                    let d2_2 = x2_2 - m23.x;
                    let d2_3 = x2_3 - m23.y;
                    let v23 = reduce_sum2_256(d2_2 * d2_2, d2_3 * d2_3, tid);
                    let h2_2 = max(0.0, fma(d2_2 * inverseSqrt(v23.x * (1.0 / 256.0) + LN_EPS), lg2, lb2));
                    let h2_3 = max(0.0, fma(d2_3 * inverseSqrt(v23.y * (1.0 / 256.0) + LN_EPS), lg2, lb2));
                    let z23 = reduce_sum2_256(h2_2 * qow, h2_3 * qow, tid);
                    if (tid == 0u) {
                        sh_dz_u[base_a + 2u] = qob + z23.x;
                        if (base_a + 3u < u_count) { sh_dz_u[base_a + 3u] = qob + z23.y; }
                    }
                }
                workgroupBarrier();
            }

            var a_sc = tid;
            loop {
                if (a_sc >= legal) { break; }
                let u_idx = act_spans[u_map_start + a_sc].x;
                sh_logits[a_sc] = sh_dz_u[u_idx];
                a_sc = a_sc + 256u;
            }
            workgroupBarrier();

            // 3. Softmax, loss metrics, and dL/d(raw_logits).
            var local_max: f32 = -3.4e38;
            var a = tid;
            loop {
                if (a >= legal) { break; }
                local_max = max(local_max, sh_logits[a] * cfg.inv_temp);
                a = a + 256u;
            }
            let max_u = reduce_max_256(local_max, tid);

            var local_sum_exp: f32 = 0.0;
            a = tid;
            loop {
                if (a >= legal) { break; }
                local_sum_exp = local_sum_exp + exp(sh_logits[a] * cfg.inv_temp - max_u);
                a = a + 256u;
            }
            let sum_exp = reduce_sum_256(local_sum_exp, tid);
            let lse = max_u + log(sum_exp);
            let inv_sum_exp = 1.0 / sum_exp;

            if (cfg.mode == MODE_PPO) {
                var local_ent: f32 = 0.0;
                a = tid;
                loop {
                    if (a >= legal) { break; }
                    let u = sh_logits[a] * cfg.inv_temp;
                    let lp = u - lse;
                    let p = exp(u - max_u) * inv_sum_exp;
                    local_ent = local_ent - p * lp;
                    a = a + 256u;
                }
                let ent = reduce_sum_256(local_ent, tid);
                if (tid == 0u) {
                    wg_ent = ent;
                    m_entropy = m_entropy + ent;
                    let new_lp = sh_logits[chosen] * cfg.inv_temp - lse;
                    let log_diff = new_lp - old_lp;
                    let ratio = exp(log_diff);
                    m_ratio = m_ratio + ratio;
                    m_kl = m_kl + (ratio - 1.0 - log_diff);
                    if (ratio > cfg.clip_hi || ratio < cfg.clip_lo) {
                        m_clipped = m_clipped + 1.0;
                    }
                    let s1 = ratio * adv_in;
                    let r_clip = clamp(ratio, cfg.clip_lo, cfg.clip_hi);
                    let s2 = r_clip * adv_in;
                    let surr = min(s1, s2);
                    m_pol_loss = m_pol_loss + (-surr * weight_in);
                    var unclipped_active: bool = (ratio >= cfg.clip_lo) && (ratio <= cfg.clip_hi);
                    if (s1 < s2) {
                        unclipped_active = true;
                    }
                    if (unclipped_active && adv_in != 0.0) {
                        wg_d_new_lp = -cfg.inv_batch * weight_in * ratio * adv_in;
                    } else {
                        wg_d_new_lp = 0.0;
                    }
                }
                workgroupBarrier();

                let d_new_lp = wg_d_new_lp;
                let ent_v = wg_ent;
                let ent_scale = cfg.entropy_coef * cfg.inv_batch;
                a = tid;
                loop {
                    if (a >= legal) { break; }
                    let u = sh_logits[a] * cfg.inv_temp;
                    let lp = u - lse;
                    let p = exp(u - max_u) * inv_sum_exp;
                    let ind = select(0.0, 1.0, a == chosen);
                    let du = d_new_lp * (ind - p) + ent_scale * p * (lp + ent_v);
                    sh_dlogits[a] = du * cfg.inv_temp;
                    a = a + 256u;
                }
                workgroupBarrier();
            } else if (cfg.mode == MODE_BC_HARD) {
                if (tid == 0u) {
                    m_bc_loss = m_bc_loss - (sh_logits[chosen] - lse);
                }
                a = tid;
                loop {
                    if (a >= legal) { break; }
                    let p = exp(sh_logits[a] - max_u) * inv_sum_exp;
                    let tgt = select(0.0, 1.0, a == chosen);
                    sh_dlogits[a] = cfg.inv_batch * (p - tgt);
                    a = a + 256u;
                }
                workgroupBarrier();
            } else if (cfg.mode == MODE_BC_SOFT) {
                a = tid;
                loop {
                    if (a >= legal) { break; }
                    sh_dlogits[a] = 0.0;
                    a = a + 256u;
                }
                workgroupBarrier();
                if (tid == 0u) {
                    for (var k = 0u; k < soft_len; k = k + 1u) {
                        let tv = act_spans[soft_start + k];
                        sh_dlogits[tv.x] = sh_dlogits[tv.x] + bitcast<f32>(tv.y);
                    }
                }
                workgroupBarrier();
                var local_ce: f32 = 0.0;
                a = tid;
                loop {
                    if (a >= legal) { break; }
                    let q = sh_dlogits[a];
                    let lp = sh_logits[a] - lse;
                    let p = exp(sh_logits[a] - max_u) * inv_sum_exp;
                    local_ce = local_ce - q * lp;
                    sh_dlogits[a] = cfg.inv_batch * (p - q);
                    a = a + 256u;
                }
                let ce = reduce_sum_256(local_ce, tid);
                if (tid == 0u) {
                    m_bc_loss = m_bc_loss + ce;
                }
                workgroupBarrier();
            } else {
                // MODE_SIL (already gated on wg_sil_adv > 0.0).
                let adv_pos = wg_sil_adv;
                if (tid == 0u) {
                    let lp_c = sh_logits[chosen] * cfg.inv_temp - lse;
                    m_bc_loss = m_bc_loss + (-lp_c * adv_pos * weight_in);
                }
                let scale = cfg.inv_batch * weight_in * adv_pos * cfg.inv_temp;
                a = tid;
                loop {
                    if (a >= legal) { break; }
                    let p = exp(sh_logits[a] * cfg.inv_temp - max_u) * inv_sum_exp;
                    let tgt = select(0.0, 1.0, a == chosen);
                    sh_dlogits[a] = scale * (p - tgt);
                    a = a + 256u;
                }
                workgroupBarrier();
            }

            // 4. Sum dlogits onto unique rows (exact chain-rule linearity) & prune dead softmax tail.
            var u_z = tid;
            loop {
                if (u_z >= u_count) { break; }
                sh_dz_u[u_z] = 0.0;
                u_z = u_z + 256u;
            }
            workgroupBarrier();
            if (tid == 0u) {
                for (var idx = 0u; idx < legal; idx = idx + 1u) {
                    let u_i = act_spans[u_map_start + idx].x;
                    sh_dz_u[u_i] = sh_dz_u[u_i] + sh_dlogits[idx];
                }
            }
            workgroupBarrier();

            var local_max_dl: f32 = 0.0;
            a = tid;
            loop {
                if (a >= u_count) { break; }
                local_max_dl = max(local_max_dl, abs(sh_dz_u[a]));
                a = a + 256u;
            }
            let max_abs_dl = reduce_max_256(local_max_dl, tid);
            if (tid == 0u) {
                var cnt: u32 = 0u;
                if (max_abs_dl > 0.0) {
                    let cutoff = max_abs_dl * 1.0e-5;
                    for (var idx = 0u; idx < u_count; idx = idx + 1u) {
                        if (abs(sh_dz_u[idx]) > cutoff) {
                            sh_active_idx[cnt] = idx;
                            cnt = cnt + 1u;
                        }
                    }
                }
                wg_active_count = cnt;
            }
            sh_g_q1_sum[tid] = 0.0;
            sh_g_q1_sum[tid + 256u] = 0.0;
            let n_act = workgroupUniformLoad(&wg_active_count);
            let n_act_tiles = (n_act + 3u) >> 2u;
            for (var at = 0u; at < n_act_tiles; at = at + 1u) {
                let base_k = at * 4u;

                // 4a. Re-materialize h1 for the <= 4 active actions into sh_h1_4.
                for (var b = 0u; b < 4u; b = b + 1u) {
                    let k_idx = base_k + b;
                    var x0: f32 = 0.0;
                    var x1: f32 = 0.0;
                    if (k_idx < n_act) {
                        let act_i = sh_active_idx[k_idx];
                        x0 = sh_base_q1[tid];
                        x1 = sh_base_q1[tid + 256u];
                        let span = act_spans[act_start + act_i];
                        for (var k = 0u; k < span.y; k = k + 1u) {
                            let kv = ov_csr[span.x + k];
                            let slot = kv.x;
                            let val = bitcast<f32>(kv.y);
                            x0 = fma(val, params[Q1_W_OFF + slot * 512u + tid], x0);
                            x1 = fma(val, params[Q1_W_OFF + slot * 512u + tid + 256u], x1);
                        }
                    }
                    let m1 = reduce_sum_256(x0 + x1, tid) * (1.0 / 512.0);
                    let d0 = x0 - m1;
                    let d1 = x1 - m1;
                    let v1 = reduce_sum_256(d0 * d0 + d1 * d1, tid);
                    let istd1 = inverseSqrt(v1 * (1.0 / 512.0) + LN_EPS);
                    if (k_idx < n_act) {
                        sh_h1_4[b * 512u + tid] = max(0.0, fma(d0 * istd1, params[LNQ1_G_OFF + tid], params[LNQ1_B_OFF + tid]));
                        sh_h1_4[b * 512u + tid + 256u] = max(0.0, fma(d1 * istd1, params[LNQ1_G_OFF + tid + 256u], params[LNQ1_B_OFF + tid + 256u]));
                    } else {
                        sh_h1_4[b * 512u + tid] = 0.0;
                        sh_h1_4[b * 512u + tid + 256u] = 0.0;
                    }
                }
                workgroupBarrier();

                // 4b. Re-materialize x2 for the <= 4 active actions in registers.
                let qb2 = params[Q2_B_OFF + tid];
                var x2_0 = qb2;
                var x2_1 = qb2;
                var x2_2 = qb2;
                var x2_3 = qb2;
                for (var i = 0u; i < 512u; i = i + 1u) {
                    let c0 = sh_h1_4[i];
                    let c1 = sh_h1_4[512u + i];
                    let c2 = sh_h1_4[1024u + i];
                    let c3 = sh_h1_4[1536u + i];
                    if ((c0 > 0.0) || (c1 > 0.0) || (c2 > 0.0) || (c3 > 0.0)) {
                        let w2 = params[Q2_W_OFF + i * 256u + tid];
                        x2_0 = fma(c0, w2, x2_0);
                        x2_1 = fma(c1, w2, x2_1);
                        x2_2 = fma(c2, w2, x2_2);
                        x2_3 = fma(c3, w2, x2_3);
                    }
                }

                // 4c. Backward through q_out and ln_q2 for each active action in the tile.
                let lg2 = params[LNQ2_G_OFF + tid];
                let lb2 = params[LNQ2_B_OFF + tid];
                let qow = params[QOUT_W_OFF + tid];

                var dx2_0: f32 = 0.0;
                var dx2_1: f32 = 0.0;
                var dx2_2: f32 = 0.0;
                var dx2_3: f32 = 0.0;
                var dg_qow: f32 = 0.0;
                var dg_lnq2_g: f32 = 0.0;
                var dg_lnq2_b: f32 = 0.0;
                var dg_q2_b: f32 = 0.0;
                var dg_qob: f32 = 0.0;

                for (var b = 0u; b < 4u; b = b + 1u) {
                    let k_idx = base_k + b;
                    let x2_cur = select(select(select(x2_0, x2_1, b == 1u), x2_2, b == 2u), x2_3, b == 3u);
                    let m2 = reduce_sum_256(x2_cur, tid) * (1.0 / 256.0);
                    let d2 = x2_cur - m2;
                    let v2 = reduce_sum_256(d2 * d2, tid);
                    let istd2 = inverseSqrt(v2 * (1.0 / 256.0) + LN_EPS);
                    let xhat2 = d2 * istd2;
                    let h2 = max(0.0, fma(xhat2, lg2, lb2));

                    var dz: f32 = 0.0;
                    if (k_idx < n_act) {
                        dz = sh_dz_u[sh_active_idx[k_idx]];
                    }
                    dg_qob = dg_qob + dz;
                    var dh2: f32 = 0.0;
                    if (h2 > 0.0 && dz != 0.0) {
                        dg_qow = fma(dz, h2, dg_qow);
                        dh2 = dz * qow;
                    }
                    dg_lnq2_b = dg_lnq2_b + dh2;
                    dg_lnq2_g = fma(dh2, xhat2, dg_lnq2_g);
                    let dxh2 = dh2 * lg2;
                    let c12 = reduce_sum2_256(dxh2, dxh2 * xhat2, tid) * (1.0 / 256.0);
                    var dx2_val: f32 = 0.0;
                    if (k_idx < n_act) {
                        dx2_val = istd2 * (dxh2 - c12.x - xhat2 * c12.y);
                    }
                    dg_q2_b = dg_q2_b + dx2_val;
                    sh_dx2_4[b * 256u + tid] = dx2_val;
                    if (b == 0u) { dx2_0 = dx2_val; }
                    if (b == 1u) { dx2_1 = dx2_val; }
                    if (b == 2u) { dx2_2 = dx2_val; }
                    if (b == 3u) { dx2_3 = dx2_val; }
                }

                grad_partials[grad_base + QOUT_W_OFF + tid] += dg_qow;
                grad_partials[grad_base + LNQ2_G_OFF + tid] += dg_lnq2_g;
                grad_partials[grad_base + LNQ2_B_OFF + tid] += dg_lnq2_b;
                grad_partials[grad_base + Q2_B_OFF + tid] += dg_q2_b;
                if (tid == 0u) {
                    grad_partials[grad_base + QOUT_B_OFF] += dg_qob;
                }
                workgroupBarrier();

                // 4d. Accumulate dw_q2 in 4-action coalesced pass (tid owns column j = tid).
                for (var i = 0u; i < 512u; i = i + 1u) {
                    let c0 = sh_h1_4[i];
                    let c1 = sh_h1_4[512u + i];
                    let c2 = sh_h1_4[1024u + i];
                    let c3 = sh_h1_4[1536u + i];
                    if ((c0 > 0.0) || (c1 > 0.0) || (c2 > 0.0) || (c3 > 0.0)) {
                        let g_idx = grad_base + Q2_W_OFF + i * 256u + tid;
                        var acc = grad_partials[g_idx];
                        acc = fma(c0, dx2_0, acc);
                        acc = fma(c1, dx2_1, acc);
                        acc = fma(c2, dx2_2, acc);
                        acc = fma(c3, dx2_3, acc);
                        grad_partials[g_idx] = acc;
                    }
                }

                // 4e. Compute dh1 for all 4 active actions (tid owns rows tid and tid + 256).
                var dh1_0_lo: f32 = 0.0;
                var dh1_1_lo: f32 = 0.0;
                var dh1_2_lo: f32 = 0.0;
                var dh1_3_lo: f32 = 0.0;
                let h1_0_lo = sh_h1_4[tid];
                let h1_1_lo = sh_h1_4[512u + tid];
                let h1_2_lo = sh_h1_4[1024u + tid];
                let h1_3_lo = sh_h1_4[1536u + tid];
                if ((h1_0_lo > 0.0) || (h1_1_lo > 0.0) || (h1_2_lo > 0.0) || (h1_3_lo > 0.0)) {
                    let row_lo = Q2_W_OFF + tid * 256u;
                    for (var j = 0u; j < 256u; j = j + 1u) {
                        let w = params[row_lo + j];
                        dh1_0_lo = fma(w, sh_dx2_4[j], dh1_0_lo);
                        dh1_1_lo = fma(w, sh_dx2_4[256u + j], dh1_1_lo);
                        dh1_2_lo = fma(w, sh_dx2_4[512u + j], dh1_2_lo);
                        dh1_3_lo = fma(w, sh_dx2_4[768u + j], dh1_3_lo);
                    }
                    if (h1_0_lo <= 0.0) { dh1_0_lo = 0.0; }
                    if (h1_1_lo <= 0.0) { dh1_1_lo = 0.0; }
                    if (h1_2_lo <= 0.0) { dh1_2_lo = 0.0; }
                    if (h1_3_lo <= 0.0) { dh1_3_lo = 0.0; }
                }

                let hi = tid + 256u;
                var dh1_0_hi: f32 = 0.0;
                var dh1_1_hi: f32 = 0.0;
                var dh1_2_hi: f32 = 0.0;
                var dh1_3_hi: f32 = 0.0;
                let h1_0_hi = sh_h1_4[hi];
                let h1_1_hi = sh_h1_4[512u + hi];
                let h1_2_hi = sh_h1_4[1024u + hi];
                let h1_3_hi = sh_h1_4[1536u + hi];
                if ((h1_0_hi > 0.0) || (h1_1_hi > 0.0) || (h1_2_hi > 0.0) || (h1_3_hi > 0.0)) {
                    let row_hi = Q2_W_OFF + hi * 256u;
                    for (var j = 0u; j < 256u; j = j + 1u) {
                        let w = params[row_hi + j];
                        dh1_0_hi = fma(w, sh_dx2_4[j], dh1_0_hi);
                        dh1_1_hi = fma(w, sh_dx2_4[256u + j], dh1_1_hi);
                        dh1_2_hi = fma(w, sh_dx2_4[512u + j], dh1_2_hi);
                        dh1_3_hi = fma(w, sh_dx2_4[768u + j], dh1_3_hi);
                    }
                    if (h1_0_hi <= 0.0) { dh1_0_hi = 0.0; }
                    if (h1_1_hi <= 0.0) { dh1_1_hi = 0.0; }
                    if (h1_2_hi <= 0.0) { dh1_2_hi = 0.0; }
                    if (h1_3_hi <= 0.0) { dh1_3_hi = 0.0; }
                }
                workgroupBarrier();

                // 4f. Backward through ln_q1 and per-action sparse overrides.
                let lg1_lo = params[LNQ1_G_OFF + tid];
                let lg1_hi = params[LNQ1_G_OFF + hi];
                var dg_lnq1_g_lo: f32 = 0.0;
                var dg_lnq1_g_hi: f32 = 0.0;
                var dg_lnq1_b_lo: f32 = 0.0;
                var dg_lnq1_b_hi: f32 = 0.0;

                for (var b = 0u; b < 4u; b = b + 1u) {
                    let k_idx = base_k + b;
                    var x0: f32 = 0.0;
                    var x1: f32 = 0.0;
                    var act_i: u32 = 0u;
                    if (k_idx < n_act) {
                        act_i = sh_active_idx[k_idx];
                        x0 = sh_base_q1[tid];
                        x1 = sh_base_q1[hi];
                        let span = act_spans[act_start + act_i];
                        for (var k = 0u; k < span.y; k = k + 1u) {
                            let kv = ov_csr[span.x + k];
                            let slot = kv.x;
                            let val = bitcast<f32>(kv.y);
                            x0 = fma(val, params[Q1_W_OFF + slot * 512u + tid], x0);
                            x1 = fma(val, params[Q1_W_OFF + slot * 512u + hi], x1);
                        }
                    }
                    let m1 = reduce_sum_256(x0 + x1, tid) * (1.0 / 512.0);
                    let d0 = x0 - m1;
                    let d1 = x1 - m1;
                    let v1 = reduce_sum_256(d0 * d0 + d1 * d1, tid);
                    let istd1 = inverseSqrt(v1 * (1.0 / 512.0) + LN_EPS);
                    let xh0 = d0 * istd1;
                    let xh1 = d1 * istd1;

                    let dh_lo = select(select(select(dh1_0_lo, dh1_1_lo, b == 1u), dh1_2_lo, b == 2u), dh1_3_lo, b == 3u);
                    let dh_hi = select(select(select(dh1_0_hi, dh1_1_hi, b == 1u), dh1_2_hi, b == 2u), dh1_3_hi, b == 3u);

                    dg_lnq1_b_lo = dg_lnq1_b_lo + dh_lo;
                    dg_lnq1_b_hi = dg_lnq1_b_hi + dh_hi;
                    dg_lnq1_g_lo = fma(dh_lo, xh0, dg_lnq1_g_lo);
                    dg_lnq1_g_hi = fma(dh_hi, xh1, dg_lnq1_g_hi);

                    let dxh0 = dh_lo * lg1_lo;
                    let dxh1 = dh_hi * lg1_hi;
                    let c12 = reduce_sum2_256(dxh0 + dxh1, dxh0 * xh0 + dxh1 * xh1, tid) * (1.0 / 512.0);
                    if (k_idx < n_act) {
                        let dx1_lo = istd1 * (dxh0 - c12.x - xh0 * c12.y);
                        let dx1_hi = istd1 * (dxh1 - c12.x - xh1 * c12.y);
                        sh_g_q1_sum[tid] = sh_g_q1_sum[tid] + dx1_lo;
                        sh_g_q1_sum[hi] = sh_g_q1_sum[hi] + dx1_hi;
                        let span = act_spans[act_start + act_i];
                        for (var k = 0u; k < span.y; k = k + 1u) {
                            let kv = ov_csr[span.x + k];
                            let slot = kv.x;
                            let val = bitcast<f32>(kv.y);
                            let g_off = grad_base + Q1_W_OFF + slot * 512u;
                            grad_partials[g_off + tid] = fma(val, dx1_lo, grad_partials[g_off + tid]);
                            grad_partials[g_off + hi] = fma(val, dx1_hi, grad_partials[g_off + hi]);
                        }
                    }
                }
                grad_partials[grad_base + LNQ1_G_OFF + tid] += dg_lnq1_g_lo;
                grad_partials[grad_base + LNQ1_G_OFF + hi] += dg_lnq1_g_hi;
                grad_partials[grad_base + LNQ1_B_OFF + tid] += dg_lnq1_b_lo;
                grad_partials[grad_base + LNQ1_B_OFF + hi] += dg_lnq1_b_hi;
                workgroupBarrier();
            }

            // 4g. Shared template gradient (once per decision!).
            if (n_act > 0u) {
                let gsum_lo = sh_g_q1_sum[tid];
                let gsum_hi = sh_g_q1_sum[tid + 256u];
                grad_partials[grad_base + Q1_B_OFF + tid] += gsum_lo;
                grad_partials[grad_base + Q1_B_OFF + tid + 256u] += gsum_hi;
                for (var k = 0u; k < tmpl_len; k = k + 1u) {
                    let kv = state_csr[tmpl_start + k];
                    let slot = kv.x;
                    let val = bitcast<f32>(kv.y);
                    let g_off = grad_base + Q1_W_OFF + slot * 512u;
                    grad_partials[g_off + tid] = fma(val, gsum_lo, grad_partials[g_off + tid]);
                    grad_partials[g_off + tid + 256u] = fma(val, gsum_hi, grad_partials[g_off + tid + 256u]);
                }
            }
            workgroupBarrier();
        }

        // 5. Value head forward + backward (PPO mode only).
        if (cfg.mode == MODE_PPO) {
            let hi = tid + 256u;
            var xv0 = params[V1_B_OFF + tid];
            var xv1 = params[V1_B_OFF + hi];
            for (var k = 0u; k < state_len; k = k + 1u) {
                let kv = state_csr[state_start + k];
                let slot = kv.x;
                let val = bitcast<f32>(kv.y);
                xv0 = fma(val, params[V1_W_OFF + slot * 512u + tid], xv0);
                xv1 = fma(val, params[V1_W_OFF + slot * 512u + hi], xv1);
            }
            let mv1 = reduce_sum_256(xv0 + xv1, tid) * (1.0 / 512.0);
            let dv1_0 = xv0 - mv1;
            let dv1_1 = xv1 - mv1;
            let vv1 = reduce_sum_256(dv1_0 * dv1_0 + dv1_1 * dv1_1, tid);
            let istd_v1 = inverseSqrt(vv1 * (1.0 / 512.0) + LN_EPS);
            let xhv1_0 = dv1_0 * istd_v1;
            let xhv1_1 = dv1_1 * istd_v1;
            let hv1_0 = max(0.0, fma(xhv1_0, params[LNV1_G_OFF + tid], params[LNV1_B_OFF + tid]));
            let hv1_1 = max(0.0, fma(xhv1_1, params[LNV1_G_OFF + hi], params[LNV1_B_OFF + hi]));
            sh_base_q1[tid] = hv1_0;
            sh_base_q1[hi] = hv1_1;
            workgroupBarrier();

            var xv2 = params[V2_B_OFF + tid];
            for (var i = 0u; i < 512u; i = i + 1u) {
                let act = sh_base_q1[i];
                if (act > 0.0) {
                    xv2 = fma(act, params[V2_W_OFF + i * 256u + tid], xv2);
                }
            }
            let mv2 = reduce_sum_256(xv2, tid) * (1.0 / 256.0);
            let dv2 = xv2 - mv2;
            let vv2 = reduce_sum_256(dv2 * dv2, tid);
            let istd_v2 = inverseSqrt(vv2 * (1.0 / 256.0) + LN_EPS);
            let xhv2 = dv2 * istd_v2;
            let lgv2 = params[LNV2_G_OFF + tid];
            let hv2 = max(0.0, fma(xhv2, lgv2, params[LNV2_B_OFF + tid]));
            let vow = params[VOUT_W_OFF + tid];
            let v_dot = reduce_sum_256(hv2 * vow, tid);

            let val_pred = params[VOUT_B_OFF] + v_dot;
            let diff = val_pred - target_ret;
            if (tid == 0u) {
                m_val_loss = m_val_loss + diff * diff;
            }
            let dv = 2.0 * cfg.value_coef * cfg.inv_batch * diff;

            var dhv2: f32 = 0.0;
            if (dv != 0.0) {
                if (tid == 0u) {
                    grad_partials[grad_base + VOUT_B_OFF] += dv;
                }
                if (hv2 > 0.0) {
                    grad_partials[grad_base + VOUT_W_OFF + tid] = fma(dv, hv2, grad_partials[grad_base + VOUT_W_OFF + tid]);
                    dhv2 = dv * vow;
                }
            }
            grad_partials[grad_base + LNV2_B_OFF + tid] += dhv2;
            grad_partials[grad_base + LNV2_G_OFF + tid] = fma(dhv2, xhv2, grad_partials[grad_base + LNV2_G_OFF + tid]);
            let dxhv2 = dhv2 * lgv2;
            let cv2 = reduce_sum2_256(dxhv2, dxhv2 * xhv2, tid) * (1.0 / 256.0);
            let dxv2 = istd_v2 * (dxhv2 - cv2.x - xhv2 * cv2.y);
            grad_partials[grad_base + V2_B_OFF + tid] += dxv2;
            sh_dx2_4[tid] = dxv2;
            workgroupBarrier();

            // V2 weight gradient (coalesced over j = tid) + dhv1 (lo/hi).
            for (var i = 0u; i < 512u; i = i + 1u) {
                let act = sh_base_q1[i];
                if (act > 0.0) {
                    let g_idx = grad_base + V2_W_OFF + i * 256u + tid;
                    grad_partials[g_idx] = fma(act, dxv2, grad_partials[g_idx]);
                }
            }
            var dhv1_lo: f32 = 0.0;
            if (hv1_0 > 0.0) {
                let r_lo = V2_W_OFF + tid * 256u;
                for (var j = 0u; j < 256u; j = j + 1u) {
                    dhv1_lo = fma(params[r_lo + j], sh_dx2_4[j], dhv1_lo);
                }
            }
            var dhv1_hi: f32 = 0.0;
            if (hv1_1 > 0.0) {
                let r_hi = V2_W_OFF + hi * 256u;
                for (var j = 0u; j < 256u; j = j + 1u) {
                    dhv1_hi = fma(params[r_hi + j], sh_dx2_4[j], dhv1_hi);
                }
            }
            grad_partials[grad_base + LNV1_B_OFF + tid] += dhv1_lo;
            grad_partials[grad_base + LNV1_B_OFF + hi] += dhv1_hi;
            grad_partials[grad_base + LNV1_G_OFF + tid] = fma(dhv1_lo, xhv1_0, grad_partials[grad_base + LNV1_G_OFF + tid]);
            grad_partials[grad_base + LNV1_G_OFF + hi] = fma(dhv1_hi, xhv1_1, grad_partials[grad_base + LNV1_G_OFF + hi]);

            let dxhv1_0 = dhv1_lo * params[LNV1_G_OFF + tid];
            let dxhv1_1 = dhv1_hi * params[LNV1_G_OFF + hi];
            let cv1 = reduce_sum2_256(dxhv1_0 + dxhv1_1, dxhv1_0 * xhv1_0 + dxhv1_1 * xhv1_1, tid) * (1.0 / 512.0);
            let dxv1_lo = istd_v1 * (dxhv1_0 - cv1.x - xhv1_0 * cv1.y);
            let dxv1_hi = istd_v1 * (dxhv1_1 - cv1.x - xhv1_1 * cv1.y);
            grad_partials[grad_base + V1_B_OFF + tid] += dxv1_lo;
            grad_partials[grad_base + V1_B_OFF + hi] += dxv1_hi;
            for (var k = 0u; k < state_len; k = k + 1u) {
                let kv = state_csr[state_start + k];
                let slot = kv.x;
                let val = bitcast<f32>(kv.y);
                let g_off = grad_base + V1_W_OFF + slot * 512u;
                grad_partials[g_off + tid] = fma(val, dxv1_lo, grad_partials[g_off + tid]);
                grad_partials[g_off + hi] = fma(val, dxv1_hi, grad_partials[g_off + hi]);
            }
            workgroupBarrier();
        }

        s_pos = s_pos + cfg.n_stripes;
    }

    if (tid == 0u) {
        let m_off = (cfg.metrics_slot * cfg.n_stripes + stripe) * 8u;
        metrics_buf[m_off + 0u] = m_pol_loss;
        metrics_buf[m_off + 1u] = m_val_loss;
        metrics_buf[m_off + 2u] = m_entropy;
        metrics_buf[m_off + 3u] = m_ratio;
        metrics_buf[m_off + 4u] = m_kl;
        metrics_buf[m_off + 5u] = m_clipped;
        metrics_buf[m_off + 6u] = m_bc_loss;
        metrics_buf[m_off + 7u] = m_count;
    }
}

// Deterministic reduction across all N_STRIPES gradient buffers + zero-reset + bias-corrected Adam.
@compute @workgroup_size(256, 1, 1)
fn adam_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let p_idx = gid.x;
    if (p_idx >= cfg.param_limit) {
        return;
    }
    var g: f32 = 0.0;
    for (var s = 0u; s < cfg.n_stripes; s = s + 1u) {
        let off = s * TOTAL_PARAMS + p_idx;
        g = g + grad_partials[off];
        grad_partials[off] = 0.0;
    }
    let is_val = p_idx >= POLICY_PARAMS;
    let step_lr = select(cfg.lr, cfg.val_lr, is_val);
    if (step_lr <= 0.0) {
        return;
    }
    let m_new = 0.9 * adam_m[p_idx] + 0.1 * g;
    let v_new = 0.999 * adam_v[p_idx] + 0.001 * g * g;
    adam_m[p_idx] = m_new;
    adam_v[p_idx] = v_new;

    let bc1 = select(cfg.bc1_pol, cfg.bc1_val, is_val);
    let bc2 = select(cfg.bc2_pol, cfg.bc2_val, is_val);
    let m_hat = m_new / bc1;
    let v_hat = v_new / bc2;
    params[p_idx] = params[p_idx] - step_lr * m_hat / (sqrt(v_hat) + 1.0e-5);
}

// Clear partial gradient stripes without mutating parameters (used if a step aborts or SIL loss == 0).
@compute @workgroup_size(256, 1, 1)
fn zero_grads_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let p_idx = gid.x;
    if (p_idx >= cfg.param_limit) {
        return;
    }
    for (var s = 0u; s < cfg.n_stripes; s = s + 1u) {
        grad_partials[s * TOTAL_PARAMS + p_idx] = 0.0;
    }
}

// Explicit positive scalar rescaling of q_out.weight and q_out.bias (scale passed in cfg.min_qout_norm).
@compute @workgroup_size(256, 1, 1)
fn scale_qout_main(@builtin(local_invocation_index) tid: u32) {
    let s = cfg.min_qout_norm;
    params[QOUT_W_OFF + tid] = params[QOUT_W_OFF + tid] * s;
    if (tid == 0u) {
        params[QOUT_B_OFF] = params[QOUT_B_OFF] * s;
    }
}

@compute @workgroup_size(256, 1, 1)
fn clamp_qout_main(@builtin(local_invocation_index) tid: u32) {
    let w = params[QOUT_W_OFF + tid];
    let norm_sq = reduce_sum_256(w * w, tid);
    let norm = sqrt(norm_sq);
    if (norm <= 1.0e-8) {
        return;
    }
    var scale: f32 = 1.0;
    if (cfg.min_qout_norm > 0.0 && norm < cfg.min_qout_norm) {
        scale = cfg.min_qout_norm / norm;
    } else if (cfg.max_qout_norm > 0.0 && norm > cfg.max_qout_norm) {
        scale = cfg.max_qout_norm / norm;
    }
    if (scale != 1.0) {
        params[QOUT_W_OFF + tid] = w * scale;
        if (tid == 0u) {
            params[QOUT_B_OFF] = params[QOUT_B_OFF] * scale;
        }
    }
}
