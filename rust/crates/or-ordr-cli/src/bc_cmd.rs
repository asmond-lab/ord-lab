//! `replay-timeline`, `train-bc`, `train-bc-ft`: behaviour cloning from the replay corpus, and the
//! BC -> REINFORCE fine-tune half of the pipeline.

use std::collections::BTreeMap;
use std::error::Error;
use std::path::Path;

use or_ordr_core::env::{EpisodeEnv, IMPLEMENTED_PROFILE};
use or_ordr_learn::{
    AdvantageScale, BanditSim, Baseline, DifficultyLabel, LinearSoftmaxPolicy, ReinforceConfig,
    TrainSpec,
};
use or_ordr_learn::eval::{memory_plan, run_training_capped};

use crate::common::{
    order_config_with_mode, parse_difficulty, read_prior_log, require_backend, require_family_gaps,
    require_mode, resolve_memory_plan, resolve_threads, training_pool,
};

/// One replay corpus as the learner consumes it: extracted timelines plus the files that failed.
pub(crate) struct ReplayCorpus {
    timelines: Vec<or_ordr_learn::bc::ReplayTimeline>,
    failures: Vec<(String, String)>,
}

pub(crate) fn load_replay_corpus(path: &Path) -> Result<ReplayCorpus, Box<dyn Error>> {
    let files = replay_probe::timeline::replay_files(path)
        .map_err(|error| format!("{}: {error}", path.display()))?;
    if files.is_empty() {
        return Err(format!("no .w3g replay under {}", path.display()).into());
    }
    let mut timelines = Vec::with_capacity(files.len());
    let mut failures = Vec::new();
    for file in files {
        match replay_probe::timeline::parse_file(&file) {
            Ok(raw) => {
                let orders: Vec<or_ordr_learn::bc::ReplayOrder> = raw
                    .events
                    .iter()
                    .map(|event| or_ordr_learn::bc::ReplayOrder {
                        time_ms: event.time_ms,
                        player_id: event.player_id,
                        order: event.order.clone(),
                    })
                    .collect();
                timelines.push(or_ordr_learn::bc::ReplayTimeline::from_orders(
                    file.display().to_string(),
                    orders,
                ));
            }
            Err(error) => failures.push((file.display().to_string(), error)),
        }
    }
    Ok(ReplayCorpus {
        timelines,
        failures,
    })
}

/// The built-in order -> action table plus an optional JSON extension.
pub(crate) fn load_order_map(path: Option<&Path>) -> Result<or_ordr_learn::bc::OrderMap, Box<dyn Error>> {
    let mut map = or_ordr_learn::bc::OrderMap::simulator();
    let Some(path) = path else {
        return Ok(map);
    };
    let text = std::fs::read_to_string(path)?;
    let extra: BTreeMap<String, String> = serde_json::from_str(&text).map_err(|error| {
        format!(
            "{}: {error} (expected an object of order -> action)",
            path.display()
        )
    })?;
    for (order, action) in extra {
        if !or_ordr_learn::action_supported(&action) {
            return Err(format!(
                "{}: {order} -> {action} is not an action token the simulator knows",
                path.display()
            )
            .into());
        }
        map.insert(order, action);
    }
    Ok(map)
}

pub(crate) fn run_replay_timeline(
    replays: &Path,
    player: Option<u8>,
    bucket_window: u32,
    order_map: Option<&Path>,
    out: Option<&Path>,
) -> Result<(), Box<dyn Error>> {
    let corpus = load_replay_corpus(replays)?;
    for (file, error) in &corpus.failures {
        eprintln!("skip {file}: {error}");
    }
    if corpus.timelines.is_empty() {
        return Err("no replay could be parsed".into());
    }
    let map = load_order_map(order_map)?;
    let buckets = or_ordr_learn::bc::TimelineBuckets::from_timelines(&corpus.timelines, player);
    let mapped = buckets.mapped_orders(&map);
    let unmapped = buckets.unmapped_orders(&map);
    println!(
        "replays={} orders={} rounds={} mapped_orders={} unmapped_orders={} window={bucket_window}",
        buckets.replays,
        buckets.orders,
        buckets.buckets.len(),
        mapped.len(),
        unmapped.len()
    );
    let mut players: Vec<(&u8, &usize)> = buckets.players.iter().collect();
    players.sort_by(|a, b| b.1.cmp(a.1));
    let slots: Vec<String> = players
        .iter()
        .map(|(slot, count)| format!("{slot}:{count}"))
        .collect();
    println!("players(order counts): {}", slots.join(" "));
    println!("top orders:");
    for (order, count) in buckets.global.ranked.iter().take(20) {
        let share = *count as f64 / buckets.orders.max(1) as f64;
        let action = map.lookup(order).unwrap_or_else(|| "-".to_owned());
        println!("  {count:>7}  {share:.4}  {order:<6} {action}");
    }
    println!("rounds:");
    for (round, bucket) in &buckets.buckets {
        let top: Vec<String> = bucket
            .ranked
            .iter()
            .take(4)
            .map(|(order, count)| format!("{order}x{count}"))
            .collect();
        println!("  r{round:<3} orders={:<6} {}", bucket.total, top.join(" "));
    }
    if let Some(path) = out {
        let payload = serde_json::json!({
            "command": "replay-timeline",
            "replays": buckets.replays,
            "orders": buckets.orders,
            "player": player,
            "bucket_window": bucket_window,
            "mapped_orders": mapped,
            "unmapped_orders": unmapped,
            "rounds": buckets
                .buckets
                .iter()
                .map(|(round, bucket)| serde_json::json!({
                    "round": round,
                    "orders": bucket.total,
                    "ranked": bucket.ranked,
                    "breadth": bucket.breadth,
                    "sequence": bucket.sequence,
                }))
                .collect::<Vec<_>>(),
        });
        std::fs::write(path, serde_json::to_vec_pretty(&payload)?)?;
        println!("wrote the timeline profile to {}", path.display());
    }
    Ok(())
}

pub(crate) struct BcRequest<'a> {
    pub(crate) replays: &'a Path,
    pub(crate) player: Option<u8>,
    pub(crate) order_map: Option<&'a Path>,
    pub(crate) difficulty: &'a str,
    pub(crate) mode: &'a str,
    pub(crate) seed_start: u64,
    pub(crate) episodes: usize,
    pub(crate) epochs: usize,
    pub(crate) lr: f64,
    pub(crate) max_steps: usize,
    pub(crate) max_decisions: usize,
    pub(crate) bucket_window: u32,
    pub(crate) weight_decay: f64,
    /// `count`, `replay` or `sequence`: what ranks a round's orders into the label preference.
    pub(crate) bucket_ranking: &'a str,
    pub(crate) backend: &'a str,
    pub(crate) allow_open_gates: bool,
    pub(crate) out: &'a Path,
    pub(crate) report: Option<&'a Path>,
    /// Export the clone's play-through as a `train-mlp --bc-dataset` file.
    pub(crate) dump_mlp_dataset: Option<&'a Path>,
}

pub(crate) fn run_train_bc(request: BcRequest<'_>) -> Result<(), Box<dyn Error>> {
    let BcRequest {
        replays,
        player,
        order_map,
        difficulty,
        mode,
        seed_start,
        episodes,
        epochs,
        lr,
        max_steps,
        max_decisions,
        bucket_window,
        weight_decay,
        bucket_ranking,
        backend,
        allow_open_gates,
        out,
        report,
        dump_mlp_dataset,
    } = request;
    require_backend(backend)?;
    let difficulty = parse_difficulty(difficulty)?;
    require_mode(mode)?;
    if episodes == 0 {
        return Err("--episodes must be greater than zero".into());
    }
    if epochs == 0 {
        return Err("--epochs must be greater than zero".into());
    }
    if max_decisions == 0 {
        return Err("--max-decisions must be greater than zero".into());
    }
    if !(lr.is_finite() && lr > 0.0) {
        return Err("--lr must be a positive finite number".into());
    }
    if !(0.0..1.0).contains(&weight_decay) {
        return Err("--weight-decay must be in [0, 1)".into());
    }
    let Some(bucket_ranking) = or_ordr_learn::bc::BucketRanking::parse(bucket_ranking) else {
        return Err(format!(
            "--bucket-ranking {bucket_ranking:?} is not one of count, replay, sequence"
        )
        .into());
    };
    let seeds: Vec<u64> = (seed_start..seed_start + episodes as u64).collect();
    // The same seed rule `train` carries: a BC rollout drives the simulator, so it may only touch
    // the train split and never a contaminated range.
    or_ordr_learn::curriculum::validate_seeds(
        &seeds,
        Some(&or_ordr_learn::curriculum::TRAIN_SPLIT),
    )
    .map_err(|error| format!("BC seeds rejected: {error}"))?;
    // The fidelity gate is unconditional for training and promotion. `train-bc` may also run as a
    // labelled diagnostic with `--allow-open-gates`: the supervision is then the replay orders read
    // through an incomplete simulator, so the numbers describe the pipeline and not the map, and
    // every artefact of the run says so. Without the flag a family gap stays a hard refusal.
    let open_gaps: Vec<&'static str> = if allow_open_gates {
        let gaps =
            or_ordr_core::audit::family_gaps_for(difficulty, or_ordr_core::audit::Mode::Off);
        if !gaps.is_empty() {
            eprintln!(
                "warning: DIAGNOSTIC ONLY -- running with {} open fidelity family(ies) ({}): the \
                 replay orders are supervised against an incomplete simulator, so every number \
                 below describes the pipeline and not the map, and the checkpoint is not \
                 promotion evidence",
                gaps.len(),
                gaps.join(", ")
            );
        }
        gaps
    } else {
        require_family_gaps(difficulty)?;
        Vec::new()
    };
    let corpus = load_replay_corpus(replays)?;
    for (file, error) in &corpus.failures {
        eprintln!("skip {file}: {error}");
    }
    if corpus.timelines.is_empty() {
        return Err("no replay could be parsed: nothing to clone".into());
    }
    let profile_requested = order_config_with_mode(difficulty, seed_start, mode).profile;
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
    let config = or_ordr_learn::bc::BcConfig {
        epochs,
        learning_rate: lr,
        seeds: seeds.clone(),
        max_steps,
        max_decisions,
        bucket_window,
        weight_decay,
        player,
        bucket_ranking,
        order_map: load_order_map(order_map)?,
    };
    // Zero start: every weight is learned from the replay orders, so no hand-written, encoded or
    // designer-chosen starting point enters the pipeline.
    let mut policy = LinearSoftmaxPolicy::new();
    let bc_report = match backend {
        "bandit" => {
            or_ordr_learn::bc::train_bc(&mut policy, &corpus.timelines, &config, |_seed| {
                BanditSim::new()
            })?
        }
        "ordr" => or_ordr_learn::bc::train_bc(&mut policy, &corpus.timelines, &config, |seed| {
            EpisodeEnv::new(order_config_with_mode(difficulty, seed, mode))
        })?,
        _ => unreachable!("require_backend validated the backend"),
    };
    for epoch in &bc_report.epochs {
        println!(
            "epoch {}: decisions={} labelled={} unlabelled={} mean_nll={:.6} p_target={:.4} \
             accuracy={:.4} clears={} |w|={:.4}",
            epoch.epoch,
            epoch.decisions,
            epoch.labelled,
            epoch.unlabelled,
            epoch.mean_nll,
            epoch.mean_target_probability,
            epoch.accuracy,
            epoch.clears,
            epoch.param_l2
        );
        // Why the unlabelled decisions were unlabelled: without this a 1.4% label rate cannot be
        // attributed to the corpus, the round buckets, or the state the simulator offered.
        let drops = &epoch.label_drops;
        if drops.dropped() > 0 {
            println!(
                "  label drops: no_bucket={} bucket_without_mapped_order={} mapped_but_illegal_now={} \
                 (other_mapped_legal={} none_mapped_legal={}) buckets(round/neighbour/corpus)={}/{}/{} \
                 corpus_bucket_would_have_labelled={}",
                drops.no_bucket,
                drops.bucket_without_mapped_order,
                drops.mapped_but_illegal_now,
                drops.mapped_but_illegal_now_with_other_mapped_legal,
                drops.mapped_but_illegal_now_without_any_mapped_legal,
                drops.bucket_round,
                drops.bucket_neighbour,
                drops.bucket_corpus,
                drops.corpus_bucket_would_have_labelled
            );
            // Where in the map the drops sit, against how many decisions that round took: a round
            // that lost every decision and one that lost a tenth of them read the same in the row
            // above. The rawcode row then names what the round asked for and the state refused, so
            // the next run does not need a rebuilt harness to say which shop row was the wall.
            println!("  drops by round: {}", drops.round_summary());
        }
    }
    std::fs::write(out, policy.to_json()?)?;
    println!(
        "bc cloned {} replays / {} orders ({} rounds) on {} {} seeds for {} epochs -> {}",
        bc_report.replays,
        bc_report.orders,
        bc_report.rounds,
        difficulty.stage_label(),
        seeds.len(),
        epochs,
        out.display()
    );
    println!("label ranking: {}", bucket_ranking.as_str());
    println!("mapped orders: {:?}", bc_report.mapped_orders);
    if !bc_report.unmapped_orders.is_empty() {
        let mut unmapped: Vec<(&String, &usize)> = bc_report.unmapped_orders.iter().collect();
        unmapped.sort_by(|a, b| b.1.cmp(a.1));
        let rows: Vec<String> = unmapped
            .iter()
            .take(12)
            .map(|(order, count)| format!("{order}x{count}"))
            .collect();
        println!(
            "unmapped orders (cover them with --order-map): {}",
            rows.join(" ")
        );
    }
    if let Some(path) = report {
        std::fs::write(path, serde_json::to_vec_pretty(&bc_report)?)?;
        println!("wrote the BC report to {}", path.display());
    }
    // The bridge to the neural lane: play the finished clone out on the same seeds and export the
    // sequence it drove in `train-mlp --bc-dataset` shape. Nothing is retrained here -- the tokens
    // are what the clone does, and the `labels` mask keeps the decisions the corpus did not label
    // (the filler that had to play a round) out of the neural lane's objective.
    let mut dataset_export: Option<(usize, usize, usize)> = None;
    if let Some(path) = dump_mlp_dataset {
        let rollouts = match backend {
            "bandit" => or_ordr_learn::bc::collect_rollouts(
                &policy,
                &corpus.timelines,
                &config,
                |_seed| BanditSim::new(),
            )?,
            "ordr" => or_ordr_learn::bc::collect_rollouts(
                &policy,
                &corpus.timelines,
                &config,
                |seed| EpisodeEnv::new(order_config_with_mode(difficulty, seed, mode)),
            )?,
            _ => unreachable!("require_backend validated the backend"),
        };
        let logs: Vec<or_ordr_mlp::ActionLog> = rollouts
            .iter()
            .map(|roll| or_ordr_mlp::ActionLog {
                difficulty: difficulty.stage_label().to_owned(),
                mode: mode.to_owned(),
                seed: roll.seed,
                actions: roll.actions.clone(),
                labels: Some(roll.labelled.clone()),
            })
            .collect();
        or_ordr_mlp::write_action_log(path, &logs)?;
        let decisions: usize = rollouts.iter().map(|roll| roll.actions.len()).sum();
        let labels: usize = rollouts.iter().map(|roll| roll.label_count()).sum();
        let clears: usize = rollouts.iter().map(|roll| roll.clears).sum();
        println!(
            "mlp dataset: {} episode(s), {} decision(s), {} replay label(s) ({:.1}%), mode {mode} \
             -> {}",
            rollouts.len(),
            decisions,
            labels,
            if decisions == 0 {
                0.0
            } else {
                labels as f64 / decisions as f64 * 100.0
            },
            path.display()
        );
        if rollouts.len() < seeds.len() {
            println!(
                "mlp dataset: {} of {} seed(s) produced no decision and were left out",
                seeds.len() - rollouts.len(),
                seeds.len()
            );
        }
        println!(
            "mlp dataset: {} clear(s) in the exported play-through; warm-start with `train-mlp \
             --bc-dataset {} --mode {mode}`",
            clears,
            path.display()
        );
        dataset_export = Some((rollouts.len(), decisions, labels));
    }
    let mut summary = serde_json::json!({
        "command": "train-bc",
        "difficulty_id": difficulty as u8,
        "epochs": epochs,
        "seeds": seeds.len(),
        "labelled": bc_report.labelled(),
        "diagnostic_only": !open_gaps.is_empty(),
        "open_gates": open_gaps,
        "note": "behaviour cloning is not promotion evidence: score the checkpoint on the holdout",
    });
    if let Some((exported, decisions, labels)) = dataset_export {
        summary["mlp_dataset"] = serde_json::json!({
            "episodes": exported,
            "decisions": decisions,
            "labels": labels,
        });
    }
    println!("summary {summary}");
    Ok(())
}

pub(crate) struct BcFtRequest<'a> {
    pub(crate) checkpoint: &'a Path,
    pub(crate) difficulty: &'a str,
    pub(crate) mode: &'a str,
    pub(crate) seed_start: u64,
    pub(crate) episodes: usize,
    pub(crate) passes: usize,
    pub(crate) lr: f64,
    pub(crate) discount: f64,
    pub(crate) baseline: &'a str,
    pub(crate) advantage_scale: &'a str,
    pub(crate) max_steps: usize,
    pub(crate) threads: usize,
    pub(crate) memory_budget_gb: u64,
    pub(crate) backend: &'a str,
    pub(crate) prior_log: Option<&'a Path>,
    pub(crate) out: &'a Path,
}

pub(crate) fn run_train_bc_ft(request: BcFtRequest<'_>) -> Result<(), Box<dyn Error>> {
    let BcFtRequest {
        checkpoint,
        difficulty,
        mode,
        seed_start,
        episodes,
        passes,
        lr,
        discount,
        baseline,
        advantage_scale,
        max_steps,
        threads,
        memory_budget_gb,
        backend,
        prior_log,
        out,
    } = request;
    require_backend(backend)?;
    let difficulty = parse_difficulty(difficulty)?;
    require_mode(mode)?;
    if episodes == 0 {
        return Err("--episodes must be greater than zero".into());
    }
    if passes == 0 {
        return Err("--passes must be greater than zero".into());
    }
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
    let decision = or_ordr_learn::require_ordered_start(difficulty, prior_lines.as_deref(), false)?;
    if decision.unordered {
        eprintln!("{}", or_ordr_learn::UNORDERED_WARNING);
    }
    let seeds: Vec<u64> = (seed_start..seed_start + episodes as u64).collect();
    or_ordr_learn::curriculum::validate_seeds(
        &seeds,
        Some(&or_ordr_learn::curriculum::TRAIN_SPLIT),
    )
    .map_err(|error| format!("train seeds rejected: {error}"))?;
    require_family_gaps(difficulty)?;
    // The fine-tune continues from the clone. `TrainSpec::initial_mean` stays `None`: it is the CEM
    // search's starting mean, and REINFORCE does not read it. The reward contract is unchanged, so
    // `run_training_capped` still refuses anything but the map's win/loss.
    let mut policy = LinearSoftmaxPolicy::from_json(&std::fs::read_to_string(checkpoint)?)?;
    let started_l2 = policy
        .weights
        .iter()
        .map(|weight| weight * weight)
        .sum::<f64>()
        .sqrt();
    println!(
        "bc fine-tune start: |w|={started_l2:.4} from {}",
        checkpoint.display()
    );
    let spec = TrainSpec {
        difficulty,
        seeds,
        passes,
        max_steps,
        initial_mean: None,
        config: ReinforceConfig {
            learning_rate: lr,
            discount,
            baseline,
            advantage_scale,
            ..ReinforceConfig::default()
        },
    };
    let (threads, available) = resolve_threads(threads)?;
    let pool = training_pool(threads)?;
    eprintln!("threads: {threads} of {available}");
    let reports = pool.install(|| match backend {
        "bandit" => {
            let make = |_seed: u64| BanditSim::new();
            run_training_capped(&mut policy, &spec, memory_budget_gb, make)
        }
        "ordr" => {
            let make = |seed: u64| EpisodeEnv::new(order_config_with_mode(difficulty, seed, mode));
            run_training_capped(&mut policy, &spec, memory_budget_gb, make)
        }
        _ => unreachable!("require_backend validated the backend"),
    })?;
    for report in &reports {
        println!(
            "pass {}: chunks={} used={} truncated={} grad_l2={:.6} |w|={:.4} delta_l2={:.6} \
             baseline={:?} scale={:?} mean_rounds={:.2} clears={}",
            report.pass,
            report.chunks,
            report.update.n_used,
            report.update.n_truncated_excluded,
            report.update.grad_l2,
            report.update.param_l2,
            report.update.param_delta_l2,
            report.update.baseline,
            report.update.advantage_scale,
            report.mean_rounds,
            report.clears
        );
    }
    std::fs::write(out, policy.to_json()?)?;
    let final_l2 = policy
        .weights
        .iter()
        .map(|weight| weight * weight)
        .sum::<f64>()
        .sqrt();
    println!(
        "bc fine-tuned {} on {} seeds ({} passes) -> {}",
        difficulty.stage_label(),
        spec.seeds.len(),
        passes,
        out.display()
    );
    println!(
        "summary {}",
        serde_json::json!({
            "command": "train-bc-ft",
            "difficulty_id": difficulty as u8,
            "unordered": decision.unordered,
            "started_l2": started_l2,
            "final_l2": final_l2,
        })
    );
    Ok(())
}
