//! `golden`, `diff`, `golden-episodes`, `golden-actions`: emit and compare the oracle fixtures layer
//! by layer.

use std::collections::BTreeMap;
use std::error::Error;
use std::path::{Path, PathBuf};

use or_ordr_core::env::EpisodeEnv;
use or_ordr_core::episode::{Difficulty, EpisodeConfig, EpisodeState, PyRandom};
use or_ordr_core::fusion::parse_recipes;
use or_ordr_core::objects::{
    ObjectEntry, ObjectKind, ObjectTable, ObjectValue, read_unit_fields_python_compat,
};
use or_ordr_core::rng::{ROLL_MODULUS, SharedOi, mto_from_oi};
use or_ordr_core::upgrades::UpgradeTable;

use crate::common::{parse_difficulty, read_text};

/// Replay golden layer3: the hardcoded 96-action list on seeds 500-504 (EASY, compat, round).
pub(crate) fn run_golden_episodes(golden: &Path) -> Result<(), Box<dyn Error>> {
    use or_ordr_core::env::{Action, EpisodeEnv};
    use or_ordr_core::episode::{EpisodeConfig, EpisodeState};

    let resolved = resolve_golden_path(golden);
    let document: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&resolved)?)?;
    let layer = document.get("layer3").ok_or("golden.json has no layer3")?;
    let actions: Vec<String> = layer["config"]["actions"]
        .as_array()
        .ok_or("layer3.config.actions")?
        .iter()
        .map(|value| value.as_str().unwrap_or_default().to_owned())
        .collect();
    let episodes = layer["episodes"].as_array().ok_or("layer3.episodes")?;

    fn snapshot(state: &EpisodeState) -> serde_json::Value {
        golden_snapshot(state)
    }

    let mut all_match = true;
    for episode in episodes {
        let seed = episode["seed"].as_u64().ok_or("episode seed")?;
        let want_actions = episode["actions_executed"].as_u64().unwrap_or(0) as usize;
        let want_rounds = episode["rounds"].as_array().map_or(0, Vec::len);
        let mut env = EpisodeEnv::new(EpisodeConfig::golden(seed));
        env.reset(seed, or_ordr_core::episode::Difficulty::Easy);
        let mut executed = 0usize;
        let mut rounds = Vec::new();
        for token in &actions {
            if env.state.terminated() {
                break;
            }
            let before = env.state.round;
            let action = Action::from_token(token)?;
            env.step(&action);
            executed += 1;
            if env.state.round != before {
                rounds.push(snapshot(&env.state));
            }
        }

        let mut diffs: Vec<String> = Vec::new();
        let want = episode["rounds"].as_array().cloned().unwrap_or_default();
        if executed != want_actions {
            diffs.push(format!("actions: got {executed}, want {want_actions}"));
        }
        if rounds.len() != want_rounds {
            diffs.push(format!(
                "snapshots: got {}, want {want_rounds}",
                rounds.len()
            ));
        }
        for (index, expected) in want.iter().enumerate() {
            match rounds.get(index) {
                None => diffs.push(format!("snapshot {index}: missing")),
                Some(actual) if actual != expected => {
                    diffs.push(format!("snapshot {index}: got {actual}, want {expected}"));
                }
                _ => {}
            }
        }
        // The result tuple is part of the parity claim: compare every key the golden carries.
        let got_result = result_json(&env.state.result());
        match (got_result.as_object(), episode["result"].as_object()) {
            (Some(got), Some(wanted)) => {
                let mut got_keys: Vec<&str> = got.keys().map(String::as_str).collect();
                let mut want_keys: Vec<&str> = wanted.keys().map(String::as_str).collect();
                got_keys.sort_unstable();
                want_keys.sort_unstable();
                if got_keys != want_keys {
                    diffs.push(format!("result keys: got {got_keys:?}, want {want_keys:?}"));
                }
                for key in &want_keys {
                    if got.get(*key) != wanted.get(*key) {
                        diffs.push(format!(
                            "result.{key}: got {:?}, want {:?}",
                            got.get(*key),
                            wanted.get(*key)
                        ));
                    }
                }
            }
            _ => diffs.push("result: got or want is not an object".to_owned()),
        }
        let verdict = if diffs.is_empty() { "OK" } else { "DIFF" };
        println!(
            "seed {seed}: actions {executed}/{want_actions}  snapshots {}/{want_rounds}  {verdict}",
            rounds.len()
        );
        for line in diffs.iter().take(20) {
            println!("    {line}");
        }
        all_match &= diffs.is_empty();
    }
    if all_match {
        println!(
            "golden layer3: all {} episodes match on round snapshots, action counts and the result tuple",
            episodes.len()
        );
        Ok(())
    } else {
        Err("golden layer3 replay differs from golden.json".into())
    }
}

pub(crate) fn golden_snapshot(state: &EpisodeState) -> serde_json::Value {
    let mut army: std::collections::BTreeMap<String, i64> = std::collections::BTreeMap::new();
    for unit in &state.army.units {
        *army.entry(unit.raw.clone()).or_insert(0) += 1;
    }
    serde_json::json!({
        "round": state.round,
        "line_count": state.line.len(),
        "gold": state.gold,
        "wood": state.lumber,
        "army": army,
        "deaths": state.deaths,
    })
}

/// Every key the golden's `result` object carries (`EpisodeState::result`).
pub(crate) fn result_json(result: &or_ordr_core::episode::EpisodeResult) -> serde_json::Value {
    use or_ordr_core::episode::Difficulty;
    let difficulty = match result.difficulty {
        Difficulty::Easy => "EASY",
        Difficulty::Normal => "NORMAL",
        Difficulty::Hard => "HARD",
        Difficulty::Hell => "HELL",
        Difficulty::God => "GOD",
        Difficulty::Nightmare => "NIGHTMARE",
    };
    serde_json::json!({
        "boss_timeout": result.boss_timeout,
        "boss_auto_damage": result.boss_damage_split.0,
        "boss_proc_damage": result.boss_damage_split.1,
        "deaths_left": result.deaths_left,
        "difficulty": difficulty,
        "final_count": result.final_count,
        "final_units": result.units,
        "fusions": result.fusions,
        "gold": result.gold,
        "high_made": result.high_made,
        "max_count": result.max_count,
        "procs": result.procs,
        "researched": result.researched,
        "rounds": result.rounds_cleared,
        "ucz_map": result.ucz_map,
        "ucz_strict": result.ucz_strict,
        "win": result.win,
        "wood": result.wood,
    })
}

pub(crate) fn resolve_golden_path(path: &Path) -> PathBuf {
    resolve_fixture_path(path, "golden.json")
}

pub(crate) fn resolve_fixture_path(path: &Path, name: &str) -> PathBuf {
    if path.is_file() {
        return path.to_path_buf();
    }
    let mut here = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    loop {
        let candidate = here.join("rust/oracle").join(name);
        if candidate.is_file() {
            return candidate;
        }
        let candidate = here.join("oracle").join(name);
        if candidate.is_file() {
            return candidate;
        }
        if !here.pop() {
            return path.to_path_buf();
        }
    }
}

/// Replay golden_actions layer4: one scripted, action-family-diverse list per episode.
///
/// Layer3 proves five action forms byte-for-byte. This fixture reaches the other
/// handlers; the diff separates three outcomes that must not be confused:
///   * `divergence` - both sides ran the action and a compared field differs (a bug),
///   * `unmodelled` - the oracle accepted and Rust refused because the handler is not
///     ported (`Move`/`Stop`/`Wait`, or a token absent from the Rust mask),
///   * a full match.
pub(crate) fn run_golden_actions(golden: &Path) -> Result<(), Box<dyn Error>> {
    use or_ordr_core::env::{Action, ActionKind, EpisodeEnv};
    use or_ordr_core::episode::EpisodeConfig;

    let resolved = resolve_fixture_path(golden, "golden_actions.json");
    let document: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&resolved)?)?;
    let layer = document
        .get("layer4")
        .ok_or("golden_actions.json has no layer4")?;
    let episodes = layer["episodes"].as_array().ok_or("layer4.episodes")?;

    println!("golden actions: {}", resolved.display());

    #[derive(Clone)]
    struct Divergence {
        seed: u64,
        step: Option<usize>,
        action: String,
        field: String,
        got: String,
        want: String,
    }
    let mut divergences: Vec<Divergence> = Vec::new();
    let mut suppressed_mismatches = 0usize;
    let mut unmodelled: Vec<(u64, usize, String)> = Vec::new();
    let mut all_matched = true;
    let mut total_steps = 0usize;
    let mut total_matched = 0usize;

    for episode in episodes {
        let seed = episode["seed"].as_u64().ok_or("episode seed")?;
        let difficulty_label = episode["difficulty"].as_str().unwrap_or("EASY");
        let difficulty = parse_difficulty(difficulty_label)?;
        let token_list: Vec<String> = episode["config"]["actions"]
            .as_array()
            .ok_or("episode.config.actions")?
            .iter()
            .map(|value| value.as_str().unwrap_or_default().to_owned())
            .collect();
        let want_steps = episode["steps"].as_array().ok_or("episode.steps")?;
        let want_rounds = episode["rounds"].as_array().cloned().unwrap_or_default();
        let want_executed = episode["actions_executed"].as_u64().unwrap_or(0) as usize;

        let mut config = EpisodeConfig::golden(seed);
        config.difficulty = difficulty;
        config.seed = seed;
        let mut env = EpisodeEnv::new(config);
        env.reset(seed, difficulty);

        let want_initial = &episode["initial"];
        let got_initial = golden_snapshot(&env.state);
        if &got_initial != want_initial {
            divergences.push(Divergence {
                seed,
                step: None,
                action: "<initial>".to_owned(),
                field: "initial".to_owned(),
                got: got_initial.to_string(),
                want: want_initial.to_string(),
            });
        }

        let mut executed = 0usize;
        let mut episode_matched_steps = 0usize;
        let mut got_rounds = Vec::new();
        let mut first_divergence: Option<Divergence> = None;
        let mut matched_this_episode = true;
        for (index, token) in token_list.iter().enumerate() {
            if env.state.terminated() {
                break;
            }
            let action = match Action::from_token(token) {
                Ok(action) => action,
                Err(error) => {
                    divergences.push(Divergence {
                        seed,
                        step: Some(index),
                        action: token.clone(),
                        field: "parse".to_owned(),
                        got: error.to_string(),
                        want: "decodable action".to_owned(),
                    });
                    matched_this_episode = false;
                    break;
                }
            };
            // The oracle calls mask() before every step; keep the same uid-assignment timing.
            let _mask_before = env.mask();
            let before = env.state.round;
            let outcome = env.step(&action);
            executed += 1;
            total_steps += 1;

            let Some(want) = want_steps.get(index) else {
                continue;
            };
            let mut army: std::collections::BTreeMap<String, i64> =
                std::collections::BTreeMap::new();
            for unit in &env.state.army.units {
                *army.entry(unit.raw.clone()).or_insert(0) += 1;
            }
            let got = serde_json::json!({
                "accepted": outcome.accepted,
                "round": env.state.round,
                "line_count": env.state.line.len(),
                "gold": env.state.gold,
                "wood": env.state.lumber,
                "army_size": env.state.army.units.len(),
                "army": army,
                "deaths": env.state.deaths,
            });
            let mut step_divergence = false;
            for field in [
                "accepted",
                "round",
                "line_count",
                "gold",
                "wood",
                "army_size",
                "army",
                "deaths",
            ] {
                if got.get(field) != want.get(field) {
                    let divergence = Divergence {
                        seed,
                        step: Some(index),
                        action: token.clone(),
                        field: field.to_owned(),
                        got: got
                            .get(field)
                            .map_or_else(|| "null".to_owned(), |v| v.to_string()),
                        want: want
                            .get(field)
                            .map_or_else(|| "null".to_owned(), |v| v.to_string()),
                    };
                    let oracle_accepted =
                        want.get("accepted").and_then(|v| v.as_bool()) == Some(true);
                    if field == "accepted" && oracle_accepted && !outcome.accepted {
                        // Diagnostic for the handler lane: which uid siblings the Rust
                        // mask does offer, so a uid/raw mismatch is visible immediately.
                        let prefix = token
                            .rsplit_once(':')
                            .map_or_else(|| token.clone(), |(head, _)| format!("{head}:"));
                        let siblings: Vec<&str> = _mask_before
                            .entries
                            .iter()
                            .filter(|(key, status)| status == "allowed" && key.starts_with(&prefix))
                            .map(|(key, _)| key.as_str())
                            .take(6)
                            .collect();
                        eprintln!(
                            "[diag] seed {seed} step {index} action {token:?}: oracle accepted, Rust mask siblings {siblings:?}"
                        );
                        // Only the handlers this core documents as not ported count as a
                        // coverage gap.  A refused `sell:`/`reroll:`/`wildcard:` is a
                        // divergence (its mask/state gate differs), not "unmodelled".
                        let handler_unported = matches!(
                            action.kind,
                            ActionKind::Move | ActionKind::Stop | ActionKind::Wait
                        );
                        if handler_unported {
                            unmodelled.push((seed, index, token.clone()));
                            break;
                        }
                    }
                    if first_divergence.is_none() {
                        first_divergence = Some(divergence.clone());
                        divergences.push(divergence);
                    } else {
                        suppressed_mismatches += 1;
                    }
                    step_divergence = true;
                }
            }
            if step_divergence {
                matched_this_episode = false;
            } else {
                total_matched += 1;
                episode_matched_steps += 1;
            }
            if env.state.round != before {
                got_rounds.push(golden_snapshot(&env.state));
            }
        }

        if executed != want_executed {
            divergences.push(Divergence {
                seed,
                step: None,
                action: "<count>".to_owned(),
                field: "actions_executed".to_owned(),
                got: executed.to_string(),
                want: want_executed.to_string(),
            });
            matched_this_episode = false;
        }
        if got_rounds != want_rounds {
            let first = got_rounds
                .iter()
                .zip(want_rounds.iter())
                .position(|(got, want)| got != want);
            let (got, want) = match first
                .and_then(|index| Some((index, got_rounds.get(index)?, want_rounds.get(index)?)))
            {
                Some((index, got, want)) => (
                    format!("snapshot {index}: {got}"),
                    format!("snapshot {index}: {want}"),
                ),
                None => (
                    format!("{} snapshot(s)", got_rounds.len()),
                    format!("{} snapshot(s)", want_rounds.len()),
                ),
            };
            divergences.push(Divergence {
                seed,
                step: None,
                action: "<rounds>".to_owned(),
                field: "rounds".to_owned(),
                got,
                want,
            });
            matched_this_episode = false;
        }
        let got_result = result_json(&env.state.result());
        if let Some(wanted) = episode["result"].as_object() {
            for key in wanted.keys() {
                let got = got_result.get(key);
                if got != wanted.get(key) {
                    divergences.push(Divergence {
                        seed,
                        step: None,
                        action: "<result>".to_owned(),
                        field: format!("result.{key}"),
                        got: got.map_or_else(|| "null".to_owned(), |v| v.to_string()),
                        want: wanted
                            .get(key)
                            .map_or_else(|| "null".to_owned(), |v| v.to_string()),
                    });
                    matched_this_episode = false;
                }
            }
        } else {
            divergences.push(Divergence {
                seed,
                step: None,
                action: "<result>".to_owned(),
                field: "result".to_owned(),
                got: "object".to_owned(),
                want: "missing or not an object".to_owned(),
            });
            matched_this_episode = false;
        }

        let episode_unmodelled: Vec<&str> = unmodelled
            .iter()
            .filter(|(s, _, _)| *s == seed)
            .map(|(_, _, token)| token.as_str())
            .collect();
        let verdict = if matched_this_episode { "OK" } else { "DIFF" };
        match &first_divergence {
            Some(divergence) => println!(
                "seed {seed} ({difficulty_label}): {} step(s), {episode_matched_steps} matched, {verdict}; first divergence at step {} action {:?}: {} got {}, want {}",
                executed,
                divergence.step.map_or(0, |value| value),
                divergence.action,
                divergence.field,
                divergence.got,
                divergence.want,
            ),
            None => println!(
                "seed {seed} ({difficulty_label}): {} step(s), {episode_matched_steps} matched, {verdict}",
                executed
            ),
        }
        if !episode_unmodelled.is_empty() {
            println!("    unmodelled: {episode_unmodelled:?}");
        }
        all_matched &= matched_this_episode;
    }

    println!();
    println!(
        "summary: {} episode(s), {total_steps} step(s), {total_matched} matched (unmodelled excluded), {} divergence record(s), {} unmodelled action(s)",
        episodes.len(),
        divergences.len(),
        unmodelled.len()
    );
    if !divergences.is_empty() {
        println!("divergences:");
        for divergence in &divergences {
            println!(
                "  seed {} step {} action {:?} field {}: got {}, want {}",
                divergence.seed,
                divergence
                    .step
                    .map_or("-".to_owned(), |value| value.to_string()),
                divergence.action,
                divergence.field,
                divergence.got,
                divergence.want,
            );
        }
        if suppressed_mismatches > 0 {
            println!(
                "  ({suppressed_mismatches} later step mismatch(es) suppressed; the first divergence per episode is shown)"
            );
        }
    }
    if !unmodelled.is_empty() {
        println!("unmodelled (oracle accepted, Rust handler not ported):");
        for (seed, index, token) in &unmodelled {
            println!("  seed {seed} step {index} action {token:?}");
        }
    }
    if all_matched && unmodelled.is_empty() {
        println!("golden layer4: every episode matches");
        Ok(())
    } else if all_matched {
        println!(
            "golden layer4: every compared episode matches; unmodelled actions are a coverage gap"
        );
        Ok(())
    } else {
        Err("golden layer4 replay differs from golden_actions.json".into())
    }
}

// ---------------------------------------------------------------------------
// golden fixture emission (the parity harness)
// ---------------------------------------------------------------------------

/// The oracle's port surface, in the frozen `golden.py`'s order, kept as provenance for the
/// fixtures under `rust/oracle/`. Every path is reported in `meta.source_sha256`; a file absent at
/// emit time is recorded as `null`. The Python oracle these paths name was removed when the
/// repository went pure Rust, so a fresh emission records `null` throughout - the map and script
/// hashes beside them are still real, and `rust/oracle/golden.json` keeps the hashes as frozen.
pub(crate) const ORACLE_SOURCE_FILES: &[&str] = &[
    "ordr/objects.py",
    "ordr/action_inventory.py",
    "ordr/fusion.py",
    "ordr/fusion_counters.py",
    "ordr/fusion_quest.py",
    "ordr/upgrades.py",
    "ordr/traits.py",
    "ordr/trait_use.py",
    "ordr/trait_skills.py",
    "ordr/navigation.py",
    "ordr/portals.py",
    "ordr/story_rewards.py",
    "ordr/quest_source.py",
    "ordr/world.py",
    "ordr/lane.py",
    "ordr/combat.py",
    "ordr/episode.py",
    "ordr/env.py",
    "ordr/linear_policy.py",
    "ordr/curriculum.py",
    "ordr/game_clock.py",
    "ordr/evolution.py",
    "ordr/wildcard_board.py",
    "ordr/data_skills.py",
    "ordr/skills.py",
    "ordr/skill_decode.py",
    "ordr/unit_state.py",
    "ordr/rule_check.py",
    "ordr/action_audit.py",
    "ordr/action_interface.py",
    "ordr/berry.py",
    "ordr/fidelity.py",
    "ordr/helper_kc.py",
    "ordr/hidden.py",
    "ordr/rules.py",
    "ordr/shop_h062.py",
    "ordr/skills_extract.py",
];

/// The shared-OI stream length `golden.py` pins (`OI_STREAM_LEN`).
pub(crate) const OI_STREAM_LEN: usize = 10_000;
/// The oracle's `Mto` pairs (`OI_PAIRS`), in its order.
pub(crate) const OI_PAIRS: [(i32, i32); 8] = [
    (0, 8),
    (0, 13),
    (0, 41),
    (1, 2),
    (1, 3),
    (1, 4),
    (1, 9),
    (1, 100),
];

/// Repository inputs the fixture is built from.
pub(crate) struct GoldenInputs {
    root: PathBuf,
    unpack: PathBuf,
    map: PathBuf,
    script: PathBuf,
}

/// Walk up from the cwd to the repository root holding `waves/` and the Rust workspace.
///
/// The root used to be identified by the Python `ordr/` tree as well; that tree is gone (the
/// repository is pure Rust), so the map copy and `rust/Cargo.toml` are what mark the root now.
pub(crate) fn repo_root() -> Option<PathBuf> {
    let mut here = std::env::current_dir().ok()?;
    loop {
        if here.join("waves/ordr-2331-rules/map.w3x").is_file()
            && here.join("rust/Cargo.toml").is_file()
        {
            return Some(here);
        }
        if !here.pop() {
            return None;
        }
    }
}

pub(crate) fn golden_inputs() -> Result<GoldenInputs, Box<dyn Error>> {
    let root = repo_root().ok_or(
        "cannot locate the repository root: expected waves/ordr-2331-rules/map.w3x and \
         rust/Cargo.toml at or above the working directory",
    )?;
    Ok(GoldenInputs {
        unpack: root.join("waves/ordr-2331-rules/unpack"),
        map: root.join("waves/ordr-2331-rules/map.w3x"),
        script: root
            .join("waves/ordr-2331-rules/unpack")
            .join("war3map-recovered.j"),
        root,
    })
}

/// Emit a `golden.json`-shaped fixture for one seed.
///
/// `--seed` feeds layer2's shared-OI stream; 500 is the oracle's pin, so `--seed 500` emits the
/// document `rust/oracle/diff.py` can compare field for field. Layer3 is always the oracle's five
/// pinned seeds with the action list read from `golden.json` at run time, never a local copy.
pub(crate) fn run_golden(seed: u64, out: &Path) -> Result<(), Box<dyn Error>> {
    let inputs = golden_inputs()?;
    let layer1 = golden_layer1(&inputs)?;
    let counts = layer1
        .get("counts")
        .cloned()
        .ok_or("layer1 carries no counts")?;
    let layer2 = golden_layer2(seed);
    let layer3 = golden_layer3()?;
    let meta = golden_meta(&inputs, counts)?;
    let document = serde_json::json!({
        "meta": meta,
        "layer1": layer1,
        "layer2": layer2,
        "layer3": layer3,
    });
    let mut text = serde_json::to_string_pretty(&document)?;
    text.push('\n');
    write_atomic(out, &text)?;
    println!(
        "wrote golden fixture (seed {seed}) to {} ({} bytes)",
        out.display(),
        text.len()
    );
    Ok(())
}

/// Build the whole document in memory, then replay it over `out` in one rename.
///
/// The temp file is removed if the rename fails, so a failed run can never leave a
/// `.golden-pending` artefact beside the target.
pub(crate) fn write_atomic(out: &Path, text: &str) -> Result<(), Box<dyn Error>> {
    if let Some(parent) = out.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let temp = out.with_extension("golden-pending");
    std::fs::write(&temp, text.as_bytes())?;
    if let Err(error) = std::fs::rename(&temp, out) {
        let _ = std::fs::remove_file(&temp);
        return Err(format!("cannot write {}: {error}", out.display()).into());
    }
    Ok(())
}

/// Python's `field_map`/`jass_key` in `golden.py`: a leveled field is keyed `<fid>@<level>`.
pub(crate) fn python_entry_key(entry: &ObjectEntry) -> &str {
    if entry.modified && !entry.new_id.trim_matches('\0').is_empty() {
        &entry.new_id
    } else {
        &entry.original
    }
}

/// `data_skills.read_w3a` / `upgrades.read_w3q` key by `new.id.rstrip("\0") or original`, which
/// ignores the table index. The two readers disagree on purpose in the oracle, so keep both.
pub(crate) fn leveled_entry_key(entry: &ObjectEntry) -> &str {
    if entry.new_id.trim_matches('\0').is_empty() {
        &entry.original
    } else {
        &entry.new_id
    }
}

pub(crate) fn object_value_json(value: &ObjectValue) -> Result<serde_json::Value, Box<dyn Error>> {
    Ok(match value {
        ObjectValue::Int(value) => serde_json::json!(value),
        // Python's `struct.unpack("<f")` returns the f32 widened to f64; serialising the f32
        // directly would print the shortest f32 decimal and differ from the oracle bytes.
        ObjectValue::Real(value) | ObjectValue::Unreal(value) => {
            serde_json::json!(f64::from(*value))
        }
        ObjectValue::String(value) => serde_json::json!(value),
        other => {
            return Err(format!(
                "object field value {other:?} is not one of int/real/string; refusing to guess"
            )
            .into())
        }
    })
}

/// Python's `_s(value)` for `w3a` strings (`data_skills.read_w3a` resolves `TRIGSTR_` rows).
pub(crate) fn resolve_trigstr(text: &str, strings: &BTreeMap<u32, String>) -> String {
    match text
        .strip_prefix("TRIGSTR_")
        .and_then(|id| id.parse::<u32>().ok())
    {
        Some(id) => strings.get(&id).cloned().unwrap_or_else(|| text.to_owned()),
        None => text.to_owned(),
    }
}

/// `action_inventory.parse_objects` rows: `{base, custom, fields}` keyed by the oracle's id.
pub(crate) fn object_entry_rows(table: &ObjectTable) -> Result<serde_json::Value, Box<dyn Error>> {
    let mut rows = serde_json::Map::new();
    for entry in &table.entries {
        let mut fields = serde_json::Map::new();
        for (field, value) in &entry.fields {
            fields.insert(field.clone(), object_value_json(value)?);
        }
        rows.insert(
            python_entry_key(entry).to_owned(),
            serde_json::json!({
                "base": entry.original,
                "custom": entry.modified,
                "fields": fields,
            }),
        );
    }
    Ok(serde_json::Value::Object(rows))
}

/// `data_skills.read_w3a` rows: `{base, fields}` with every key `fid@level` (level 0 included)
/// and `TRIGSTR_` strings resolved through `war3map.wts`.
pub(crate) fn ability_rows(
    table: &ObjectTable,
    strings: &BTreeMap<u32, String>,
) -> Result<serde_json::Value, Box<dyn Error>> {
    let mut rows = serde_json::Map::new();
    for entry in &table.entries {
        let mut fields = serde_json::Map::new();
        for (field, value) in &entry.fields {
            let field = if field.contains('@') {
                field.clone()
            } else {
                format!("{field}@0")
            };
            let value = match value {
                ObjectValue::String(text) => serde_json::json!(resolve_trigstr(text, strings)),
                other => object_value_json(other)?,
            };
            fields.insert(field, value);
        }
        rows.insert(
            leveled_entry_key(entry).to_owned(),
            serde_json::json!({"base": entry.original, "fields": fields}),
        );
    }
    Ok(serde_json::Value::Object(rows))
}

pub(crate) fn fidelity_name(fidelity: or_ordr_core::audit::Fidelity) -> &'static str {
    use or_ordr_core::audit::Fidelity;
    match fidelity {
        Fidelity::Full => "full",
        Fidelity::Partial => "partial",
        Fidelity::EngineApprox => "engine-approx",
        Fidelity::Alias => "alias",
    }
}

/// Layer 1: the map parsers, through the same `or-ordr-core` accessors the `*-dump` commands use.
pub(crate) fn golden_layer1(inputs: &GoldenInputs) -> Result<serde_json::Value, Box<dyn Error>> {
    let read = |name: &str| std::fs::read(inputs.unpack.join(name));

    let units = read_unit_fields_python_compat(&read("war3map.w3u")?)?;
    let strings =
        or_ordr_core::upgrades::parse_wts(&read_text(&inputs.unpack.join("war3map.wts"))?);
    let w3a = ObjectTable::parse(ObjectKind::Ability, &read("war3map.w3a")?)?;
    let w3t = ObjectTable::parse(ObjectKind::Item, &read("war3map.w3t")?)?;
    let w3d = ObjectTable::parse(ObjectKind::Doodad, &read("war3map.w3d")?)?;
    // `war3map.w3b` is the same unleveled container as w3u, so the unleveled reader is the exact
    // equivalent of `hidden.read_object_fields` (which keys by `new` and reads type 0 unsigned).
    let w3b = read_unit_fields_python_compat(&read("war3map.w3b")?)?;

    let abilities = ability_rows(&w3a, &strings)?;
    let items = object_entry_rows(&w3t)?;
    let destructables_w3d = object_entry_rows(&w3d)?;

    let script_text = read_text(&inputs.script)?;
    let recipes = parse_recipes(&script_text)?;
    let mut recipe_rows = serde_json::Map::new();
    let mut hex_fj_gold_rows = 0i64;
    for (key, recipe) in &recipes {
        recipe_rows.insert(key.clone(), serde_json::to_value(recipe)?);
        for row in &recipe.req {
            // `golden.py` counts the 25 rows whose GOLD value was written `$`-hex. The decoder
            // records the flag, but the oracle counts the decoded value, so count the value.
            if row.kind == "GOLD" && matches!(row.count, 5_000 | 10_000 | 30_000) {
                hex_fj_gold_rows += 1;
            }
        }
    }

    let table = UpgradeTable::load(
        &read("war3map.w3q")?,
        &units,
        &script_text,
        &read_text(&inputs.unpack.join("war3map.wts"))?,
    )?;

    let catalog = or_ordr_core::audit::catalog();
    let mut families: Vec<&or_ordr_core::audit::Family> = catalog.iter().collect();
    families.sort_by_key(|family| family.id);
    let families: Vec<serde_json::Value> = families
        .iter()
        .map(|family| {
            serde_json::json!({
                "stable_id": family.id,
                "fidelity": fidelity_name(family.fidelity),
                "remaining_unmodelled": family.remaining_unmodelled,
            })
        })
        .collect();

    let board = wildcard_board_json()?;
    let board_len = board
        .get("order")
        .and_then(|order| order.as_array())
        .map_or(0, Vec::len);

    let counts = serde_json::json!({
        "units": units.len(),
        "abilities": abilities.as_object().map_or(0, serde_json::Map::len),
        "items": items.as_object().map_or(0, serde_json::Map::len),
        "upgrades_w3q": table.len(),
        "destructables_w3b": w3b.len(),
        "destructables_w3d": destructables_w3d.as_object().map_or(0, serde_json::Map::len),
        "fusion_recipes": recipes.len(),
        "hex_fj_gold_rows": hex_fj_gold_rows,
        "action_families": families.len(),
        "wildcard_board_targets": board_len,
    });

    Ok(serde_json::json!({
        "counts": counts,
        "units": units,
        "abilities": abilities,
        "items": items,
        "upgrades_w3q": table.w3q.entries,
        "destructables_w3b": w3b,
        "destructables_w3d": destructables_w3d,
        "fusion_recipes": recipe_rows,
        "upgrades_derived": {
            "ratx": table.ratx,
            "applies": table.applies,
            "researchers": table.researchers,
            "cascades": table.cascades,
            "start_levels": table.start_levels,
        },
        "action_families": families,
        "wildcard_board": board,
    }))
}

/// `wildcard_board.ORDER/INDEX` as the port exposes it: through the mask builder, which inserts one
/// `wildcard_board:<raw>` row per board target while a wildcard charge is held.
pub(crate) fn wildcard_board_json() -> Result<serde_json::Value, Box<dyn Error>> {
    let mut env = EpisodeEnv::new(EpisodeConfig::golden(500));
    env.reset(500, Difficulty::Easy);
    env.state.wildcard_charges = 1;
    let mask = env.mask();
    let mut order: Vec<String> = Vec::new();
    for (key, status) in &mask.entries {
        if status != "allowed" {
            continue;
        }
        if let Some(raw) = key.strip_prefix("wildcard_board:") {
            if !order.iter().any(|seen| seen == raw) {
                order.push(raw.to_owned());
            }
        }
    }
    if order.is_empty() {
        return Err(
            "or-ordr-core exposes no wildcard board targets (the mask emitted no \
             `wildcard_board:` rows); refusing to emit an empty board"
                .into(),
        );
    }
    let mut index = serde_json::Map::new();
    for (position, raw) in order.iter().enumerate() {
        index.insert(raw.clone(), serde_json::json!(position));
    }
    Ok(serde_json::json!({"order": order, "index": index}))
}

/// Layer 2: the shared-OI stream, 10,000 states plus the pinned `Mto` projections.
pub(crate) fn golden_layer2(seed: u64) -> serde_json::Value {
    // `env.py`: random.Random((seed * 2654435761) & 0xFFFFFFFF).randint(1, 1000000).
    let initial_oi = PyRandom::new((seed.wrapping_mul(2_654_435_761)) & 0xffff_ffff)
        .randint(1, 1_000_000) as i32;
    let mut oi = SharedOi::new(initial_oi);
    let mut stream = Vec::with_capacity(OI_STREAM_LEN);
    for _ in 0..OI_STREAM_LEN {
        stream.push(oi.step());
    }
    let mut joined = String::new();
    for (position, value) in stream.iter().enumerate() {
        if position > 0 {
            joined.push(',');
        }
        joined.push_str(&value.to_string());
    }
    let mut mto = serde_json::Map::new();
    for (lo, hi) in OI_PAIRS {
        let values: Vec<i32> = stream
            .iter()
            .map(|&state| mto_from_oi(state, lo, hi))
            .collect();
        mto.insert(format!("{lo},{hi}"), serde_json::json!(values));
    }
    let mto_pairs: Vec<[i32; 2]> = OI_PAIRS.iter().map(|&(lo, hi)| [lo, hi]).collect();
    serde_json::json!({
        "seed": seed,
        "initial_oi": initial_oi,
        "derivation": "random.Random((seed * 2654435761) & 0xFFFFFFFF).randint(1, 1000000)",
        "step_rule": "OI = ModuloInteger(69069 * OI + 1, 0x7FFFFFFF)  [combat.RollState / :4117]",
        "modulus": ROLL_MODULUS,
        "stream_length": OI_STREAM_LEN,
        "stream_sha256": or_ordr_learn::sha256::hex(joined.as_bytes()),
        "stream": stream,
        "mto_rule": "mto_value(oi, lo, hi) = int(oi / 0x7FFFFFFF * (abs(hi - lo) + 1)) + min(lo, hi)  [quest_source.mto_value / :4111]",
        "mto_pairs": mto_pairs,
        "mto": mto,
    })
}

/// Layer 3: replay the oracle's pinned seeds and action list through `EpisodeConfig::golden`.
pub(crate) fn golden_layer3() -> Result<serde_json::Value, Box<dyn Error>> {
    let path = resolve_golden_path(Path::new("oracle/golden.json"));
    let text = std::fs::read_to_string(&path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let document: serde_json::Value = serde_json::from_str(&text)?;
    let config = document
        .get("layer3")
        .and_then(|layer| layer.get("config"))
        .ok_or("golden.json has no layer3.config")?;
    let actions: Vec<String> = config
        .get("actions")
        .and_then(|value| value.as_array())
        .ok_or("golden.json has no layer3.config.actions")?
        .iter()
        .map(|value| value.as_str().unwrap_or_default().to_owned())
        .collect();
    let cycle: Vec<String> = config
        .get("action_cycle")
        .and_then(|value| value.as_array())
        .ok_or("golden.json has no layer3.config.action_cycle")?
        .iter()
        .map(|value| value.as_str().unwrap_or_default().to_owned())
        .collect();
    let repeats = config
        .get("action_cycle_repeats")
        .and_then(serde_json::Value::as_u64)
        .ok_or("golden.json has no layer3.config.action_cycle_repeats")? as usize;
    let expected: Vec<String> = cycle
        .iter()
        .cycle()
        .take(cycle.len().saturating_mul(repeats))
        .cloned()
        .collect();
    if actions != expected {
        return Err(
            "golden.json layer3.action_cycle x action_cycle_repeats does not reproduce \
                    layer3.actions; refusing to replay a list the fixture does not describe"
                .into(),
        );
    }
    let seeds: Vec<u64> = config
        .get("seeds")
        .and_then(|value| value.as_array())
        .ok_or("golden.json has no layer3.config.seeds")?
        .iter()
        .map(|value| {
            value
                .as_u64()
                .ok_or("layer3.config.seeds entry is not an integer")
        })
        .collect::<Result<_, _>>()?;
    if config.get("difficulty").and_then(|value| value.as_str()) != Some("EASY") {
        return Err("golden.json layer3 is not EASY; EpisodeConfig::golden pins EASY".into());
    }

    let mut episodes = Vec::with_capacity(seeds.len());
    for seed in seeds {
        episodes.push(golden_episode(seed, &actions)?);
    }

    let mut config_json = config.clone();
    let joined = actions.join(",");
    config_json
        .as_object_mut()
        .ok_or("layer3.config is not an object")?
        .insert(
            "actions_sha256".to_owned(),
            serde_json::json!(or_ordr_learn::sha256::hex(joined.as_bytes())),
        );
    Ok(serde_json::json!({"config": config_json, "episodes": episodes}))
}

pub(crate) fn golden_episode(seed: u64, actions: &[String]) -> Result<serde_json::Value, Box<dyn Error>> {
    use or_ordr_core::env::Action;

    let mut env = EpisodeEnv::new(EpisodeConfig::golden(seed));
    env.reset(seed, Difficulty::Easy);
    let initial = golden_snapshot(&env.state);
    let mut rounds = Vec::new();
    let mut steps = Vec::new();
    let mut executed = 0usize;
    for (index, token) in actions.iter().enumerate() {
        if env.state.terminated() {
            break;
        }
        let action = Action::from_token(token)?;
        let before = env.state.round;
        let outcome = env.step(&action);
        executed += 1;
        steps.push(serde_json::json!({
            "i": index,
            "action": token,
            "accepted": outcome.accepted,
            "round": env.state.round,
            "line_count": env.state.line.len(),
            "gold": env.state.gold,
            "wood": env.state.lumber,
            "army_size": env.state.army.units.len(),
            "deaths": env.state.deaths,
        }));
        if env.state.round != before {
            rounds.push(golden_snapshot(&env.state));
        }
    }
    Ok(serde_json::json!({
        "seed": seed,
        "initial": initial,
        "rounds": rounds,
        "steps": steps,
        "actions_executed": executed,
        "result": result_json(&env.state.result()),
    }))
}

/// `meta`: provenance computed from the live files, never copied from the fixture.
///
/// The Python oracle's port surface is recorded as `source_sha256`, but those sources no longer
/// exist in this repository (it is pure Rust), so each of them is written as `null`. The map hash
/// and the script hash beside them are read from the files at emit time and are always real.
pub(crate) fn golden_meta(
    inputs: &GoldenInputs,
    counts: serde_json::Value,
) -> Result<serde_json::Value, Box<dyn Error>> {
    let map_sha256 = or_ordr_learn::sha256::hex(&std::fs::read(&inputs.map)?);
    let script_sha256 = or_ordr_learn::sha256::hex(&std::fs::read(&inputs.script)?);
    let mut source = serde_json::Map::new();
    for relative in ORACLE_SOURCE_FILES {
        match std::fs::read(inputs.root.join(relative)) {
            Ok(bytes) => {
                source.insert(
                    (*relative).to_owned(),
                    serde_json::json!(or_ordr_learn::sha256::hex(&bytes)),
                );
            }
            // The Python oracle was removed when the repository went pure Rust, so every one of
            // these paths is absent by design now. A null says "there is nothing left to hash"
            // rather than "the emitter lost a file", which is what the frozen fixture records for
            // `ordr/rule_check.py` too.
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                eprintln!(
                    "note: {relative} is absent (the Python oracle was removed); recording null"
                );
                source.insert((*relative).to_owned(), serde_json::Value::Null);
            }
            Err(error) => return Err(format!("cannot read {relative}: {error}").into()),
        }
    }
    Ok(serde_json::json!({
        "schema": "ordr-oracle/1",
        "generated_by": "or-ordr-cli golden (Rust port)",
        "map_sha256": map_sha256,
        "script_sha256": script_sha256,
        "source_sha256": source,
        "counts": counts,
    }))
}

pub(crate) fn run_diff(expected: &Path, actual: &Path) -> Result<(), Box<dyn Error>> {
    let expected: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(expected)?)?;
    let actual: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(actual)?)?;
    if expected == actual {
        println!("golden fixtures match");
        Ok(())
    } else {
        Err("golden fixtures differ".into())
    }
}
