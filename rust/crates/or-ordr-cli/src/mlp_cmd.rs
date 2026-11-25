//! `train-mlp` and `eval-mlp`: the neural lane (PPO on a Burn MLP, GPU updates when one answers).

use std::error::Error;
use std::io::Write;
use std::path::{Path, PathBuf};

use or_ordr_core::env::EpisodeEnv;
use or_ordr_learn::bc::{
    army_order_label, OrderMap, ReplayOrder, ReplayTimeline, TimelineBuckets,
    DEFAULT_ADVANCE_RESERVE, DEFAULT_BUCKET_WINDOW,
};
use or_ordr_learn::DifficultyLabel;
use or_ordr_mlp::{
    load_action_log, resolve_device, run_eval as run_eval_mlp, train_bc, train_ppo,
    train_replay_dagger, write_action_log, ActionLog, BcConfig, Checkpoint as MlpCheckpoint,
    DeviceRequest, EvalSpec as MlpEvalSpec, MlpTrainSpec, PpoConfig, ReplayDaggerConfig,
    SelectionSpec, TrainOutcome,
};

use crate::common::{
    order_config_with_mode, parse_difficulty, read_prior_log, require_backend, require_family_gaps,
    require_mode, resolve_threads, training_pool,
};

pub(crate) struct MlpTrainArgs<'a> {
    pub(crate) difficulty: &'a str,
    pub(crate) mode: &'a str,
    pub(crate) seed_start: u64,
    pub(crate) episodes: usize,
    pub(crate) seed_bands: Option<&'a str>,
    pub(crate) updates: usize,
    pub(crate) episodes_per_update: usize,
    pub(crate) device: &'a str,
    pub(crate) lr: f64,
    pub(crate) value_lr: f64,
    pub(crate) value_warmup_updates: usize,
    /// PPO's KL valve on one update; `0` runs every epoch of every update.
    pub(crate) target_kl: f64,
    pub(crate) clip: f64,
    pub(crate) epochs: usize,
    pub(crate) minibatch: usize,
    pub(crate) value_coef: f64,
    pub(crate) entropy_coef: f64,
    pub(crate) max_steps: usize,
    pub(crate) threads: usize,
    pub(crate) bc_dataset: Option<&'a Path>,
    pub(crate) replay_bc: Option<&'a Path>,
    pub(crate) combo_csv: Option<&'a Path>,
    pub(crate) replay_bc_power: f64,
    pub(crate) replay_bc_tf: f64,
    pub(crate) bc_epochs: usize,
    pub(crate) bc_lr: f64,
    pub(crate) gae_lambda: f64,
    pub(crate) sample_temp: f32,
    pub(crate) sample_temp_end: f32,
    pub(crate) sil_top_k: usize,
    pub(crate) sil_steps: usize,
    pub(crate) grpo_group: usize,
    pub(crate) no_grade_truncated: bool,
    pub(crate) init_logit_scale: f32,
    pub(crate) min_qout_norm: f32,
    pub(crate) max_qout_norm: f32,
    pub(crate) flat_defeat_on_win: bool,
    pub(crate) leaky_win_reward: f64,
    pub(crate) init: Option<&'a Path>,
    pub(crate) out: &'a Path,
    pub(crate) best_seeds: usize,
    pub(crate) best_seed_start: u64,
    pub(crate) best_every: usize,
    pub(crate) best_sample_passes: usize,
    pub(crate) save_every: usize,
    pub(crate) confirm_seed_start: u64,
    pub(crate) confirm_seeds: usize,
    pub(crate) overlap_rollouts: bool,
    pub(crate) best_out: Option<&'a Path>,
    pub(crate) prior_log: Option<&'a Path>,
    pub(crate) dump_actions: Option<&'a Path>,
    pub(crate) allow_open_gates: bool,
}

/// `train-mlp`: PPO (with an optional BC warm start) on the neural lane.
///
/// Every gate the linear `train` runs runs here too, in the same order: the simulator must be
/// runnable, the seeds must be the train split, the difficulty must be fully implemented, and the
/// ordering rule must be satisfied by a prior holdout log. The only difference is the model and the
/// optimiser.
///
/// Two things the lane did not do before, and why it does now (run #44296388841, 2026-11-18):
///
/// * It scores its own argmax policy on the model-selection band while it trains (`--best-seeds`,
///   `--best-seed-start`, `--best-every`) and writes the best-scoring weights to `--out`, keeping the
///   last update's beside it as `-final`. The run that lost 6/20 clears to 1/20 wrote only its last
///   update, so the policy it started from was gone by the time anyone looked.
/// * It moves in smaller steps: `--lr` defaults to `1e-4` and `--target-kl` cuts an update short once
///   the policy has moved past its valve, because ~150 Adam steps at `3e-4` took `|θ|` 13% further in
///   20 updates and broke the greedy read.
///
/// And two things it does for the job that runs it: each update's line and each selection score are
/// printed and flushed as they happen (a four-hour run piped through Windows `Tee-Object` used to
/// print nothing until the end, so a cancelled job's log held no progress at all), and every new best
/// is written to `<stem>-best.json` the moment it is scored, so the workflow's timeout can cost the
/// run its last updates but never the best policy it found.
pub(crate) fn run_train_mlp(args: MlpTrainArgs<'_>) -> Result<(), Box<dyn Error>> {
    let MlpTrainArgs {
        difficulty,
        mode,
        seed_start,
        episodes,
        seed_bands,
        updates,
        episodes_per_update,
        device,
        lr,
        value_lr,
        value_warmup_updates,
        target_kl,
        clip,
        epochs,
        minibatch,
        value_coef,
        entropy_coef,
        max_steps,
        threads,
        bc_dataset,
        replay_bc,
        combo_csv,
        replay_bc_power,
        replay_bc_tf,
        bc_epochs,
        bc_lr,
        gae_lambda,
        sample_temp,
        sample_temp_end,
        sil_top_k,
        sil_steps,
        grpo_group,
        no_grade_truncated,
        init_logit_scale,
        min_qout_norm,
        max_qout_norm,
        flat_defeat_on_win,
        leaky_win_reward,
        init,
        out,
        best_seeds,
        best_seed_start,
        best_every,
        best_sample_passes,
        save_every,
        confirm_seed_start,
        confirm_seeds,
        overlap_rollouts,
        best_out,
        prior_log,
        dump_actions,
        allow_open_gates,
    } = args;
    if seed_bands.is_none() && episodes == 0 {
        return Err("--episodes must be greater than zero".into());
    }
    if !(replay_bc_power.is_finite() && replay_bc_power >= 0.0) {
        return Err("--replay-bc-power must be a finite number >= 0".into());
    }
    if best_seeds > 0 && best_every == 0 {
        return Err("--best-every must be at least 1 update".into());
    }
    if !(value_lr.is_finite() && value_lr >= 0.0) {
        return Err("--value-lr must be a finite number >= 0 (0 uses --lr)".into());
    }
    let value_lr = if value_lr > 0.0 {
        Some(value_lr)
    } else {
        None
    };
    if !(target_kl.is_finite() && target_kl >= 0.0) {
        return Err("--target-kl must be a finite number >= 0 (0 disables the valve)".into());
    }
    let target_kl = if target_kl > 0.0 {
        Some(target_kl)
    } else {
        None
    };
    if !(sample_temp_end.is_finite() && sample_temp_end >= 0.0) {
        return Err(
            "--sample-temp-end must be a finite number >= 0 (0 disables annealing)".into(),
        );
    }
    let sample_temp_end = if sample_temp_end > 0.0 {
        Some(sample_temp_end)
    } else {
        None
    };
    require_backend("ordr")?;
    let request = DeviceRequest::parse(device)?;
    let resolved = resolve_device(request)?;
    let (threads, available) = resolve_threads(threads)?;
    let difficulty = parse_difficulty(difficulty)?;
    require_mode(mode, difficulty)?;
    let seeds: Vec<u64> = if let Some(spec_str) = seed_bands {
        let mut parsed = Vec::new();
        for part in spec_str.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            let (lo_s, hi_s) = part.split_once("..").ok_or_else(|| {
                format!("invalid --seed-bands segment {part:?}; expected START..END")
            })?;
            let lo: u64 = lo_s
                .trim()
                .parse()
                .map_err(|_| format!("invalid start seed in --seed-bands segment {part:?}"))?;
            let hi: u64 = hi_s
                .trim()
                .parse()
                .map_err(|_| format!("invalid end seed in --seed-bands segment {part:?}"))?;
            if hi <= lo {
                return Err(
                    format!("empty --seed-bands segment {part:?} (END must exceed START)").into(),
                );
            }
            parsed.extend(lo..hi);
        }
        if parsed.is_empty() {
            return Err("--seed-bands produced zero seeds".into());
        }
        parsed
    } else {
        (seed_start..seed_start + episodes as u64).collect()
    };
    or_ordr_learn::curriculum::validate_seeds(
        &seeds,
        Some(&or_ordr_learn::curriculum::TRAIN_SPLIT),
    )
    .map_err(|error| format!("train seeds rejected: {error}"))?;
    // The fidelity gate is unconditional for training and promotion, exactly as it is for `train`
    // and `train-bc`. `train-mlp` may also run as a labelled diagnostic with `--allow-open-gates`:
    // the rollout is then the map read through an incomplete simulator, so the numbers describe the
    // pipeline and not the map, and every artefact of the run says so. Without the flag a family gap
    // stays a hard refusal. This exists so the 3080 Ti GPU lane be pre-flighted end to end before
    // the spell layer closes the last families.
    let open_gaps: Vec<&'static str> = if allow_open_gates {
        let audit_mode = or_ordr_core::audit::Mode::from_token(mode)
            .unwrap_or(or_ordr_core::audit::Mode::Off);
        let gaps = or_ordr_core::audit::family_gaps_for(difficulty, audit_mode);
        if !gaps.is_empty() {
            eprintln!(
                "warning: DIAGNOSTIC ONLY -- training with {} open fidelity family(ies) ({}): the \
                 rollout drives an incomplete simulator, so every number below describes the \
                 pipeline and not the map, and the checkpoint is not promotion evidence",
                gaps.len(),
                gaps.join(", ")
            );
        }
        gaps
    } else {
        require_family_gaps(difficulty)?;
        Vec::new()
    };
    let prior_lines = read_prior_log(prior_log)?;
    let decision = or_ordr_learn::require_ordered_start(difficulty, prior_lines.as_deref(), false)?;
    if decision.unordered {
        eprintln!("{}", or_ordr_learn::UNORDERED_WARNING);
    }
    // The band a run scores itself on while it trains (the check band), and the band the emitted
    // checkpoint is scored on once more after the run (the confirm band). Each may sit inside the
    // model-selection split or inside the train split; a train-split band is removed from the train
    // seeds here, before anything trains, and the removal is printed, so a run cannot measure itself
    // on the seeds it trained on (`docs/design/2026-11-23-honest-eval-pipeline.md` 1-1, 1-2). The
    // holdout is never accepted: it is read once per promotion decision.
    let check_band: Option<std::ops::Range<u64>> = if best_seeds == 0 {
        None
    } else {
        Some(measurement_band("check (--best-seed-start/--best-seeds)", best_seed_start, best_seeds)?)
    };
    let confirm_band: Option<std::ops::Range<u64>> = if confirm_seeds == 0 {
        None
    } else {
        Some(measurement_band(
            "confirm (--confirm-seed-start/--confirm-seeds)",
            confirm_seed_start,
            confirm_seeds,
        )?)
    };
    if let (Some(check), Some(confirm)) = (&check_band, &confirm_band) {
        if check.start < confirm.end && confirm.start < check.end {
            return Err(format!(
                "the check band {check:?} and the confirm band {confirm:?} overlap: the confirm score \
                 has to come from seeds the best checkpoint was not chosen on"
            )
            .into());
        }
    }
    let selection = check_band.as_ref().map(|band| SelectionSpec {
        seed_start: band.start,
        episodes: best_seeds,
        every: best_every.max(1),
    });
    let seeds: Vec<u64> = {
        let before = seeds.len();
        let kept: Vec<u64> = seeds
            .into_iter()
            .filter(|seed| {
                !check_band.as_ref().is_some_and(|band| band.contains(seed))
                    && !confirm_band.as_ref().is_some_and(|band| band.contains(seed))
            })
            .collect();
        for (label, band) in [("check", &check_band), ("confirm", &confirm_band)] {
            if let Some(band) = band {
                println!(
                    "{label} band {}..{} ({} seeds): {}",
                    band.start,
                    band.end,
                    band.end - band.start,
                    if or_ordr_learn::curriculum::TRAIN_SPLIT.contains(&band.start) {
                        "inside the train split, excluded from the train seeds"
                    } else {
                        "model-selection split"
                    }
                );
            }
        }
        println!(
            "train seeds: {} of {} kept after excluding the measurement bands ({} removed)",
            kept.len(),
            before,
            before - kept.len()
        );
        if kept.is_empty() {
            return Err("no train seeds remain after excluding the check and confirm bands".into());
        }
        kept
    };
    let starting = match init {
        Some(path) => Some(MlpCheckpoint::load(path)?),
        None => None,
    };
    let init_unordered = starting
        .as_ref()
        .is_some_and(|ckpt| ckpt.provenance.unordered);
    let init_diagnostic_only = starting
        .as_ref()
        .is_some_and(|ckpt| ckpt.provenance.diagnostic_only);
    let effective_unordered = decision.unordered || init_unordered;
    let effective_diagnostic_only = !open_gaps.is_empty() || init_diagnostic_only;
    let pool = training_pool(threads)?;
    eprintln!(
        "threads: {threads} of {available}; device requested {} resolved {}",
        request.as_str(),
        resolved.as_str()
    );
    if let or_ordr_mlp::ResolvedDevice::Gpu { adapter } = &resolved {
        eprintln!("gpu: {adapter}");
    }

    // BC first, when asked: it is a warm start on the same architecture, so the PPO run then starts
    // from a policy that already puts mass on recorded actions.
    let mut current = starting;
    let mut bc_report = None;
    if let Some(dataset) = bc_dataset {
        let logs: Vec<ActionLog> = load_action_log(dataset)?;
        for log in &logs {
            or_ordr_learn::validate_train_seeds(&[log.seed])
                .map_err(|error| format!("{}: {error}", dataset.display()))?;
            // A log recorded under another episode mode holds tokens that mode made legal. Replaying
            // it here would refuse every such episode (the `isekai_gamble` rows an `off` mask never
            // offers), so the mismatch is a refusal with the fix in the message instead.
            if !log.mode.is_empty() && !log.mode.eq_ignore_ascii_case(mode) {
                return Err(format!(
                    "{}: an episode was recorded in mode {:?} but this run replays mode {:?}; \
                     re-run with --mode {}",
                    dataset.display(),
                    log.mode,
                    mode,
                    log.mode
                )
                .into());
            }
        }
        let config = BcConfig {
            learning_rate: bc_lr,
            epochs: bc_epochs,
            minibatch,
            ..BcConfig::default()
        };
        let (mut checkpoint, report) = train_bc(
            &logs,
            &config,
            &resolved,
            current.as_ref(),
            |seed| EpisodeEnv::new(order_config_with_mode(difficulty, seed, mode)),
        )?;
        // The clone's own record: which mode it replayed and which corpus it replayed. The PPO run
        // below inherits both, so the saved checkpoint can say where its warm start came from
        // without a reader having to hold the run's stdout.
        checkpoint.provenance.mode = mode.to_owned();
        checkpoint.provenance.bc_dataset = bc_dataset.map(|path| path.display().to_string());
        checkpoint.provenance.unordered = effective_unordered;
        checkpoint.provenance.diagnostic_only = effective_diagnostic_only;
        println!(
            "bc: {} episodes ({} skipped) / {} decision(s) ({} target, {} filler) / {} epochs, \
             ce {:.4} -> {:.4}, accuracy {:.3} -> {:.3} on {}",
            report.episodes,
            report.skipped_episodes,
            report.decisions,
            report.samples,
            report.filler,
            report.epochs,
            report.first_loss(),
            report.last_loss(),
            report.accuracy_by_epoch.first().copied().unwrap_or(f64::NAN),
            report.accuracy_by_epoch.last().copied().unwrap_or(f64::NAN),
            report.device
        );
        if report.skipped_episodes > 0 {
            eprintln!(
                "warning: {} episode(s) of {} were refused: a token was not legal at its \
                 decision on this build in mode {mode}",
                report.skipped_episodes,
                dataset.display()
            );
        }
        current = Some(checkpoint);
        bc_report = Some(report);
    }

    // Direct MLP Soft-Label Replay-DAgger warm start from `.w3g` replays (mutually compatible with
    // `--init` and `--bc-dataset`, runs before PPO).
    let mut replay_bc_report = None;
    if let Some(replay_path) = replay_bc {
        let order_map = build_full_order_map()?;
        let timelines = load_replay_timelines(replay_path, &order_map)?;
        let mut buckets = TimelineBuckets::from_timelines(&timelines, None);
        let coherent_plans = TimelineBuckets::build_coherent_plans(&timelines, &order_map, None);
        if let Some(csv_path) = combo_csv {
            let units_path = csv_path
                .parent()
                .unwrap_or_else(|| Path::new("."))
                .join("ord-units.csv");
            let (csv_plans, recipe_breadth) =
                or_ordr_learn::ReplayBuildPlanSet::from_combo_csv(csv_path, &units_path, 256)
                    .map_err(|e| format!("--combo-csv {}: {e}", csv_path.display()))?;
            let csv_plan_count = csv_plans.len();
            let csv_recipe_count = recipe_breadth.len();
            buckets.augment_fusion_breadth(&recipe_breadth);
            println!(
                "combo-csv loaded: {} unique unit-count-0 clear plan(s), {} ancestor fusion recipe(s) merged into corpus breadth from {}",
                csv_plan_count,
                csv_recipe_count,
                csv_path.display()
            );
        }
        let stats = buckets.matched_order_stats(&order_map);
        println!(
            "replay-bc corpus: {} trajectory(s), {} coherent_plan(s), {} orders ({} abilities/triggers, {} army), {} round(s); \
             mapped={} ({} events), fusions={} ({} events: ET={}/{} IM={}/{} TR={}/{} IF={}/{} YY={}/{}), \
             traits={} ({} events), navi={} ({} events), unmapped={} ({} events)",
            buckets.replays,
            coherent_plans.len(),
            buckets.orders,
            buckets.ability_orders,
            buckets.army_orders,
            buckets.buckets.len(),
            stats.mapped_distinct,
            stats.mapped_events,
            stats.fusion_distinct,
            stats.fusion_events,
            stats.et_distinct,
            stats.et_events,
            stats.im_distinct,
            stats.im_events,
            stats.tr_distinct,
            stats.tr_events,
            stats.if_distinct,
            stats.if_events,
            stats.yy_distinct,
            stats.yy_events,
            stats.trait_distinct,
            stats.trait_events,
            stats.navi_distinct,
            stats.navi_events,
            stats.unmapped_distinct,
            stats.unmapped_events,
        );
        let _ = std::io::stdout().flush();
        let dagger_config = ReplayDaggerConfig {
            epochs: bc_epochs,
            minibatch,
            learning_rate: bc_lr,
            max_steps,
            teacher_force_prob: replay_bc_tf,
            ..ReplayDaggerConfig::default()
        };
        let (mut checkpoint, report) = train_replay_dagger(
            &seeds,
            &dagger_config,
            &pool,
            &resolved,
            current.as_ref(),
            |seed| EpisodeEnv::new(order_config_with_mode(difficulty, seed, mode)),
            |observation, legal| {
                buckets.soft_primary_or_advance_for_mode(
                    observation,
                    &order_map,
                    legal,
                    DEFAULT_BUCKET_WINDOW,
                    replay_bc_power,
                    DEFAULT_ADVANCE_RESERVE,
                    mode,
                )
            },
        )?;
        checkpoint.provenance.difficulty = difficulty.stage_label().to_owned();
        checkpoint.provenance.mode = mode.to_owned();
        checkpoint.provenance.seed_start = seed_start;
        checkpoint.provenance.bc_dataset = Some(replay_path.display().to_string());
        checkpoint.provenance.init_checkpoint = init.map(|path| path.display().to_string());
        checkpoint.provenance.unordered = effective_unordered;
        checkpoint.provenance.diagnostic_only = effective_diagnostic_only;
        for ep in &report.epochs {
            println!(
                "replay-bc epoch {:>2}: decisions={} labelled={} mean_rounds={:.1} wins={} clears0={} mean_loss={:.4}",
                ep.epoch,
                ep.decisions,
                ep.labelled,
                ep.mean_rounds,
                ep.wins,
                ep.clears0,
                ep.mean_loss
            );
        }
        println!(
            "replay-bc final-eval: mean_rounds={:.1} wins={} clears0={} -> selected post-epoch {}",
            report.final_mean_rounds,
            report.final_wins,
            report.final_clears0,
            report.best_epoch,
        );
        let _ = std::io::stdout().flush();
        current = Some(checkpoint);
        replay_bc_report = Some(report);
    }

    // Allow saving a pure BC / Replay-DAgger warm-start checkpoint without PPO when `--updates 0`
    // is requested alongside a warm start; without a warm start, `train_ppo` still enforces
    // `--updates >= 1`.
    if updates == 0 && (replay_bc_report.is_some() || bc_report.is_some()) {
        let emitted = current
            .as_ref()
            .expect("warm start produced a checkpoint");
        emitted.save_atomic(out)?;
        let device_label = replay_bc_report
            .as_ref()
            .map(|r| r.device.as_str())
            .or_else(|| bc_report.as_ref().map(|r| r.device.as_str()))
            .unwrap_or_else(|| resolved.as_str());
        if let Some(path) = dump_actions {
            dump_policy_actions(
                emitted,
                difficulty,
                mode,
                seed_start,
                episodes,
                max_steps,
                &pool,
                device_label,
                path,
            )?;
        }
        println!(
            "saved warm-start mlp checkpoint (0 PPO updates) -> {}",
            out.display()
        );
        let mut summary = serde_json::json!({
            "command": "train-mlp",
            "difficulty_id": difficulty as u8,
            "device": device_label,
            "updates": 0,
            "unordered": decision.unordered,
            "diagnostic_only": !open_gaps.is_empty(),
            "open_gates": open_gaps,
        });
        if let Some(bc) = &bc_report {
            summary["bc_warm_start"] = serde_json::json!({
                "dataset": bc_dataset.map(|path| path.display().to_string()),
                "episodes": bc.episodes,
                "skipped_episodes": bc.skipped_episodes,
                "target_decisions": bc.samples,
                "filler_decisions": bc.filler,
                "epochs": bc.epochs,
                "ce_first": bc.first_loss(),
                "ce_last": bc.last_loss(),
            });
        }
        if let Some(rbc) = &replay_bc_report {
            summary["replay_bc_warm_start"] = serde_json::json!({
                "replays": replay_bc.map(|path| path.display().to_string()),
                "power": replay_bc_power,
                "teacher_force_prob": replay_bc_tf,
                "epochs": rbc.epochs.len(),
                "loss_first": rbc.first_loss(),
                "loss_last": rbc.last_loss(),
            });
        }
        println!("summary {summary}");
        let _ = std::io::stdout().flush();
        return Ok(());
    }

    let spec = MlpTrainSpec {
        difficulty,
        mode: mode.to_owned(),
        seeds: seeds.clone(),
        episodes_per_update,
        updates,
        max_steps,
        diagnostic_only: !open_gaps.is_empty(),
        selection,
    };
    let config = PpoConfig {
        learning_rate: lr,
        value_lr,
        value_warmup_updates,
        clip,
        epochs,
        minibatch,
        value_coef,
        entropy_coef,
        target_kl,
        gae_lambda,
        grade_truncated: !no_grade_truncated,
        sample_temp,
        sample_temp_end,
        sil_top_k,
        sil_steps,
        grpo_group,
        overlap_rollouts,
        init_logit_scale,
        min_qout_norm,
        max_qout_norm,
        flat_defeat_on_win,
        leaky_win_reward,
        best_sample_passes,
        save_every,
        ..PpoConfig::default()
    };
    // Where a best score goes, decided before the run starts: the run hands each new best over as it
    // is scored (`TrainHooks::on_best`), so the file exists even when the job is killed at its
    // timeout. `--best-out` names it when given; otherwise it lands beside `--out` as `-best`.
    let best_path = match best_out {
        Some(path) => path.to_path_buf(),
        None => sibling_path(out, "-best"),
    };
    // `--init` is the one thing the crate cannot see: the run was handed a file, and the file's own
    // provenance (its difficulty, its mode, its clone) is not the same as this run's. It goes on
    // every file this run writes — the mid-run best included — because all of them have that
    // starting point in their lineage.
    let init_path = init.map(|path| path.display().to_string());
    // The run's own log, written as it happens. `train-mlp` is a four-hour job on a Windows box whose
    // stdout goes through `Tee-Object`, and a run that printed its updates only at the end left a
    // cancelled job with nothing in its log at all: no progress line, and no file holding the best
    // policy it had found. Each line is flushed as it is written so the tee sees it immediately.
    let TrainOutcome {
        final_checkpoint,
        best,
        report,
    } = {
        let mut on_update = |update: &or_ordr_mlp::PpoUpdateReport| {
            // The line, value_ev included (design doc 3), is `PpoUpdateReport::log_line`.
            println!("{}", update.log_line());
            let _ = std::io::stdout().flush();
        };
        let mut on_selection = |score: &or_ordr_mlp::PpoSelectionReport| {
            // Every score carries its 95% Wilson interval: a clear count on a band of this map is a
            // binomial draw, and a number printed without its spread invites choosing luck (1-3).
            println!("{}", score.log_line());
            let _ = std::io::stdout().flush();
        };
        let mut on_best = |best: &or_ordr_mlp::BestSelection| {
            let mut checkpoint = best.checkpoint.clone();
            checkpoint.provenance.init_checkpoint = init_path.clone();
            checkpoint.provenance.unordered |= effective_unordered;
            checkpoint.provenance.diagnostic_only |= effective_diagnostic_only;
            // Atomic on purpose: this file is written while the run is still going, and the reason it is
            // written is that the run may be killed. A half-written checkpoint would be worse than none.
            match checkpoint.save_atomic(&best_path) {
                Ok(()) => println!(
                    "best saved: update {} clears={}/{} wins={}/{} mean_rounds={:.1} -> {}",
                    best.update,
                    best.score.clears,
                    best.score.episodes,
                    best.score.wins,
                    best.score.episodes,
                    best.score.mean_rounds,
                    best_path.display()
                ),
                // Not fatal: the run keeps training and the save at the end tries again with the error
                // propagated. Losing the mid-run copy is exactly what the end-of-run write is for.
                Err(error) => eprintln!(
                    "warning: could not write the best checkpoint {} while training: {error}",
                    best_path.display()
                ),
            }
            let _ = std::io::stdout().flush();
        };
        let mut on_snapshot = |update: usize, snap: &MlpCheckpoint| {
            let mut checkpoint = snap.clone();
            checkpoint.provenance.init_checkpoint = init_path.clone();
            checkpoint.provenance.unordered |= effective_unordered;
            checkpoint.provenance.diagnostic_only |= effective_diagnostic_only;
            let snap_path = sibling_path(out, &format!("-u{update:04}"));
            match checkpoint.save_atomic(&snap_path) {
                Ok(()) => println!(
                    "snapshot saved: update {update} -> {}",
                    snap_path.display()
                ),
                Err(error) => eprintln!(
                    "warning: could not write snapshot {} at update {update}: {error}",
                    snap_path.display()
                ),
            }
            let _ = std::io::stdout().flush();
        };
        let mut hooks = or_ordr_mlp::TrainHooks {
            on_update: Some(&mut on_update),
            on_selection: Some(&mut on_selection),
            on_best: Some(&mut on_best),
            on_snapshot: Some(&mut on_snapshot),
        };
        train_ppo(
            &spec,
            &config,
            &pool,
            &resolved,
            current.as_ref(),
            &mut hooks,
            |seed| EpisodeEnv::new(order_config_with_mode(difficulty, seed, mode)),
        )?
    };
    let mut final_checkpoint = final_checkpoint;
    final_checkpoint.provenance.init_checkpoint = init_path.clone();
    final_checkpoint.provenance.unordered |= effective_unordered;
    final_checkpoint.provenance.diagnostic_only |= effective_diagnostic_only;
    let best = best.map(|mut best| {
        best.checkpoint.provenance.init_checkpoint = init_path.clone();
        best.checkpoint.provenance.unordered |= effective_unordered;
        best.checkpoint.provenance.diagnostic_only |= effective_diagnostic_only;
        best
    });
    // Which weights `<out>` holds: the run's best score when it measured one, and the last update's
    // beside it as `-final`. The failure this lane is recovering from is a run that wrote a degraded
    // last update over a policy that still cleared 6/20 (run #44296388841); with the best score
    // scored before the first update, a run can no longer emit anything worse than what it was handed.
    let last_update = report.updates.len();
    let emitted: &MlpCheckpoint = match &best {
        Some(best) => &best.checkpoint,
        None => &final_checkpoint,
    };
    emitted.save_atomic(out)?;
    let final_path = match &best {
        Some(best) if best.update != last_update => {
            let path = sibling_path(out, "-final");
            final_checkpoint.save_atomic(&path)?;
            Some(path)
        }
        _ => None,
    };
    match (&best, &final_path) {
        (Some(best), Some(final_path)) => println!(
            "emitted: the best-scoring weights (update {} of {}) -> {}; the last update's -> {}",
            best.update,
            last_update,
            out.display(),
            final_path.display()
        ),
        (Some(best), None) => println!(
            "emitted: the last update ({}), which is also the best score -> {}",
            best.update,
            out.display()
        ),
        (None, _) => {}
    }
    let _ = std::io::stdout().flush();
    if let Some(best) = &best {
        // The same file the run has been keeping current since its first score: written once more so
        // an I/O failure the hook could only warn about is an error here, and so `<out>` and
        // `<stem>-best.json` cannot describe different weights when the run ends.
        if best_path != out {
            best.checkpoint.save_atomic(&best_path)?;
        }
        let (band_start, band_end) = check_band
            .as_ref()
            .map(|band| (band.start, band.end - 1))
            .unwrap_or((0, 0));
        let mode_label = if best_sample_passes > 0 {
            format!("argmax+{best_sample_passes}xSample")
        } else {
            "argmax".to_owned()
        };
        println!(
            "best: update {} {} clears={}/{} wins={}/{} mean_rounds={:.1} (seeds {}..={}) -> {}",
            best.update,
            mode_label,
            best.score.clears,
            best.score.episodes,
            best.score.wins,
            best.score.episodes,
            best.score.mean_rounds,
            band_start,
            band_end,
            best_path.display()
        );
    } else {
        println!("best: none measured (--best-seeds 0): the last update's weights are all this run has");
    }
    let _ = std::io::stdout().flush();
    // The emitted weights were chosen as the best of several check scores, so that score is biased
    // upward. Scored once more on a band they were not chosen on, the number reads without that bias
    // (`docs/design/2026-11-23-honest-eval-pipeline.md` 1-2).
    let confirm = match &confirm_band {
        Some(band) => {
            let score = or_ordr_mlp::score_argmax_band(
                &emitted.params,
                band.start,
                confirm_seeds,
                max_steps,
                &pool,
                &|seed| EpisodeEnv::new(order_config_with_mode(difficulty, seed, mode)),
            )?;
            println!(
                "confirm: emitted update {} argmax clears={} wins={}/{} mean_rounds={:.1} (seeds {}..={})",
                match &best {
                    Some(best) => best.update,
                    None => last_update,
                },
                clears_with_interval(score.clears, score.episodes),
                score.wins,
                score.episodes,
                score.mean_rounds,
                band.start,
                band.end - 1
            );
            let _ = std::io::stdout().flush();
            Some((band.clone(), score))
        }
        None => None,
    };
    let confirm_final = match (&confirm_band, &final_path) {
        (Some(band), Some(_)) => {
            let score = or_ordr_mlp::score_argmax_band(
                &final_checkpoint.params,
                band.start,
                confirm_seeds,
                max_steps,
                &pool,
                &|seed| EpisodeEnv::new(order_config_with_mode(difficulty, seed, mode)),
            )?;
            println!(
                "confirm (final): update {} argmax clears={} wins={}/{} mean_rounds={:.1} (seeds {}..={})",
                last_update,
                clears_with_interval(score.clears, score.episodes),
                score.wins,
                score.episodes,
                score.mean_rounds,
                band.start,
                band.end - 1
            );
            let _ = std::io::stdout().flush();
            Some((band.clone(), score))
        }
        _ => None,
    };
    if let Some(path) = dump_actions {
        dump_policy_actions(
            emitted,
            difficulty,
            mode,
            seed_start,
            episodes,
            max_steps,
            &pool,
            report.device.as_str(),
            path,
        )?;
    }
    println!(
        "trained mlp on {} train seeds ({} updates, {} episode(s)/update, step cap {}) -> {}",
        seeds.len(),
        updates,
        episodes_per_update,
        max_steps,
        out.display()
    );
    println!("training device: {}", report.device);
    if let Some(bc) = &bc_report {
        println!(
            "bc warm start: {} target decision(s) ({} filler, {} episode(s) skipped), ce {:.4} -> \
             {:.4}",
            bc.samples,
            bc.filler,
            bc.skipped_episodes,
            bc.first_loss(),
            bc.last_loss()
        );
    }
    if let Some(rbc) = &replay_bc_report {
        println!(
            "replay-bc warm start: {} epoch(s), soft ce {:.4} -> {:.4}",
            rbc.epochs.len(),
            rbc.first_loss(),
            rbc.last_loss()
        );
    }
    // How the checkpoint came to be is part of the run's evidence: a summary that says nothing about
    // the warm start cannot tell a PPO run from nothing apart from one that began on the clone's
    // play-through (which is the whole point of `train-bc-then-mlp`).
    let mut summary = serde_json::json!({
        "command": "train-mlp",
        "difficulty_id": difficulty as u8,
        "device": report.device,
        "updates": report.updates.len(),
        "final_win_rate": report.final_win_rate(),
        "unordered": decision.unordered,
        "diagnostic_only": !open_gaps.is_empty(),
        "open_gates": open_gaps,
    });
    if let Some(bc) = &bc_report {
        summary["bc_warm_start"] = serde_json::json!({
            "dataset": bc_dataset.map(|path| path.display().to_string()),
            "episodes": bc.episodes,
            "skipped_episodes": bc.skipped_episodes,
            "target_decisions": bc.samples,
            "filler_decisions": bc.filler,
            "epochs": bc.epochs,
            "ce_first": bc.first_loss(),
            "ce_last": bc.last_loss(),
        });
    }
    if let Some(rbc) = &replay_bc_report {
        summary["replay_bc_warm_start"] = serde_json::json!({
            "replays": replay_bc.map(|path| path.display().to_string()),
            "power": replay_bc_power,
            "teacher_force_prob": replay_bc_tf,
            "epochs": rbc.epochs.len(),
            "loss_first": rbc.first_loss(),
            "loss_last": rbc.last_loss(),
        });
    }
    // The two numbers a reader of this run needs and cannot get from the file names alone: what the
    // selection band said at the start and at the best update, and which weights were written where.
    if let Some(start) = report.selections.first() {
        summary["selection_start"] = serde_json::json!({
            "update": start.update,
            "clears": start.score.clears,
            "episodes": start.score.episodes,
            "wins": start.score.wins,
            "mean_rounds": start.score.mean_rounds,
        });
    }
    if let Some(best) = &best {
        summary["best"] = serde_json::json!({
            "update": best.update,
            "clears": best.score.clears,
            "episodes": best.score.episodes,
            "wins": best.score.wins,
            "mean_rounds": best.score.mean_rounds,
        });
    }
    if let Some((band, score)) = &confirm {
        let (lo, hi) = score.clear_interval();
        summary["confirm"] = serde_json::json!({
            "seed_start": band.start,
            "clears": score.clears,
            "episodes": score.episodes,
            "wins": score.wins,
            "mean_rounds": score.mean_rounds,
            "clear_ci95": [lo, hi],
        });
    }
    if let Some((band, score)) = &confirm_final {
        let (lo, hi) = score.clear_interval();
        summary["confirm_final"] = serde_json::json!({
            "update": last_update,
            "seed_start": band.start,
            "clears": score.clears,
            "episodes": score.episodes,
            "wins": score.wins,
            "mean_rounds": score.mean_rounds,
            "clear_ci95": [lo, hi],
        });
    }
    summary["emitted_update"] = serde_json::json!(match &best {
        Some(best) => best.update,
        None => last_update,
    });
    summary["learning_rate"] = serde_json::json!(lr);
    summary["target_kl"] = serde_json::json!(target_kl);
    summary["optimizer_steps"] = serde_json::json!(report
        .updates
        .iter()
        .map(|update| update.optimizer_steps)
        .sum::<usize>());
    summary["early_stops"] = serde_json::json!(report
        .updates
        .iter()
        .filter(|update| update.early_stop)
        .count());
    println!("summary {summary}");
    let _ = std::io::stdout().flush();
    Ok(())
}

pub(crate) struct MlpEvalArgs<'a> {
    pub(crate) policy: &'a Path,
    pub(crate) difficulty: &'a str,
    pub(crate) mode: &'a str,
    pub(crate) seed_start: u64,
    pub(crate) episodes: usize,
    pub(crate) max_steps: usize,
    pub(crate) threads: usize,
    pub(crate) device: &'a str,
    pub(crate) selection: &'a str,
    pub(crate) keep_actions: bool,
    pub(crate) out: Option<&'a Path>,
}

/// `eval-mlp`: score an MLP checkpoint on one seed band and write a JSON-lines log.
///
/// `--selection both` runs the argmax band first and the sampled band second, so one invocation
/// separates a greedy collapse from the policy's skill: run #44219973651's argmax eval truncated 15
/// of 20 episodes on a free-action loop while its sampled rollouts were still playing to round 35,
/// and a lane that logs only one of the two numbers cannot tell those apart. The argmax band keeps
/// the `--out` path (it is the promotion number); a second band lands beside it with `-sample`
/// appended to the file stem.
pub(crate) fn run_eval_mlp_command(args: MlpEvalArgs<'_>) -> Result<(), Box<dyn Error>> {
    let MlpEvalArgs {
        policy,
        difficulty,
        mode,
        seed_start,
        episodes,
        max_steps,
        threads,
        device,
        selection,
        keep_actions,
        out,
    } = args;
    if episodes == 0 {
        return Err("--episodes must be greater than zero".into());
    }
    let request = DeviceRequest::parse(device)?;
    let resolved = resolve_device(request)?;
    let (threads, available) = resolve_threads(threads)?;
    let difficulty = parse_difficulty(difficulty)?;
    require_mode(mode, difficulty)?;
    let seeds: Vec<u64> = (seed_start..seed_start + episodes as u64).collect();
    or_ordr_learn::validate_eval_seeds(&seeds)?;
    let selections: Vec<or_ordr_learn::Selection> = match selection {
        "argmax" => vec![or_ordr_learn::Selection::Argmax],
        "sample" => vec![or_ordr_learn::Selection::Sample],
        "both" => vec![
            or_ordr_learn::Selection::Argmax,
            or_ordr_learn::Selection::Sample,
        ],
        other => {
            return Err(format!(
                "unknown --selection {other:?}; expected argmax, sample or both"
            )
            .into())
        }
    };
    let checkpoint = MlpCheckpoint::load(policy)?;
    let touches_holdout = seeds.iter().any(|&s| (3000..=3099).contains(&s));
    if touches_holdout && (difficulty as u8) >= 5 && !mode.eq_ignore_ascii_case("isekai") {
        return Err(format!(
            "refusing holdout eval for {}: difficulty_id >= 5 requires --mode isekai, got {:?}",
            difficulty.stage_label(),
            mode
        )
        .into());
    }
    if !checkpoint.provenance.mode.is_empty() && !checkpoint.provenance.mode.eq_ignore_ascii_case(mode)
    {
        // The mode changes which actions exist, so measuring an `off` policy in `isekai` (or the
        // reverse) scores a game it never played. On holdout seeds (3000..=3099) this is a hard
        // refusal so a mode-mismatched checkpoint can never produce promotion evidence.
        if touches_holdout {
            return Err(format!(
                "refusing holdout eval: {} was trained in mode {:?} but this eval runs mode {:?}; \
                 re-run with --mode {}",
                policy.display(),
                checkpoint.provenance.mode,
                mode,
                checkpoint.provenance.mode
            )
            .into());
        }
        eprintln!(
            "warning: {} was trained in mode {:?} but this eval runs mode {:?}; the number below \
             describes a game the policy did not learn",
            policy.display(),
            checkpoint.provenance.mode,
            mode
        );
    }
    let pool = training_pool(threads)?;
    eprintln!(
        "threads: {threads} of {available}; device requested {} resolved {}",
        request.as_str(),
        resolved.as_str()
    );
    // The adapter, when there is one, exactly as `train-mlp` names it: an eval that says only
    // `resolved gpu` cannot be told from a WARP run in a report either.
    if let or_ordr_mlp::ResolvedDevice::Gpu { adapter } = &resolved {
        eprintln!("gpu: {adapter}");
    }
    let mut reports = Vec::with_capacity(selections.len());
    for selection in selections {
        let spec = MlpEvalSpec {
            difficulty,
            mode: mode.to_owned(),
            seed_start,
            episodes,
            max_steps,
            selection,
        };
        let report = run_eval_mlp(
            &checkpoint,
            &spec,
            &pool,
            resolved.as_str(),
            keep_actions,
            |seed| EpisodeEnv::new(order_config_with_mode(difficulty, seed, mode)),
        )?;
        let jsonl = report.to_jsonl()?;
        // The argmax band keeps the caller's path; any later band gets its own file next to it, so a
        // two-band run never overwrites the promotion log with the diagnostic one.
        let path = match out {
            Some(path) if reports.is_empty() => Some(path.to_path_buf()),
            Some(path) => Some(sibling_path(path, "-sample")),
            None => None,
        };
        match &path {
            Some(path) => {
                std::fs::write(path, &jsonl)?;
            }
            None => print!("{jsonl}"),
        }
        let (ci_lo, ci_hi) = or_ordr_mlp::stats::wilson_interval(report.clears, report.episodes);
        eprintln!(
            "{} {}: {}/{} clear(s) ({:.2}%, 95% {:.1}-{:.1}%), {}/{} win(s), mean rounds {:.1}, threshold {:.2} -> {}{}{}",
            report.difficulty,
            report.selection,
            report.clears,
            report.episodes,
            report.clear_rate * 100.0,
            ci_lo * 100.0,
            ci_hi * 100.0,
            report.wins,
            report.episodes,
            report.mean_rounds,
            report.threshold,
            if report.passes_threshold { "PASS" } else { "below" },
            if report.forced_advances == 0 {
                String::new()
            } else {
                // The round clock had to play rounds the policy could not: say so, because it is the
                // difference between "the policy played badly" and "the policy never played".
                format!(
                    ", {} round(s) played by the clock, not the policy",
                    report.forced_advances
                )
            },
            if report.guard_steps == 0 {
                String::new()
            } else {
                // The free-action guard replaced this many greedy choices: the measured shape of a
                // loop the round clock would otherwise have had to end.
                format!(
                    ", {} step(s) taken by the free-action guard{}",
                    report.guard_steps,
                    if report.reversal_blocks == 0 {
                        String::new()
                    } else {
                        format!(
                            " ({} of them a 창고 store/take round trip)",
                            report.reversal_blocks
                        )
                    }
                )
            }
        );
        reports.push(report);
    }
    if reports.len() > 1 {
        // One comparison line, so a reader of a tee'd log does not have to diff two summaries.
        let (argmax, sample) = (&reports[0], &reports[1]);
        eprintln!(
            "argmax vs sample: clear {} vs {}, win {} vs {}, mean rounds {:.1} vs {:.1}, truncated {} vs {}",
            argmax.clears,
            sample.clears,
            argmax.wins,
            sample.wins,
            argmax.mean_rounds,
            sample.mean_rounds,
            argmax.truncated,
            sample.truncated
        );
    }
    Ok(())
}

use or_ordr_mlp::clears_with_interval;


/// A measurement band (`start..start + episodes`) for `train-mlp`: inside the model-selection split
/// or inside the train split, and clear of every banned range. The holdout is refused.
fn measurement_band(
    label: &str,
    start: u64,
    episodes: usize,
) -> Result<std::ops::Range<u64>, Box<dyn Error>> {
    let band = start..start + episodes as u64;
    let seeds: Vec<u64> = band.clone().collect();
    let in_selection = or_ordr_learn::curriculum::validate_seeds(
        &seeds,
        Some(&or_ordr_learn::curriculum::SELECTION_SPLIT),
    );
    if in_selection.is_ok() {
        return Ok(band);
    }
    or_ordr_learn::curriculum::validate_seeds(
        &seeds,
        Some(&or_ordr_learn::curriculum::TRAIN_SPLIT),
    )
    .map_err(|error| {
        format!(
            "{label} band {band:?} rejected: it must sit inside the model-selection split {:?} or the \
             train split {:?} ({error})",
            or_ordr_learn::curriculum::SELECTION_SPLIT,
            or_ordr_learn::curriculum::TRAIN_SPLIT
        )
    })?;
    Ok(band)
}

/// The simulator scalars `value-probe` records for every decision (design doc 9-2 step 2). They
/// are read from the observation the policy saw, so each is something the map shows the player;
/// the round-boundary diagnostics (`boss_timeout`, `boss_hp_left`, `boss_max_hp`,
/// `boss_auto_damage`, `boss_proc_damage`) are left out on purpose: they describe how an episode
/// ended, which is the leak the audit must not reintroduce.
const PROBE_FIELDS: [&str; 44] = [
    "round", "gold", "wood", "deaths", "army_size", "stock_supply", "select_wisps", "wood_stock",
    "rare_left", "line_count", "line_armor_max", "graduated", "high_stock", "high_won",
    "fusions_total", "high_made", "fuses_this_round", "ifct_lv", "upgrades_sum", "army_distinct",
    "boss", "phase_combat", "combat_frac", "units", "held_wisps", "trait_points", "top_tier",
    "kompu", "vv", "story_stage", "story_hp_frac", "pending_casts", "on_cooldown", "nv", "ao",
    "berries", "recycle_count", "qt", "lumber_gathered", "h0aw_tickets", "army_power",
    "army_top", "army_depth_max", "army_potential",
];

fn probe_scalars(o: &or_ordr_learn::Observation) -> Vec<f64> {
    let flag = |b: bool| if b { 1.0 } else { 0.0 };
    let distinct = o.army_counts().len() as f64;
    vec![
        o.round,
        o.gold,
        o.wood,
        o.deaths,
        o.army_size,
        o.stock_supply,
        o.select_wisps,
        o.wood_stock,
        o.rare_left,
        o.line_count,
        o.line_armor_max,
        flag(o.graduated),
        o.high_stock,
        o.high_won,
        o.fusions_total,
        o.high_made,
        o.fuses_this_round,
        o.ifct_lv,
        o.upgrades.values().map(|v| f64::from(*v)).sum(),
        distinct,
        flag(o.boss),
        flag(o.phase_combat),
        if o.combat_length > 0.0 {
            o.combat_time / o.combat_length
        } else {
            0.0
        },
        o.units.len() as f64,
        o.held_wisps,
        o.trait_points,
        o.top_tier,
        o.kompu,
        o.vv,
        o.story_stage,
        o.story_hp_frac,
        o.pending_casts,
        o.on_cooldown,
        o.nv,
        flag(o.ao),
        o.berries,
        o.recycle_count,
        o.qt,
        o.lumber_gathered,
        o.h0aw_tickets,
        or_ordr_learn::army_power(&o.army),
        or_ordr_learn::army_top(&o.army),
        or_ordr_learn::army_depth_max(&o.army),
        or_ordr_learn::army_potential(&o.army),
    ]
}

/// `value-probe`: see `cli::Command::ValueProbe`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn run_value_probe(
    policy: &Path,
    difficulty: &str,
    mode: &str,
    seed_start: u64,
    episodes: usize,
    max_steps: usize,
    threads: usize,
    out: &Path,
) -> Result<(), Box<dyn Error>> {
    if episodes == 0 {
        return Err("--episodes must be greater than zero".into());
    }
    let (threads, _available) = resolve_threads(threads)?;
    let difficulty = parse_difficulty(difficulty)?;
    require_mode(mode, difficulty)?;
    let band = measurement_band("probe (--seed-start/--episodes)", seed_start, episodes)?;
    let seeds: Vec<u64> = band.collect();
    let checkpoint = MlpCheckpoint::load(policy)?;
    let pool = training_pool(threads)?;
    let started = std::time::Instant::now();
    let runs = or_ordr_mlp::probe::probe_argmax_values(
        &checkpoint.params,
        &seeds,
        max_steps,
        &pool,
        &|seed| EpisodeEnv::new(order_config_with_mode(difficulty, seed, mode)),
        &probe_scalars,
    )?;
    let mut text = String::new();
    let mut rows = 0usize;
    for run in &runs {
        let cleared = run.won && run.line_count == 0.0 && !run.truncated;
        for (index, decision) in run.decisions.iter().enumerate() {
            if decision.forced {
                continue;
            }
            let mut x = serde_json::Map::new();
            for (name, value) in PROBE_FIELDS.iter().zip(&decision.extra) {
                x.insert((*name).to_owned(), serde_json::json!(value));
            }
            text.push_str(&serde_json::to_string(&serde_json::json!({
                "seed": run.seed,
                "i": index,
                "round": decision.round,
                "v": decision.value,
                "r": run.terminal_reward,
                "won": run.won,
                "cleared": cleared,
                "truncated": run.truncated,
                "final_rounds": run.rounds,
                "token": decision.token,
                "x": x,
            }))?);
            text.push('\n');
            rows += 1;
        }
    }
    std::fs::write(out, text)?;
    let clears = runs
        .iter()
        .filter(|run| run.won && run.line_count == 0.0 && !run.truncated)
        .count();
    println!(
        "value-probe: {} episodes, clears={}, {} policy decisions -> {} ({:.0}s)",
        runs.len(),
        clears_with_interval(clears, runs.len()),
        rows,
        out.display(),
        started.elapsed().as_secs_f64()
    );
    Ok(())
}

/// One `mlp-episode` row of an `eval-mlp` log, as `compare-evals` reads it.
fn read_eval_clears(path: &Path) -> Result<std::collections::BTreeMap<u64, bool>, Box<dyn Error>> {
    let text = std::fs::read_to_string(path)
        .map_err(|error| format!("could not read {}: {error}", path.display()))?;
    let mut rows = std::collections::BTreeMap::new();
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let value: serde_json::Value = serde_json::from_str(line)
            .map_err(|error| format!("{}:{}: {error}", path.display(), index + 1))?;
        if value["kind"] != "mlp-episode" {
            continue;
        }
        let seed = value["seed"]
            .as_u64()
            .ok_or_else(|| format!("{}:{}: no seed", path.display(), index + 1))?;
        let clear = match value["unit_count_zero"].as_bool() {
            Some(flag) => flag,
            None => {
                value["win"].as_bool().unwrap_or(false)
                    && value["line_count"].as_f64() == Some(0.0)
            }
        };
        if rows.insert(seed, clear).is_some() {
            return Err(format!("{} holds seed {seed} twice", path.display()).into());
        }
    }
    Ok(rows)
}

/// `compare-evals`: pair two `eval-mlp` logs by seed and report McNemar and the 95% interval of the
/// clear-rate difference (`docs/design/2026-11-23-honest-eval-pipeline.md` 5).
pub(crate) fn run_compare_evals(a: &Path, b: &Path) -> Result<(), Box<dyn Error>> {
    let rows_a = read_eval_clears(a)?;
    let rows_b = read_eval_clears(b)?;
    let pairs: Vec<(bool, bool)> = rows_a
        .iter()
        .filter_map(|(seed, clear_a)| rows_b.get(seed).map(|clear_b| (*clear_a, *clear_b)))
        .collect();
    if pairs.is_empty() {
        return Err("the two logs share no seed: nothing to compare".into());
    }
    let unpaired = rows_a.len() + rows_b.len() - 2 * pairs.len();
    let cmp = or_ordr_mlp::stats::paired_comparison(&pairs);
    println!(
        "paired seeds: {} ({} unpaired seed(s) ignored)",
        cmp.pairs, unpaired
    );
    println!("a: clears={}", clears_with_interval(cmp.a_successes, cmp.pairs));
    println!("b: clears={}", clears_with_interval(cmp.b_successes, cmp.pairs));
    println!(
        "discordant: only a cleared {}, only b cleared {}; McNemar exact p={:.4}",
        cmp.only_a, cmp.only_b, cmp.mcnemar_p
    );
    let excludes_zero = cmp.diff_ci.0 > 0.0 || cmp.diff_ci.1 < 0.0;
    println!(
        "difference b-a: {:+.1}% (95% {:+.1}% .. {:+.1}%){}",
        cmp.diff * 100.0,
        cmp.diff_ci.0 * 100.0,
        cmp.diff_ci.1 * 100.0,
        if excludes_zero {
            " | the interval excludes 0"
        } else {
            " | the interval includes 0: no evidence of a difference"
        }
    );
    if cmp.pairs < 100 {
        println!("note: fewer than 100 paired seeds; the design doc does not accept a decision on this");
    }
    let summary = serde_json::json!({
        "command": "compare-evals",
        "pairs": cmp.pairs,
        "a_clears": cmp.a_successes,
        "b_clears": cmp.b_successes,
        "only_a": cmp.only_a,
        "only_b": cmp.only_b,
        "diff": cmp.diff,
        "diff_ci95": [cmp.diff_ci.0, cmp.diff_ci.1],
        "mcnemar_p": cmp.mcnemar_p,
    });
    println!("summary {summary}");
    Ok(())
}

/// `path` with `suffix` appended to its file stem: `eval.jsonl` -> `eval-sample.jsonl`.
fn sibling_path(path: &Path, suffix: &str) -> PathBuf {
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| "eval".to_owned());
    let name = match path.extension() {
        Some(extension) => format!("{stem}{suffix}.{}", extension.to_string_lossy()),
        None => format!("{stem}{suffix}"),
    };
    path.with_file_name(name)
}

/// Build the full replay supervision `OrderMap` from `MapData::global()`:
/// shops, researches, missions, all modeled ability buttons, all fusion recipe abilities
/// (`recipes` + `gated_recipes`), all trait cast abilities (`traits.spells()` + `NV_TRAITS` +
/// `SUPPORTED_TRAITS` + Wave 4 special traits), and army movement orders.
pub(crate) fn build_full_order_map() -> Result<OrderMap, Box<dyn Error>> {
    let map = or_ordr_core::episode::MapData::global()?;
    let fusion_abilities: Vec<String> = map
        .recipes
        .iter()
        .chain(map.gated_recipes.iter())
        .map(|(ability, _)| ability.clone())
        .collect();
    let mut seen_traits = std::collections::BTreeSet::new();
    let trait_abilities: Vec<String> = map
        .traits
        .spells()
        .chain(or_ordr_core::item_flags::NV_TRAITS.iter().map(|row| row.spell))
        .chain(or_ordr_core::traits::SUPPORTED_TRAITS.iter().map(|row| row.spell))
        .chain(["A14Q", "A14R", "A14U", "A0FO", "A114"])
        .filter(|spell| seen_traits.insert(*spell))
        .map(str::to_owned)
        .collect();
    Ok(OrderMap::simulator_full(fusion_abilities, trait_abilities))
}

/// Load `.w3g` replay files into `ReplayTimeline`s with all channels (`orders`, `abilities` +
/// `ocF` chat fusions + gameplay `BlzSync` triggers filtered by `order_map`, and `army` orders
/// labelled via `army_order_label` and filtered by `order_map`).
///
/// In multiplayer team clears (2–4 human players), each finisher player slot (`>= 100` total
/// orders and active through `>= 80%` of replay `duration_ms`) becomes its own `ReplayTimeline`
/// trajectory so `TimelineBuckets::from_timelines` retains every clearer's `TR`/`IM`/`ET` build
/// while excluding mid-game disconnects.
pub(crate) fn load_replay_timelines(
    path: &Path,
    order_map: &OrderMap,
) -> Result<Vec<ReplayTimeline>, Box<dyn Error>> {
    let files = replay_probe::timeline::replay_files(path)
        .map_err(|error| format!("{}: {error}", path.display()))?;
    if files.is_empty() {
        return Err(format!("no .w3g replay under {}", path.display()).into());
    }
    let mut timelines = Vec::with_capacity(files.len());
    for file in files {
        match replay_probe::timeline::parse_file(&file) {
            Ok(raw) => {
                let orders: Vec<ReplayOrder> = raw
                    .events
                    .iter()
                    .filter(|event| event.is_rawcode())
                    .map(|event| ReplayOrder {
                        time_ms: event.time_ms,
                        player_id: event.player_id,
                        order: event.order.clone(),
                    })
                    .collect();
                let mut abilities: Vec<ReplayOrder> = raw
                    .ability_orders()
                    .into_iter()
                    .chain(raw.trigger_orders())
                    .filter(|(_, _, ability)| order_map.lookup(ability).is_some())
                    .map(|(time_ms, player_id, ability)| ReplayOrder {
                        time_ms,
                        player_id,
                        order: ability,
                    })
                    .collect();
                abilities.sort_by_key(|row| row.time_ms);
                let mut army: Vec<ReplayOrder> = Vec::new();
                for event in raw.numeric_orders() {
                    let Some(label) =
                        army_order_label(&event.order, event.target, event.object)
                    else {
                        continue;
                    };
                    if order_map.lookup(&label).is_none() {
                        continue;
                    }
                    army.push(ReplayOrder {
                        time_ms: event.time_ms,
                        player_id: event.player_id,
                        order: label,
                    });
                }
                let base_source = file.display().to_string();
                let full = ReplayTimeline::from_orders(base_source.clone(), orders)
                    .with_abilities(abilities)
                    .with_army_orders(army);
                let mut last_by_slot: std::collections::BTreeMap<u8, u32> =
                    std::collections::BTreeMap::new();
                for order in full.all_orders() {
                    let entry = last_by_slot.entry(order.player_id).or_insert(0);
                    *entry = (*entry).max(order.time_ms);
                }
                let finishers: Vec<u8> = full
                    .player_counts()
                    .into_iter()
                    .filter_map(|(slot, count)| {
                        let last_ms = last_by_slot.get(&slot).copied().unwrap_or(0);
                        let active_to_end = raw.duration_ms == 0
                            || u64::from(last_ms) * 5 >= u64::from(raw.duration_ms) * 4;
                        (count >= 100 && active_to_end).then_some(slot)
                    })
                    .collect();
                if finishers.len() > 1 {
                    for slot in finishers {
                        let mut sub = full.for_player(Some(slot));
                        sub.source = format!("{base_source}#p{slot}");
                        timelines.push(sub);
                    }
                } else {
                    timelines.push(full);
                }
            }
            Err(error) => eprintln!("skip {}: {error}", file.display()),
        }
    }
    if timelines.is_empty() {
        return Err("no replay could be parsed: nothing to clone".into());
    }
    Ok(timelines)
}

#[allow(clippy::too_many_arguments)]
fn dump_policy_actions(
    emitted: &MlpCheckpoint,
    difficulty: or_ordr_core::episode::Difficulty,
    mode: &str,
    seed_start: u64,
    episodes: usize,
    max_steps: usize,
    pool: &rayon::ThreadPool,
    device_label: &str,
    path: &Path,
) -> Result<(), Box<dyn Error>> {
    // The trained policy's own play-through of the train seeds, in the BC dataset format: a run
    // can warm-start the next one from what it already does.
    let spec = MlpEvalSpec {
        difficulty,
        mode: mode.to_owned(),
        seed_start,
        episodes,
        max_steps,
        selection: or_ordr_learn::Selection::Argmax,
    };
    let eval = run_eval_mlp(
        emitted,
        &spec,
        pool,
        device_label,
        true,
        |seed| EpisodeEnv::new(order_config_with_mode(difficulty, seed, mode)),
    )?;
    // The same writer the replay bridge uses, so `--dump-actions` and `train-bc
    // --dump-mlp-dataset` cannot drift apart. A step the round clock played (the argmax stall
    // guard) is marked `false` in `labels`, exactly as the replay bridge marks its filler: the
    // token has to stay in the sequence for the replay to reconstruct the states, but it is not
    // a demonstration of the policy.
    let logs: Vec<ActionLog> = eval
        .rows
        .iter()
        .filter(|row| !row.actions.is_empty())
        .map(|row| ActionLog {
            difficulty: difficulty.stage_label().to_owned(),
            mode: mode.to_owned(),
            seed: row.seed,
            actions: row.actions.clone(),
            labels: if row.forced.iter().any(|forced| *forced) {
                Some(row.forced.iter().map(|forced| !forced).collect())
            } else {
                None
            },
        })
        .collect();
    write_action_log(path, &logs)?;
    println!(
        "actions: {} episode(s) -> {} ({} clock-played step(s) marked as filler)",
        logs.len(),
        path.display(),
        eval.forced_advances
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_full_order_map_includes_wave4_traits_and_abilities() {
        let map = build_full_order_map().expect("build_full_order_map");
        for spell in ["A14Q", "A14R", "A14U", "A0FO", "A114"] {
            assert_eq!(
                map.lookup(spell).as_deref(),
                Some(format!("trait:{spell}@*").as_str()),
                "{spell} must map to trait:{spell}@*"
            );
            assert!(map.order_matches(spell, &format!("trait:{spell}@7")));
        }
        assert_eq!(map.lookup("A0PE").as_deref(), Some("fortune"));
        assert_eq!(map.lookup("A0P5"), None);
        for lab in ["Rhra", "Rhfc", "Rhgb", "Rhpt"] {
            assert_eq!(
                map.lookup(lab).as_deref(),
                Some(format!("research:{lab}").as_str())
            );
        }
        for (ability, expected) in [
            ("A095", "kc_cast:A095:-4960.0:5632.0"),
            ("A07X", "kc_cast:A07X:-4960.0:5632.0"),
            ("A0K9", "combine_token"),
            ("A0KP", "convert_dig"),
            ("A0KA", "bundle_gold"),
            ("AI11", "use_item:AI11"),
            ("AI12", "use_item:AI12"),
            ("AI16", "use_item:AI16"),
            ("AI17", "use_item:AI17"),
            ("AI21", "use_item:AI21"),
        ] {
            assert!(
                map.order_matches(ability, expected),
                "{ability} must match {expected}"
            );
        }
    }
}
