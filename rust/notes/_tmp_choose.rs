/// `wisp_probe::choose`, verbatim: the first legal token in the probe's fixed priority order.
fn choose(actions: &[String]) -> Option<&str> {
    let first =
        |pred: &dyn Fn(&str) -> bool| actions.iter().find(|token| pred(token)).map(String::as_str);
    let named = |wanted: &[&str]| {
        wanted.iter().find_map(|want| {
            actions
                .iter()
                .find(|token| token.as_str() == *want)
                .map(String::as_str)
        })
    };
    first(&|token| token == "open_evolution")
        .or_else(|| first(&|token| token.starts_with("fuse:")))
        .or_else(|| first(&|token| token == "open_wisp"))
        .or_else(|| first(&|token| token.starts_with("select_wisp:")))
        .or_else(|| first(&|token| token.starts_with("trait:")))
        .or_else(|| first(&|token| token.starts_with("research:")))
        .or_else(|| first(&|token| token == "buy_h0ax"))
        .or_else(|| first(&|token| token == "buy_h0aw"))
        .or_else(|| named(&["buy_h0az", "buy_h06f"]))
        .or_else(|| first(&|token| token == "buy_supply"))
        .or_else(|| first(&|token| token == "buy_wood"))
        .or_else(|| first(&|token| token.starts_with("wildcard") || token.starts_with("dig")))
        .or_else(|| named(&["open_e01A:Gc", "open_e01A:mc", "open_e01A:rc"]))
        .or_else(|| first(&|token| token.starts_with("open_e01A:")))
        .or_else(|| first(&|token| token.starts_with("open_e0")))
        .or_else(|| named(&["navi:gPo:3", "navi:gPo:2", "navi:gPo:1"]))
        .or_else(|| first(&|token| token.starts_with("navi:")))
        .or_else(|| first(&|token| token == "advance"))
        .or_else(|| actions.first().map(String::as_str))
}


fn play_probe_order(seed: u64) -> (bool, u32, bool, BTreeSet<String>, Vec<Observation>) {
    let mut env = make_env(seed);
    let mut seen_tokens: BTreeSet<String> = BTreeSet::new();
    let mut observations: Vec<Observation> = Vec::new();
    let mut steps = 0usize;
    // `wisp_probe` reads `env.mask().actions` directly; `Sim::legal_actions` runs `prioritize`,
    // which drops unsupported tokens and re-sorts. The probe's `choose` depends on raw mask order,
    // so using the learner's filtered list would replay a different policy.
    let mut last_key: Option<Vec<i64>> = None;
    let mut quiet = 0usize;
    while steps < MAX_STEPS {
        let observation = Sim::observe(&mut env);
        let legal: Vec<String> = env.mask().actions;
        seen_tokens.extend(legal.iter().cloned());
        if steps.is_multiple_of(40) && observations.len() < 24 {
            observations.push(observation.clone());
        }
        let key = fingerprint_of(&observation);
        if Some(&key) == last_key.as_ref() {
            quiet += 1;
            if quiet >= STALL_LIMIT {
                return (
                    false,
                    observation.round as u32,
                    true,
                    seen_tokens,
                    observations,
                );
            }
        } else {
            quiet = 0;
            last_key = Some(key);
        }
        let Some(token) = choose(&legal).map(str::to_owned) else {
            return (
                false,
                observation.round as u32,
                false,
                seen_tokens,
                observations,
            );
        };
        let action = Action::from_token(&token).expect("mask tokens parse");
        let outcome = env.step(&action);
        steps += 1;
        if env.state.terminated() {
            let won = env.state.result().win;
            let round = env.state.round;
            return (won, round, false, seen_tokens, observations);
        }
        if !outcome.accepted {
            // `wisp_probe` counts these; a rejected token here would mean the harness diverged.
            return (
                false,
                observation.round as u32,
                false,
                seen_tokens,
                observations,
            );
        }
    }
    let observation = Sim::observe(&mut env);
    (
        false,
        observation.round as u32,
        false,
        seen_tokens,
        observations,
    )
}

/// Every observable resource, so a repeated fingerprint really proves a cycle.
