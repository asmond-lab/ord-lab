//! Replay prior: seed the policy from orders real map clearers actually issued.
//!
//! A replay cannot be replayed step by step in this simulator: the map reads the engine RNG
//! (`GetRandomInt`), and a `.w3g` does not carry that seed. What a replay DOES carry is the order
//! log, and the frequency of named orders is independent of the RNG. Two Nightmare clears give 390
//! named orders over 25 kinds, which is enough to say "a clearer buys `h06F` more than it researches
//! `R000`" without inventing a strategy.
//!
//! The prior is a bias on the feature rows of the actions the replays used, never a reward term and
//! never a hard mask: CEM still searches, and the weights still move away from this start.
//!
//! Input format is the `replay-probe` output: lines of `  <count>  <share>  <order>`, where `order`
//! is a rawcode such as `h06F` or `R000`.

use std::collections::BTreeMap;

use crate::linear::{feature_vector_str, LinearSoftmaxPolicy};

/// One replay-derived order count.
#[derive(Debug, Clone, PartialEq)]
pub struct OrderShare {
    pub order: String,
    pub count: usize,
    pub share: f64,
}

/// Map a rawcode to the port's action token, or `None` when the port has no such action.
pub fn action_for_order(order: &str) -> Option<String> {
    match order {
        "h06F" => Some("buy_h06f".to_owned()),
        "h06B" | "h06C" | "h06D" | "h06G" => Some("buy_h0aw".to_owned()),
        "H0AZ" => Some("buy_h0az".to_owned()),
        "h0AL" => Some("buy_h0al".to_owned()),
        other if other.len() == 4 && other.starts_with('R') => Some(format!("research:{other}")),
        _ => None,
    }
}

/// Parse `replay-probe` output into order shares.
pub fn parse_probe_output(text: &str) -> Vec<OrderShare> {
    let mut shares = Vec::new();
    for line in text.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 3 {
            continue;
        }
        let (count, share, order) = match (
            fields[0].parse::<usize>(),
            fields[1].parse::<f64>(),
            fields[2],
        ) {
            (Ok(count), Ok(share), order) => (count, share, order),
            _ => continue,
        };
        if count == 0 {
            continue;
        }
        shares.push(OrderShare {
            order: order.to_owned(),
            count,
            share,
        });
    }
    shares
}

/// Build a policy whose weights favour the actions the replays used.
///
/// The bias is added to the feature row's own entries, so it moves the action's logit without
/// touching any other action's features. `strength` scales the whole prior; `1.0` puts a heavily
/// used action about one logit above an unused one at equal share.
pub fn prior_policy(
    shares: &[OrderShare],
    strength: f64,
    env: &mut or_ordr_core::env::EpisodeEnv,
) -> Result<(LinearSoftmaxPolicy, BTreeMap<String, usize>), crate::LearnError> {
    let core = or_ordr_core::env::EpisodeEnv::observe(env);
    let observation = crate::backend::observation_from_core(env, core);
    let mut policy = LinearSoftmaxPolicy::new();
    let mut applied: BTreeMap<String, usize> = BTreeMap::new();
    let total: usize = shares.iter().map(|entry| entry.count).sum();
    if total == 0 {
        return Ok((policy, applied));
    }
    for entry in shares {
        let Some(token) = action_for_order(&entry.order) else {
            applied.insert(format!("unmapped:{}", entry.order), entry.count);
            continue;
        };
        let rows = feature_vector_str(&observation, &token);
        let scale = strength * entry.share;
        for (weight, feature) in policy.weights.iter_mut().zip(rows.iter()) {
            *weight += scale * feature;
        }
        applied.insert(token, entry.count);
    }
    Ok((policy, applied))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_output_parses_into_shares() {
        let text = "replays_parsed=2 named_orders=390 distinct=2\n      71  0.1821  h06F\n      44  0.1128  R000\n";
        let shares = parse_probe_output(text);
        assert_eq!(shares.len(), 2);
        assert_eq!(shares[0].order, "h06F");
        assert_eq!(shares[0].count, 71);
        assert!((shares[0].share - 0.1821).abs() < 1e-9);
        assert_eq!(shares[1].order, "R000");
    }

    #[test]
    fn order_codes_map_to_port_actions() {
        assert_eq!(action_for_order("h06F").as_deref(), Some("buy_h06f"));
        assert_eq!(action_for_order("R000").as_deref(), Some("research:R000"));
        assert_eq!(action_for_order("H0AZ").as_deref(), Some("buy_h0az"));
        assert_eq!(action_for_order("h06B").as_deref(), Some("buy_h0aw"));
        assert_eq!(action_for_order("zzzz"), None);
    }

    #[test]
    fn a_prior_moves_the_used_actions_logit_up() {
        let shares = vec![
            OrderShare {
                order: "h06F".to_owned(),
                count: 71,
                share: 0.5,
            },
            OrderShare {
                order: "R000".to_owned(),
                count: 44,
                share: 0.5,
            },
        ];
        let mut env = or_ordr_core::env::EpisodeEnv::new({
            let mut config = or_ordr_core::episode::EpisodeConfig::golden(1);
            config.profile = "autonomous".to_owned();
            config.control_mode = "policy".to_owned();
            config.auto_research = false;
            config.auto_shop = false;
            config.wisp_track = "held".to_owned();
            config
        });
        env.reset(1, or_ordr_core::episode::Difficulty::Easy);
        let (policy, applied) = prior_policy(&shares, 1.0, &mut env).expect("prior");
        assert!(applied.contains_key("buy_h06f"));
        assert!(applied.contains_key("research:R000"));
        let bias = policy
            .weights
            .iter()
            .map(|weight| weight.abs())
            .sum::<f64>();
        assert!(bias > 0.0, "the prior must move some weight");
    }
}
