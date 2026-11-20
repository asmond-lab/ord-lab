//! `episode` and `eval`: run the policy on one seed or on a band and write the JSON-lines log.

use std::error::Error;
use std::io::Write;
use std::path::Path;

use or_ordr_core::env::{EpisodeEnv, IMPLEMENTED_PROFILE};
use or_ordr_learn::{BanditSim, EvalSpec, LinearSoftmaxPolicy};
use or_ordr_learn::eval::{Selection, memory_plan, run_eval_jsonl, run_eval_parallel_jsonl_capped};

use crate::common::{
    order_config, order_config_with_mode, parse_difficulty, parse_selection, read_prior_log,
    require_backend, require_family_gaps, resolve_memory_plan, resolve_threads, training_pool,
};

pub(crate) fn run_episode(
    seed: u64,
    difficulty: &str,
    policy_path: Option<&Path>,
    max_steps: usize,
    report_wisps: bool,
) -> Result<(), Box<dyn Error>> {
    require_backend("ordr")?;
    let difficulty = parse_difficulty(difficulty)?;
    // Fail closed on a contaminated seed before any simulator exists. `run_eval` re-validates,
    // but this puts the refusal ahead of the map load and keeps the message identical.
    or_ordr_learn::validate_eval_seeds(&[seed])?;
    let policy = match policy_path {
        Some(path) => LinearSoftmaxPolicy::from_json(&std::fs::read_to_string(path)?)?,
        // Exactly what `eval` loads for a never-trained checkpoint: the schema's all-zero vector.
        None => LinearSoftmaxPolicy::new(),
    };
    let policy_label = if policy_path.is_some() {
        "loaded policy"
    } else {
        "untrained all-zero policy"
    };
    let profile_requested = order_config(difficulty, seed).profile;
    let profile_ran = IMPLEMENTED_PROFILE.to_owned();
    if profile_requested != profile_ran {
        eprintln!(
            "warning: requested profile {profile_requested:?} but core implements {profile_ran:?}; \
             story, quests, held items and the event clock are not simulated"
        );
    }
    let spec = EvalSpec {
        difficulty,
        seed_start: seed,
        episodes: 1,
        backend: "ordr".to_owned(),
        max_steps,
        profile_requested: profile_requested.clone(),
        profile_ran: profile_ran.clone(),
        // One seed is never a promotion claim; the record below carries no threshold and the
        // summary line that would state one is deliberately dropped.
        unordered: true,
        selection: Selection::Sample,
    };
    let mut rng = or_ordr_learn::Lcg::new(99);
    let mut uniform = move || rng.next_f64();
    let mut rendered = Vec::new();
    let _summary = run_eval_jsonl(
        &policy,
        &spec,
        &mut uniform,
        |seed| EpisodeEnv::new(order_config(difficulty, seed)),
        &mut rendered,
    )?;
    let line = rendered
        .first()
        .ok_or("the eval runner produced no episode row")?;
    let record: or_ordr_learn::EpisodeRecord = serde_json::from_str(line)?;

    if report_wisps {
        // One machine-greppable line: `held` is the end-of-episode stock, `opened` the accepted
        // `open_wisp` decisions. A scale fix that matters raises `opened` and lowers `held`.
        println!(
            "wisps: seed={} rounds={} army={} held={} opened={}",
            record.seed,
            record.rounds_reached,
            record.army_size,
            record.held_wisps,
            record.opened_wisps
        );
    }

    println!("episode ({policy_label})");
    println!("  seed          {seed}");
    println!(
        "  difficulty    {} (id {}, threshold not evaluated)",
        record.difficulty, record.difficulty_id
    );
    println!(
        "  backend       {} (profile requested {} / ran {})",
        record.backend, profile_requested, profile_ran
    );
    println!(
        "  steps         {} (valid action rate {:.4})",
        record.steps, record.valid_action_rate
    );
    println!("  rounds        {} reached", record.rounds_reached);
    println!(
        "  outcome       {} {} {}",
        if record.win {
            "WIN"
        } else if record.lost {
            "LOST"
        } else {
            "running"
        },
        if record.truncated {
            "(truncated: step budget hit)"
        } else {
            ""
        },
        if record.unit_count_zero {
            "(unit-count-0 clear)"
        } else {
            ""
        }
    );
    println!("  line_count    {}", record.line_count);
    println!("  army_size     {}", record.army_size);
    println!("  deaths left   {}", record.deaths);
    println!("  gold / wood   {} / {}", record.gold, record.wood);
    println!("  held wisps    {}", record.held_wisps);
    println!("  top-tier made {}", record.high_made);
    println!(
        "  select wisps  {} (used {})",
        record.select_wisps, record.qt
    );
    println!("  kompu         {}", record.kompu);
    println!(
        "  graduated     {} (high stock {})",
        record.graduated, record.high_stock
    );
    println!("  lumber total  {}", record.lumber_gathered);
    println!("  fusions total {}", record.fusions_total);
    println!("  fusion counters {:?}", record.fusion_counters);
    println!("  held e01a     {}", record.held_e01a);
    println!("  trait points  {}", record.trait_points);
    println!("  ships sold    {}", record.ships_sold);
    println!("  story stage   {}", record.story_stage);
    {
        let mut counts: std::collections::BTreeMap<String, usize> =
            std::collections::BTreeMap::new();
        for raw in &record.army {
            *counts.entry(raw.clone()).or_insert(0) += 1;
        }
        let mut rows: Vec<(usize, String)> = counts.into_iter().map(|(k, v)| (v, k)).collect();
        rows.sort_by(|a, b| b.0.cmp(&a.0));
        let head: Vec<String> = rows
            .iter()
            .take(6)
            .map(|(n, raw)| format!("{raw}x{n}"))
            .collect();
        println!("  army top      {}", head.join(" "));
        println!(
            "  army power    {:.0}",
            or_ordr_learn::army_power(&record.army)
        );
        println!(
            "  army top stat {:.0}",
            or_ordr_learn::army_top(&record.army)
        );
    }
    println!("  reward        {}", record.reward);
    println!("note: one seed, no threshold, no summary - this is a debugging convenience, not promotion evidence");
    println!("{line}");
    Ok(())
}

// CLI entry point: the option set is the command line, not a data structure worth bundling.
#[allow(clippy::too_many_arguments)]
pub(crate) fn run_eval_command(
    difficulty: &str,
    seed_start: u64,
    episodes: usize,
    policy_path: Option<&Path>,
    max_steps: usize,
    threads: usize,
    memory_budget_gb: u64,
    backend: &str,
    out: Option<&Path>,
    prior_log: Option<&Path>,
    selection: Option<&str>,
    verify_log: Option<&Path>,
) -> Result<(), Box<dyn Error>> {
    if let Some(path) = verify_log {
        let lines: Vec<String> = std::fs::read_to_string(path)?
            .lines()
            .map(str::to_owned)
            .collect();
        let report = or_ordr_learn::verify_log(&lines)?;
        println!(
            "log verified: {} episodes, {} unit-count-0 clears, difficulty_id {}{}",
            report.episodes,
            report.clears,
            report.difficulty_id,
            if report.unordered {
                " (UNORDERED: not promotion evidence)"
            } else {
                ""
            }
        );
        return Ok(());
    }
    require_backend(backend)?;
    let difficulty = parse_difficulty(difficulty)?;
    if episodes == 0 {
        return Err("--episodes must be greater than zero".into());
    }
    resolve_memory_plan(
        episodes,
        memory_budget_gb,
        &format!(
            "the log is produced in {} chunk(s); every row and the summary are unchanged",
            memory_plan(episodes, memory_budget_gb).chunk_count()
        ),
    )?;
    let prior_lines = read_prior_log(prior_log)?;
    // FOUNDATION 2026-11-15 learning contract: a promotion number may only come from the holdout
    // band, and no run may touch a contaminated seed. `curriculum::validate_seeds` owns both rules,
    // so the CLI eval path enforces the same seed rule `run_curriculum` does instead of leaving it
    // to the library alone. It runs before the fidelity gate so a contaminated seed is refused on
    // its own grounds rather than hidden behind whatever gap blocks the difficulty that day.
    {
        let requested: Vec<u64> = (0..episodes as u64)
            .map(|offset| seed_start.saturating_add(offset))
            .collect();
        or_ordr_learn::curriculum::validate_seeds(
            &requested,
            Some(&or_ordr_learn::curriculum::VALIDATION_SPLIT),
        )
        .map_err(|error| format!("eval seeds rejected: {error}"))?;
    }
    let decision =
        or_ordr_learn::require_ordered_start(difficulty, prior_lines.as_deref(), false)?;
    if decision.unordered {
        eprintln!("{}", or_ordr_learn::UNORDERED_WARNING);
    }
    let policy_path = policy_path.ok_or("--policy is required unless --verify-log is used")?;
    require_family_gaps(difficulty)?;
    let policy = LinearSoftmaxPolicy::from_json(&std::fs::read_to_string(policy_path)?)?;
    let profile_requested = if backend == "ordr" {
        order_config(difficulty, seed_start).profile
    } else {
        "bandit".to_owned()
    };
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
    let spec = EvalSpec {
        difficulty,
        seed_start,
        episodes,
        backend: backend.to_owned(),
        max_steps,
        profile_requested,
        profile_ran,
        unordered: decision.unordered,
        selection: parse_selection(selection)?,
    };
    let (threads, available) = resolve_threads(threads)?;
    let pool = training_pool(threads)?;
    eprintln!("threads: {threads} of {available}");
    let mut rendered = Vec::new();
    let summary = pool.install(|| match backend {
        "bandit" => {
            let make = |_seed: u64| BanditSim::new();
            run_eval_parallel_jsonl_capped(&policy, &spec, memory_budget_gb, make, &mut rendered)
                .map(|(summary, _plan)| summary)
        }
        "ordr" => {
            // No shaping on the eval path: a logged clear rate must measure the map's own win/loss.
            let mode = if (difficulty as u8) >= 5 { "isekai" } else { "off" };
            let make = |seed: u64| EpisodeEnv::new(order_config_with_mode(difficulty, seed, mode));
            run_eval_parallel_jsonl_capped(&policy, &spec, memory_budget_gb, make, &mut rendered)
                .map(|(summary, _plan)| summary)
        }
        _ => unreachable!("require_backend validated the backend"),
    })?;
    match out {
        Some(path) => {
            let mut file = std::fs::File::create(path)?;
            for line in &rendered {
                writeln!(file, "{line}")?;
            }
            println!("wrote {} records to {}", rendered.len(), path.display());
        }
        None => {
            for line in &rendered {
                println!("{line}");
            }
        }
    }
    println!(
        "{}: clear rate {}/{} = {:.4} (threshold {:.2}, backend {}, profile requested {} / ran {})",
        summary.difficulty,
        summary.clears,
        summary.episodes,
        summary.clear_rate,
        summary.threshold,
        summary.backend,
        summary.profile_requested,
        summary.profile_ran
    );
    Ok(())
}
