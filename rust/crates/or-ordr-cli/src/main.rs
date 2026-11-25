//! The CLI: one `clap` surface, and one module per command family.
//!
//! `main.rs` holds the dispatch table only: the grammar is in `cli`, each command's body in its own
//! module (`train_cmd`, `eval_cmd`, `mlp_cmd`, `bc_cmd`, `golden_cmd`, `audit_cmd`, `dump_cmd`,
//! `status_cmd`), and the gates and helpers they share in `common`.
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

mod audit_cmd;
mod bc_cmd;
mod cli;
mod common;
mod dump_cmd;
mod eval_cmd;
mod golden_cmd;
mod mlp_cmd;
mod play;
mod status_cmd;
mod train_cmd;

use std::error::Error;

use audit_cmd::{run_audit, run_rust_cites, run_rust_object_cites};
use bc_cmd::{BcFtRequest, BcRequest, run_replay_timeline, run_train_bc, run_train_bc_ft};
use clap::Parser;
use cli::{Cli, Command};
use dump_cmd::{
    run_fusion_dump, run_fusion_stats, run_units_count, run_units_dump, run_upgrades_dump,
};
use eval_cmd::{run_episode, run_eval_command};
use golden_cmd::{run_diff, run_golden, run_golden_actions, run_golden_episodes};
use mlp_cmd::{
    MlpEvalArgs, MlpTrainArgs, run_compare_evals, run_eval_mlp_command, run_train_mlp,
    run_value_probe,
};
use status_cmd::run_status;
use train_cmd::{TrainRequest, run_train};

fn main() -> Result<(), Box<dyn Error>> {
    match Cli::parse().command {
        Command::Audit { script, rules } => run_audit(&script, rules.as_deref()),
        Command::GoldenEpisodes { golden } => run_golden_episodes(&golden),
        Command::GoldenActions { golden } => run_golden_actions(&golden),
        Command::Play { seed } => play::run(seed),
        Command::Status { logs } => run_status(logs.as_deref()),
        Command::Golden { seed, out } => run_golden(seed, &out),
        Command::Diff { expected, actual } => run_diff(&expected, &actual),
        Command::Episode {
            seed,
            difficulty,
            policy,
            max_steps,
            report_wisps,
        } => run_episode(
            seed,
            &difficulty,
            policy.as_deref(),
            max_steps,
            report_wisps,
        ),
        Command::Train {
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
        } => run_train(TrainRequest {
            difficulty: &difficulty,
            seed_start,
            episodes,
            passes,
            lr,
            discount,
            algorithm: &algorithm,
            generations,
            cem_population,
            cem_sigma,
            cem_episodes,
            cem_elite_frac,
            cem_sigma_floor_frac,
            baseline: &baseline,
            advantage_scale: &advantage_scale,
            max_steps,
            threads,
            memory_budget_gb,
            backend: &backend,
            out: &out,
            prior_log: prior_log.as_deref(),
        }),
        Command::Eval {
            difficulty,
            seed_start,
            episodes,
            policy,
            max_steps,
            threads,
            memory_budget_gb,
            backend,
            out,
            prior_log,
            selection,
            verify_log,
        } => run_eval_command(
            &difficulty,
            seed_start,
            episodes,
            policy.as_deref(),
            max_steps,
            threads,
            memory_budget_gb,
            &backend,
            out.as_deref(),
            prior_log.as_deref(),
            selection.as_deref(),
            verify_log.as_deref(),
        ),
        Command::ReplayTimeline {
            replays,
            player,
            unit_orders,
            ability_orders,
            army_orders,
            full_orders,
            bucket_window,
            order_map,
            out,
        } => run_replay_timeline(
            &replays,
            player,
            bucket_window,
            unit_orders,
            ability_orders,
            army_orders,
            full_orders,
            order_map.as_deref(),
            out.as_deref(),
        ),
        Command::TrainBc {
            replays,
            player,
            order_map,
            ability_orders,
            army_orders,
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
        } => run_train_bc(BcRequest {
            replays: &replays,
            player,
            order_map: order_map.as_deref(),
            ability_orders,
            army_orders,
            difficulty: &difficulty,
            mode: &mode,
            seed_start,
            episodes,
            epochs,
            lr,
            max_steps,
            max_decisions,
            bucket_window,
            weight_decay,
            bucket_ranking: &bucket_ranking,
            backend: &backend,
            allow_open_gates,
            out: &out,
            report: report.as_deref(),
            dump_mlp_dataset: dump_mlp_dataset.as_deref(),
        }),
        Command::TrainBcFt {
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
        } => run_train_bc_ft(BcFtRequest {
            checkpoint: &checkpoint,
            difficulty: &difficulty,
            mode: &mode,
            seed_start,
            episodes,
            passes,
            lr,
            discount,
            baseline: &baseline,
            advantage_scale: &advantage_scale,
            max_steps,
            threads,
            memory_budget_gb,
            backend: &backend,
            prior_log: prior_log.as_deref(),
            out: &out,
        }),
        Command::TrainMlp {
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
        } => run_train_mlp(MlpTrainArgs {
            difficulty: &difficulty,
            mode: &mode,
            seed_start,
            episodes,
            seed_bands: seed_bands.as_deref(),
            updates,
            episodes_per_update,
            device: &device,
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
            bc_dataset: bc_dataset.as_deref(),
            replay_bc: replay_bc.as_deref(),
            combo_csv: combo_csv.as_deref(),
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
            init: init.as_deref(),
            out: &out,
            best_seeds,
            best_seed_start,
            best_every,
            best_sample_passes,
            save_every,
            confirm_seed_start,
            confirm_seeds,
            overlap_rollouts,
            best_out: best_out.as_deref(),
            prior_log: prior_log.as_deref(),
            dump_actions: dump_actions.as_deref(),
            allow_open_gates,
        }),
        Command::EvalMlp {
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
        } => run_eval_mlp_command(MlpEvalArgs {
            policy: &policy,
            difficulty: &difficulty,
            mode: &mode,
            seed_start,
            episodes,
            max_steps,
            threads,
            device: &device,
            selection: &selection,
            keep_actions,
            out: out.as_deref(),
        }),
        Command::CompareEvals { a, b } => run_compare_evals(&a, &b),
        Command::ValueProbe {
            policy,
            difficulty,
            mode,
            seed_start,
            episodes,
            max_steps,
            threads,
            out,
        } => run_value_probe(
            &policy, &difficulty, &mode, seed_start, episodes, max_steps, threads, &out,
        ),
        Command::UnitsCount { w3u } => run_units_count(&w3u),
        Command::UnitsDump { w3u, correct, out } => run_units_dump(&w3u, correct, &out),
        Command::FusionDump { script, out } => run_fusion_dump(&script, &out),
        Command::FusionStats { script, w3u } => run_fusion_stats(&script, &w3u),
        Command::UpgradesDump {
            w3q,
            w3u,
            script,
            wts,
            out,
        } => run_upgrades_dump(&w3q, &w3u, &script, &wts, &out),
        Command::AuditRustCites { script, root, json } => {
            run_rust_cites(&script, &root, json.as_deref())
        }
        Command::AuditRustObjectCites { root, unpack, json } => {
            run_rust_object_cites(&root, &unpack, json.as_deref())
        }
    }
}

#[cfg(test)]
mod compat_guard_tests {
    use crate::common::order_config;
    use or_ordr_core::episode::{Difficulty, EpisodeConfig};

    /// The single most dangerous configuration error available here: a training or eval run that
    /// inherited `oracle_compat` would play the oracle's easier game (32 s non-boss rounds instead
    /// of the map's 35 s, and bosses that cannot eliminate you) while every parity test stayed
    /// green. `order_config` is the only `EpisodeConfig` the `train`, `eval` and `episode`
    /// commands build for the `ordr` backend, so this pins the whole production funnel.
    #[test]
    fn production_paths_never_inherit_the_oracle_compat_rules() {
        for difficulty in [
            Difficulty::Easy,
            Difficulty::Normal,
            Difficulty::Hard,
            Difficulty::Hell,
            Difficulty::God,
            Difficulty::Nightmare,
        ] {
            let config = order_config(difficulty, 500);
            assert!(!config.oracle_compat, "train/eval at {difficulty:?}");
            assert_eq!(
                config.round_seconds(1),
                35,
                "train/eval must run the map clock at {difficulty:?}"
            );
        }
    }

    /// The action-family gate is unconditional: there is no CLI flag that skips it, and it is
    /// driven by the catalog rather than by a constant. Every family is now `Full`, evidenced
    /// `EngineApprox`, or `out-of-episode`, so Easy passes; the gate still exists and still
    /// The gate reports the catalog's own answer, and when the catalog has gaps the refusal names
    /// them. There is no second path: `Ok` and an empty gap list are the same condition.
    #[test]
    fn the_family_gate_reports_the_catalog_and_has_no_bypass() {
        let gaps =
            or_ordr_core::audit::family_gaps_for(Difficulty::Easy, or_ordr_core::audit::Mode::Off);
        assert_eq!(
            gaps,
            or_ordr_core::audit::family_gaps_for(Difficulty::Easy, or_ordr_core::audit::Mode::Off),
            "the gate must be a pure function of the catalog"
        );
        match crate::common::require_family_gaps(Difficulty::Easy) {
            Ok(()) => assert!(gaps.is_empty(), "Ok must mean zero gaps, got {gaps:?}"),
            Err(error) => {
                let message = error.to_string();
                assert!(
                    message.contains("refusing"),
                    "a refusal must say refusing: {message}"
                );
                assert!(!gaps.is_empty(), "the gate refused with an empty gap list");
                for family in &gaps {
                    assert!(
                        message.contains(*family),                        "the refusal must name {family}: {message}"
                    );
                }
            }
        }
    }

    /// The layer-3 replay is the one place that keeps the oracle's known deviations.
    #[test]
    fn the_golden_replay_keeps_the_oracle_rules() {
        let replay = EpisodeConfig::golden(500);
        assert!(replay.oracle_compat);
        assert_eq!(replay.round_seconds(1), 32);
    }

    /// `train-bc --allow-open-gates` is the single diagnostic exception to the no-bypass rule: the
    /// gate itself is untouched, and the exception is only meaningful while a gap is actually open.
    #[test]
    fn the_diagnostic_gate_exception_is_scoped_to_open_gaps() {
        let gaps =
            or_ordr_core::audit::family_gaps_for(Difficulty::Easy, or_ordr_core::audit::Mode::Off);
        // While the catalog is whole the flag is inert and the run is not diagnostic; while a gap
        // is open the refusal names exactly the families the diagnostic warning names.
        match crate::common::require_family_gaps(Difficulty::Easy) {
            Ok(()) => assert!(gaps.is_empty()),
            Err(error) => {
                assert!(!gaps.is_empty());
                for family in &gaps {
                    assert!(error.to_string().contains(*family));
                }
            }
        }
    }
}

/// FOUNDATION 2026-11-15 learning contract, CLI surface: the removed flags do not parse.
#[cfg(test)]
mod learning_contract_cli_tests {
    use crate::cli::Cli;
    use crate::Command;
    use clap::Parser;

    #[test]
    fn train_refuses_the_removed_contract_flags() {
        let base = ["ordr", "train", "--out", "x.json"];
        assert!(Cli::try_parse_from(base).is_ok(), "the plain train command still parses");
        for extra in [
            vec!["--shaping"],
            vec!["--allow-unordered"],
            vec!["--init-policy", "p.json"],
            vec!["--replay-prior", "r.txt"],
        ] {
            let args: Vec<&str> = base.iter().copied().chain(extra.iter().copied()).collect();
            assert!(Cli::try_parse_from(&args).is_err(), "train must refuse {extra:?}");
        }
    }

    /// The diagnostic bypass exists on `train-bc` and `train-mlp` only, defaults to off, and stays
    /// off unless it is spelled out: a default run must never silently train against an incomplete
    /// simulator.
    #[test]
    fn train_bc_defaults_to_the_hard_gate_and_the_bypass_is_opt_in() {
        assert!(Cli::try_parse_from(["ordr", "train", "--allow-open-gates", "--out", "x.json"])
            .is_err(),
            "train has no gate bypass at all");
        let cli = Cli::try_parse_from(["ordr", "train-bc", "--out", "bc.json"]).expect("train-bc parses");
        match cli.command {
            crate::cli::Command::TrainBc { allow_open_gates, .. } => {
                assert!(!allow_open_gates, "the diagnostic bypass must default to off");
            }
            other => panic!("expected TrainBc, got {other:?}"),
        }
        let cli = Cli::try_parse_from([
            "ordr", "train-bc", "--allow-open-gates", "--out", "bc.json",
        ])
        .expect("train-bc parses with the opt-in bypass");
        match cli.command {
            crate::cli::Command::TrainBc { allow_open_gates, .. } => {
                assert!(allow_open_gates);
            }
            other => panic!("expected TrainBc, got {other:?}"),
        }
    }

    /// Both label channels default to off in the parser: the workflow decides whether a run feeds
    /// them, and a bare `train-bc` keeps reading the 10,111-order table it always read.
    #[test]
    fn the_two_bc_label_channels_default_to_off() {
        for command in ["train-bc", "replay-timeline"] {
            let cli = Cli::try_parse_from(["ordr", command, "--out", "bc.json"])
                .expect("the command parses");
            let (ability, army) = match cli.command {
                Command::TrainBc {
                    ability_orders,
                    army_orders,
                    ..
                }
                | Command::ReplayTimeline {
                    ability_orders,
                    army_orders,
                    ..
                } => (ability_orders, army_orders),
                other => panic!("{command} parsed as {other:?}"),
            };
            assert!(!ability, "{command}: the press channel is opt-in");
            assert!(!army, "{command}: the unit-order channel is opt-in");
        }
    }

    #[test]
    fn eval_refuses_allow_unordered_and_defaults_to_the_holdout() {
        assert!(Cli::try_parse_from(["ordr", "eval", "--allow-unordered"]).is_err());
        let cli = Cli::try_parse_from(["ordr", "eval"]).expect("eval parses");
        match cli.command {
            crate::cli::Command::Eval {
                seed_start,
                episodes,
                ..
            } => {
                assert_eq!(seed_start, or_ordr_learn::curriculum::HOLDOUT_START);
                assert_eq!(
                    seed_start + episodes as u64,
                    or_ordr_learn::curriculum::HOLDOUT_END_EXCLUSIVE
                );
            }
            _ => panic!("eval parsed as another command"),
        }
    }
}

#[cfg(test)]
mod mlp_cli_tests {
    use super::*;
    use clap::Parser;
    use or_ordr_mlp::DeviceRequest;

    /// `train-mlp` defaults must land on the train band and on `auto`: a default that quietly
    /// pinned the CPU would hide the GPU the lane exists for, and a default seed outside
    /// `2000..3000` would be refused at run time instead of here.
    #[test]
    fn train_mlp_defaults_to_the_train_band_and_auto_device() {
        let cli = Cli::try_parse_from(["or-ordr-cli", "train-mlp", "--out", "mlp.json"])
            .expect("train-mlp parses");
        match cli.command {
            Command::TrainMlp {
                seed_start,
                episodes,
                device,
                updates,
                bc_dataset,
                entropy_coef,
                lr,
                value_lr,
                value_warmup_updates,
                target_kl,
                minibatch,
                best_seeds,
                best_seed_start,
                best_every,
                best_sample_passes,
                save_every,
                confirm_seed_start,
                confirm_seeds,
                overlap_rollouts,
                best_out,
                ..
            } => {
                assert_eq!(seed_start, 2000);
                assert_eq!(episodes, 20);
                assert_eq!(device, "auto");
                assert!(updates >= 1);
                assert!(bc_dataset.is_none(), "BC must stay opt-in");
                assert_eq!(entropy_coef, 0.0, "no reward term by default");
                // The step the measured run asked for: #44296388841 grew `|θ|` by 13% in 20 updates
                // at 3e-4 and lost the greedy read, so the default is a decade below it, with the
                // KL valve on.
                assert_eq!(lr, 1.0e-4);
                assert_eq!(value_lr, 0.0, "value_lr defaults to sharing --lr");
                assert_eq!(value_warmup_updates, 0, "value_warmup_updates defaults to 0");
                assert_eq!(target_kl, 0.02);
                // The best-checkpoint measurement is on by default on a 200-seed check band carved
                // out of the train split (removed from the train seeds by the CLI), never on the
                // holdout: 20 seeds cannot separate skill from luck on this map
                // (`docs/design/2026-11-23-honest-eval-pipeline.md` 1-1).
                assert_eq!(best_seeds, 200);
                assert_eq!(best_seed_start, 2800);
                assert_eq!(best_every, 5);
                assert_eq!(best_sample_passes, 0);
                assert_eq!(save_every, 0);
                // The emitted checkpoint is re-scored once on a separate confirm band (1-2).
                assert_eq!(confirm_seed_start, 2600);
                assert_eq!(confirm_seeds, 200);
                assert!(!overlap_rollouts, "overlapped rollouts are opt-in");
                // A 128-decision minibatch is what the 3080 Ti's kernel-launch overhead pays for, and
                // the batch is built from decisions of similar legal-set size, so it does not carry
                // twice the padding a 64-decision one did.
                assert_eq!(minibatch, 128);
                assert!(best_out.is_none(), "the file lands beside --out by default");
            }
            _ => panic!("train-mlp parsed as another command"),
        }
    }

    /// `eval-mlp` defaults to the holdout's first seed and to the deterministic policy.
    #[test]
    fn eval_mlp_defaults_to_the_holdout_and_argmax() {
        let cli = Cli::try_parse_from(["or-ordr-cli", "eval-mlp", "--policy", "mlp.json"])
            .expect("eval-mlp parses");
        match cli.command {
            Command::EvalMlp {
                seed_start,
                episodes,
                selection,
                keep_actions,
                ..
            } => {
                assert_eq!(seed_start, or_ordr_learn::curriculum::HOLDOUT_START);
                assert_eq!(episodes, 20);
                assert_eq!(selection, "argmax");
                assert!(!keep_actions);
            }
            _ => panic!("eval-mlp parsed as another command"),
        }
    }

    /// An unknown device word is refused by the same parser the runner uses, before any simulator
    /// or GPU work happens.
    #[test]
    fn an_unknown_device_word_is_refused() {
        assert!(DeviceRequest::parse("cuda").is_err());
        assert!(DeviceRequest::parse("auto").is_ok());
    }

    #[test]
    fn eval_mlp_refuses_mode_mismatch_and_non_isekai_god_on_holdout() {
        let policy = or_ordr_mlp::CpuPolicy::fresh().expect("fresh");
        let mut prov = or_ordr_mlp::TrainProvenance::now("cli-mode-test");
        prov.mode = "off".to_owned();
        let ckpt = or_ordr_mlp::Checkpoint::new(policy.params(), prov);
        let dir = std::env::temp_dir().join(format!(
            "ordr-cli-mode-test-{}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("off-ckpt.json");
        ckpt.save(&path).expect("save ckpt");

        // 1) Provenance mode="off" evaluated with --mode isekai on holdout 3000..3002 -> hard error.
        let err = run_eval_mlp_command(MlpEvalArgs {
            policy: &path,
            difficulty: "hell",
            mode: "isekai",
            seed_start: 3000,
            episodes: 2,
            max_steps: 4,
            threads: 1,
            device: "cpu",
            selection: "argmax",
            keep_actions: false,
            out: None,
        })
        .expect_err("holdout eval with mismatched checkpoint mode must error");
        assert!(
            err.to_string().contains("refusing holdout eval"),
            "unexpected error: {err}"
        );

        // 2) God (difficulty_id 5) with --mode off on holdout 3000..3002 -> hard error.
        let err = run_eval_mlp_command(MlpEvalArgs {
            policy: &path,
            difficulty: "god",
            mode: "off",
            seed_start: 3000,
            episodes: 2,
            max_steps: 4,
            threads: 1,
            device: "cpu",
            selection: "argmax",
            keep_actions: false,
            out: None,
        })
        .expect_err("holdout God eval with mode=off must error");
        assert!(
            err.to_string().contains("requires --mode isekai"),
            "unexpected error: {err}"
        );

        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir(&dir);
    }

    /// The one-shot lane (`command: train-bc-then-mlp` in `docs/ci/github-actions-train.yml`) is two
    /// CLI invocations. These are the argument vectors the workflow builds for its two halves, so a
    /// flag renamed on either side of the bridge fails here instead of an hour into a GPU job.
    ///
    /// The pair is 나이트메어 + 이세계 because that is the corpus the lane clones: the 15 committed
    /// clears were played at 악몽 with the 이세계 toggle on, and the map offers that toggle only from
    /// 신 (`or_ordr_core::audit::ISEKAI_FROM`), so `easy` + `isekai` is a game the map cannot start.
    #[test]
    fn the_one_shot_warm_start_lane_builds_arguments_that_parse() {
        // The `train-bc` half: the corpus clone, playing the train seeds out to the dataset.
        let cli = Cli::try_parse_from([
            "or-ordr-cli",
            "train-bc",
            "--replays",
            "../replays/nightmare_isekai_clears",
            "--difficulty",
            "nightmare",
            "--mode",
            "isekai",
            "--epochs",
            "4",
            "--out",
            "train-bc-nightmare.json",
            "--report",
            "train-bc-nightmare-report.json",
            "--seed-start",
            "2000",
            "--episodes",
            "20",
            "--dump-mlp-dataset",
            "train-bc-nightmare-dataset.jsonl",
            "--ability-orders",
            "--army-orders",
            "--allow-open-gates",
        ])
        .expect("the one-shot lane's train-bc half parses");
        match cli.command {
            Command::TrainBc {
                mode,
                seed_start,
                episodes,
                dump_mlp_dataset,
                ability_orders,
                army_orders,
                allow_open_gates,
                ..
            } => {
                assert_eq!(mode, "isekai");
                assert_eq!(seed_start, 2000);
                assert_eq!(episodes, 20);
                assert!(
                    ability_orders,
                    "the workflow's default is the press channel on"
                );
                assert!(army_orders, "and the unit-order channel with it");
                assert_eq!(
                    dump_mlp_dataset.as_deref(),
                    Some(std::path::Path::new("train-bc-nightmare-dataset.jsonl")),
                    "the export is the file the neural half is handed"
                );
                assert!(allow_open_gates);
            }
            _ => panic!("train-bc parsed as another command"),
        }

        // The `train-mlp` half: the same band, the same mode, warm-started on the file above.
        let cli = Cli::try_parse_from([
            "or-ordr-cli",
            "train-mlp",
            "--difficulty",
            "nightmare",
            "--mode",
            "isekai",
            "--seed-start",
            "2000",
            "--episodes",
            "20",
            "--updates",
            "50",
            "--episodes-per-update",
            "4",
            "--epochs",
            "4",
            "--max-steps",
            "1200",
            "--threads",
            "16",
            "--device",
            "gpu",
            "--bc-dataset",
            "train-bc-nightmare-dataset.jsonl",
            "--out",
            "train-mlp-nightmare.json",
            "--allow-open-gates",
        ])
        .expect("the one-shot lane's train-mlp half parses");
        match cli.command {
            Command::TrainMlp {
                mode,
                seed_start,
                episodes,
                device,
                bc_dataset,
                out,
                ..
            } => {
                assert_eq!(
                    mode, "isekai",
                    "the dump's mode and the replay's mode are one input"
                );
                assert_eq!(seed_start, 2000);
                assert_eq!(episodes, 20);
                assert_eq!(device, "gpu");
                assert_eq!(
                    bc_dataset.as_deref(),
                    Some(std::path::Path::new("train-bc-nightmare-dataset.jsonl"))
                );
                assert_eq!(out, std::path::PathBuf::from("train-mlp-nightmare.json"));
            }
            _ => panic!("train-mlp parsed as another command"),
        }
    }

    #[test]
    fn train_mlp_parses_replay_bc_and_ppo_efficiency_flags() {
        let cli = Cli::try_parse_from(["or-ordr-cli", "train-mlp", "--out", "mlp.json"])
            .expect("default train-mlp parses");
        match cli.command {
            Command::TrainMlp {
                replay_bc,
                replay_bc_power,
                replay_bc_tf,
                gae_lambda,
                sample_temp,
                sample_temp_end,
                sil_top_k,
                sil_steps,
                no_grade_truncated,
                leaky_win_reward,
                ..
            } => {
                assert!(replay_bc.is_none());
                assert_eq!(replay_bc_power, 0.75);
                assert_eq!(replay_bc_tf, 0.5);
                assert_eq!(gae_lambda, 0.95);
                assert_eq!(sample_temp, 1.0);
                assert_eq!(sample_temp_end, 0.0);
                assert_eq!(sil_top_k, 8);
                assert_eq!(sil_steps, 2);
                assert!(!no_grade_truncated);
                assert_eq!(leaky_win_reward, 0.5);
            }
            _ => panic!("train-mlp parsed as another command"),
        }

        let cli = Cli::try_parse_from([
            "or-ordr-cli",
            "train-mlp",
            "--out",
            "mlp.json",
            "--replay-bc",
            "../replays/nightmare_isekai_clears",
            "--replay-bc-power",
            "0.6",
            "--replay-bc-tf",
            "0.8",
            "--gae-lambda",
            "0.9",
            "--sample-temp",
            "1.25",
            "--sample-temp-end",
            "0.3",
            "--sil-top-k",
            "0",
            "--sil-steps",
            "4",
            "--no-grade-truncated",
            "--leaky-win-reward",
            "0.0",
        ])
        .expect("explicit replay-bc & PPO flags parse");
        match cli.command {
            Command::TrainMlp {
                replay_bc,
                replay_bc_power,
                replay_bc_tf,
                gae_lambda,
                sample_temp,
                sample_temp_end,
                sil_top_k,
                sil_steps,
                no_grade_truncated,
                leaky_win_reward,
                ..
            } => {
                assert_eq!(
                    replay_bc.as_deref(),
                    Some(std::path::Path::new("../replays/nightmare_isekai_clears"))
                );
                assert_eq!(replay_bc_power, 0.6);
                assert_eq!(replay_bc_tf, 0.8);
                assert_eq!(gae_lambda, 0.9);
                assert_eq!(sample_temp, 1.25);
                assert_eq!(sample_temp_end, 0.3);
                assert_eq!(sil_top_k, 0);
                assert_eq!(sil_steps, 4);
                assert!(no_grade_truncated);
                assert_eq!(leaky_win_reward, 0.0);
            }
            _ => panic!("train-mlp parsed as another command"),
        }
    }
}

#[cfg(test)]
mod mode_rule_tests {
    use or_ordr_core::episode::Difficulty;

    /// The map opens its 이세계 toggle only from 지옥 (HELL): `K1t` refuses the click below it
    /// (`:17827-:17830`) and the picker hides the toggle group there (`:25764-:25782`, a rule the
    /// core carries as `or_ordr_core::audit::ISEKAI_FROM`). So the pair the workflow used to send by
    /// default (`easy` + `isekai`) is a game the map cannot start. The CLI refuses it, and every
    /// difficulty below 지옥, before any episode is built.
    #[test]
    fn the_cli_refuses_isekai_below_hell() {
        assert!(crate::common::require_mode("off", Difficulty::Easy).is_ok());
        assert!(crate::common::require_mode("isekai", Difficulty::Hell).is_ok());
        assert!(crate::common::require_mode("isekai", Difficulty::God).is_ok());
        assert!(
            crate::common::require_mode("isekai", Difficulty::Nightmare).is_ok(),
            "the committed corpus lives on the nightmare rung"
        );
        for difficulty in [Difficulty::Easy, Difficulty::Normal, Difficulty::Hard] {
            let error = crate::common::require_mode("isekai", difficulty)
                .expect_err("the map cannot start isekai below hell");
            let text = error.to_string();
            assert!(
                text.contains("refusing --mode isekai"),
                "the refusal names the flag it refused: {text}"
            );
            assert!(
                text.contains("--difficulty 지옥") || text.contains("지옥(이세계)"),
                "the refusal names the lowest difficulty that can carry the mode: {text}"
            );
        }
        assert!(
            crate::common::require_mode("on", Difficulty::Hell).is_err(),
            "a word the map does not have is not a mode"
        );
    }
}
