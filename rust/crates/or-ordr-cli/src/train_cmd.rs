//! `train`: CEM and REINFORCE on the curriculum, under the seed, memory and ordering gates.

use std::error::Error;
use std::path::Path;

use or_ordr_core::env::{EpisodeEnv, IMPLEMENTED_PROFILE};
use or_ordr_learn::{
    AdvantageScale, BanditSim, Baseline, DifficultyLabel, LinearSoftmaxPolicy, ReinforceConfig,
    TrainSpec,
};
use or_ordr_learn::eval::{memory_plan, run_cem_training, run_training_capped};

use crate::common::{
    order_config, order_config_with_shaping, parse_difficulty, read_prior_log, require_backend,
    require_family_gaps, resolve_memory_plan, resolve_threads, training_pool,
};

pub(crate) struct TrainRequest<'a> {
    pub(crate) difficulty: &'a str,
    pub(crate) seed_start: u64,
    pub(crate) episodes: usize,
    pub(crate) passes: usize,
    pub(crate) lr: f64,
    pub(crate) discount: f64,
    pub(crate) algorithm: &'a str,
    pub(crate) generations: usize,
    pub(crate) cem_population: usize,
    pub(crate) cem_sigma: f64,
    pub(crate) cem_episodes: usize,
    pub(crate) cem_elite_frac: f64,
    pub(crate) cem_sigma_floor_frac: f64,
    pub(crate) baseline: &'a str,
    pub(crate) advantage_scale: &'a str,
    pub(crate) max_steps: usize,
    pub(crate) threads: usize,
    pub(crate) memory_budget_gb: u64,
    pub(crate) backend: &'a str,
    pub(crate) out: &'a Path,
    pub(crate) prior_log: Option<&'a Path>,
}

pub(crate) fn run_train(request: TrainRequest<'_>) -> Result<(), Box<dyn Error>> {
    let TrainRequest {
        difficulty,
        seed_start,
        episodes,
        passes,
        lr,
        discount,
        algorithm,
        generations,
        cem_population,
        cem_sigma,
        cem_episodes,
        cem_elite_frac,
        cem_sigma_floor_frac,
        baseline,
        advantage_scale,
        max_steps,
        threads,
        memory_budget_gb,
        backend,
        out,
        prior_log,
    } = request;
    // FOUNDATION 2026-11-15 learning contract: the training reward is the map's win/loss only.
    let shaping = false;
    require_backend(backend)?;
    let (threads, available) = resolve_threads(threads)?;
    let difficulty = parse_difficulty(difficulty)?;
    if episodes == 0 {
        return Err("--episodes must be greater than zero".into());
    }
    // Before the first seed, simulator or trace: the plan either fits or the run refuses.
    resolve_memory_plan(
        episodes,
        memory_budget_gb,
        &format!(
            "each pass applies {} update(s) instead of 1 (chunked update cadence)",
            memory_plan(episodes, memory_budget_gb).chunk_count()
        ),
    )?;
    if !(lr.is_finite() && lr > 0.0) {
        return Err("--lr must be a positive finite number".into());
    }
    if !(discount > 0.0 && discount <= 1.0) {
        return Err("--discount must be in (0, 1]".into());
    }
    let baseline = match baseline {
        "mean" => Baseline::Mean,
        "loo" => Baseline::Loo,
        "round" => Baseline::Round,
        other => {
            return Err(format!("unknown --baseline {other:?}; expected mean, loo or round").into())
        }
    };
    let advantage_scale = match advantage_scale {
        "raw" => AdvantageScale::Raw,
        "unit" => AdvantageScale::Unit,
        other => {
            return Err(format!("unknown --advantage-scale {other:?}; expected raw or unit").into())
        }
    };
    let prior_lines = read_prior_log(prior_log)?;
    let decision =
        or_ordr_learn::require_ordered_start(difficulty, prior_lines.as_deref(), false)?;
    if decision.unordered {
        eprintln!("{}", or_ordr_learn::UNORDERED_WARNING);
    }
    // FOUNDATION 2026-11-15 learning contract: training starts from the zero policy only. The
    // former `--init-policy` and `--replay-prior` starting points were removed.
    let seeded_weights: Option<Vec<f64>> = None;
    let seeds: Vec<u64> = (seed_start..seed_start + episodes as u64).collect();
    // FOUNDATION 2026-11-15 learning contract: a training run may only roll out the train split
    // `2000..3000`. `curriculum::validate_seeds` also rejects the contaminated ranges, so this is
    // the same check `run_curriculum` makes and not a second copy of it. It runs before the
    // fidelity gate so a bad seed is refused on its own grounds.
    or_ordr_learn::curriculum::validate_seeds(&seeds, Some(&or_ordr_learn::curriculum::TRAIN_SPLIT))
        .map_err(|error| format!("train seeds rejected: {error}"))?;
    require_family_gaps(difficulty)?;
    let spec = TrainSpec {
        difficulty,
        seeds,
        passes,
        max_steps,
        initial_mean: seeded_weights.clone(),
        config: ReinforceConfig {
            learning_rate: lr,
            discount,
            baseline,
            advantage_scale,
            ..ReinforceConfig::default()
        },
    };
    let profile_requested = order_config(difficulty, seed_start).profile;
    let profile_ran = if backend == "ordr" {
        IMPLEMENTED_PROFILE.to_owned()
    } else {
        "bandit".to_owned()
    };
    if profile_requested != profile_ran {
        eprintln!(
            "warning: requested profile {profile_requested:?} but core implements {profile_ran:?}; \
             story, quests, held items and the event clock are not simulated"
        );
    }
    // REINFORCE is a policy-gradient method, so it has to start from the policy it was told to
    // continue from. `seeded_weights` used to be forwarded only to `TrainSpec::initial_mean`, which
    // the CEM path reads and the REINFORCE path ignores, so `--init-policy` was loaded, announced,
    // and then dropped here: a seed with `|w| = 451.1` produced a run whose output had `|w| = 0.0748`.
    let mut policy = match seeded_weights.as_ref() {
        Some(weights) => LinearSoftmaxPolicy::with_weights(weights.clone())?,
        None => LinearSoftmaxPolicy::new(),
    };
    let pool = training_pool(threads)?;
    eprintln!("threads: {threads} of {available}");
    // `shaping` is fixed to false (win/loss reward only); `run_cem_training` refuses a shaped run
    // outside the `diagnostic` feature build.
    // The closures capture the config by clone, not by reference: an episode's simulator must not
    // borrow the caller's locals across the fan-out.
    if algorithm == "cem" {
        // FOUNDATION 2026-11-15 learning contract: no designer scope. The former `search_slots`
        // block chose the CEM search space with a scripted walk that preferred `open_wisp`, then
        // `advance`, then `buy_*`/`fuse:*`/`select_wisp:*`/`research:*`, and widened it with slot
        // families tuned against the hand-encoded `ck_probe_encoded` policy and Normal runs. Pinning
        // every slot outside that set to 0.0 decides which policies CEM can reach, which is a
        // strategy prior, not environment. CEM now draws over every feature slot (the
        // `CemConfig::search_slots: None` default); inert slots only add noise.
        let search_slots: Option<Vec<usize>> = None;
        let cem = or_ordr_learn::cem::CemConfig {
            population: cem_population,
            sigma: cem_sigma,
            episodes_per_candidate: cem_episodes,
            elite_frac: cem_elite_frac.clamp(0.0, 1.0),
            search_slots,
            // The default floor (0.02) ended the search early in the measured run: sigma reached it
            // by generation 3 of 40 and stayed there, so 32 generations re-scored the same point.
            // The candidates a floor-sitting search keeps are the ones its mean already sits on, and
            // that mean is a policy which never advances the round. A smaller floor lets the search
            // keep differentiating once the ordering signal appears.
            sigma_floor: cem_sigma * cem_sigma_floor_frac,
            // The default ceiling is 8.0, so a `--cem-sigma` above it was silently truncated: a
            // `sigma=50` run flared to 8.0 and its best score stayed at 1.99 over 40 generations,
            // while `sigma=6.0` (below the ceiling) reached the maximum 11,011. A search that has to
            // span a logit gap of ~100 (`ck_probe_encoded` carries `913:100.0`) cannot do it from an
            // 8.0 draw, so the ceiling follows the requested sigma instead of capping it.
            sigma_ceiling: cem_sigma.max(or_ordr_learn::cem::CemConfig::default().sigma_ceiling),
            ..or_ordr_learn::cem::CemConfig::default()
        };
        let (trained, generation_reports) = pool.install(|| match backend {
            "bandit" => {
                let make = |_seed: u64| BanditSim::new();
                run_cem_training(&spec, &cem, generations, shaping, make)
            }
            "ordr" => {
                let make = |seed: u64| {
                    EpisodeEnv::new(order_config_with_shaping(difficulty, seed, shaping))
                };
                run_cem_training(&spec, &cem, generations, shaping, make)
            }
            _ => unreachable!("require_backend validated the backend"),
        })?;
        for report in &generation_reports {
            println!(
                "generation {}: best={:.4} mean={:.4} elite={:.4} sigma={:.4}",
                report.generation,
                report.best_score,
                report.mean_score,
                report.elite_score,
                report.sigma
            );
        }
        let best = generation_reports
            .iter()
            .map(|report| report.best_score)
            .fold(0.0f64, f64::max);
        std::fs::write(out, serde_json::to_vec(&trained.checkpoint())?)?;
        println!(
            "cem trained on {difficulty:?} for {generations} generations (best train-seed fitness {best:.4}: clears-then-wins rank, not a holdout clear rate) -> {}",
            out.display()
        );
        return Ok(());
    }
    let reports = pool.install(|| match backend {
        "bandit" => {
            let make = |_seed: u64| BanditSim::new();
            run_training_capped(&mut policy, &spec, memory_budget_gb, make)
        }
        "ordr" => {
            let make = |seed: u64| {
                    EpisodeEnv::new(order_config_with_shaping(difficulty, seed, shaping))
                };
            run_training_capped(&mut policy, &spec, memory_budget_gb, make)
        }
        _ => unreachable!("require_backend validated the backend"),
    })?;
    for report in &reports {
        println!(
            "pass {}: chunks={} used={} truncated={} grad_l2={:.6} |w|={:.4} delta_l2={:.6} baseline={:?} mode={:?} scale={:?} mean_rounds={:.2} clears={}",
            report.pass,
            report.chunks,
            report.update.n_used,
            report.update.n_truncated_excluded,
            report.update.grad_l2,
            report.update.param_l2,
            report.update.param_delta_l2,
            report.update.baseline,
            report.update.baseline_mode,
            report.update.advantage_scale,
            report.mean_rounds,
            report.clears
        );
    }
    std::fs::write(out, policy.to_json()?)?;
    println!(
        "trained {} on {} seeds ({} passes, chunk {}) -> {}",
        difficulty.stage_label(),
        spec.seeds.len(),
        passes,
        memory_plan(episodes, memory_budget_gb).chunk,
        out.display()
    );
    println!("training profile: requested {profile_requested} / ran {profile_ran}");
    println!(
        "summary {}",
        serde_json::json!({
            "command": "train",
            "difficulty_id": difficulty as u8,
            "unordered": decision.unordered,
            "prior_stages_passed": decision
                .prior_summaries
                .iter()
                .filter(|summary| summary.passes_threshold)
                .count(),
        })
    );
    Ok(())
}
