"""Explicit heuristic teacher over currently legal policy actions.

Decisions use the current env state plus the same cited heuristic rules
(buy_upgrades / fuse scoring, pick_target-informed ship keep and gamble
reserve, and current-state advance_target/_plan recipe sequences emitted
as fuse:<ability>). No future rolls, no recorded-trace playback, and
nothing here is added to learned-model features.

Teacher-only access, not observe() / learner features:
- env.have_r00h (current R00H gate) for prospective_levels, same as the
  heuristic planner.
- reserved ingredient holds computed from the current army via the cited
  _plan walk when no plan step applies this tick.
- pick_target's recipe id stays internal; it is not written into observe().
"""
from __future__ import annotations

from ordr import episode as ep
from ordr.linear_policy import policy_legal_actions

MISSING_ACTIONS = (
    {'name': 'otama', 'reason': 'Fbo/A0LQ +16 wood on h05P is not a policy action'},
    {'name': 'dwt', 'reason': 'h0AL trait purchase is not a policy action'},
    {'name': 'out', 'reason': 'OUT_CASTER copy (h08S/A114) is not a policy action'},
    {'name': 'hangbeop', 'reason': 'wildcard/긴급소집 duplication is not a policy action'},
)

TIMING_LIMITATIONS = (
    {
        'name': 'in_combat_h0az_h06f',
        'reason': (
            'H0AZ/h06F purchases occur after combat attack rolls in the tick loop; '
            'pre-advance buy_h0az/buy_h06f would consume shop RNG before those rolls'
        ),
    },
)

GAMBLE_ACTIONS = {
    'h06D': 'gamble_h06D',
    'h06C': 'gamble_h06C',
    'h069': 'gamble_h069',
}

# POLICY switch, not a map rule. When True the teacher takes the best legal fusion whenever
# the plan offers none (see best_available_fuse). It defaults to False because it was measured
# and lost: EASY seeds 1000-1009 fall 3 wins -> 0, mean rounds 35.0 -> 31.3, mean final line
# 75.4 -> 110.7; NORMAL 0 -> 0 wins, 30.4 -> 28.5 rounds, 106.9 -> 110.4 line. The legal
# fusions the plan declines are not free power: at the EASY seed 1000 loss point all 9 legal
# gold-0/wood-0 recipes consume units inside the current plan target's recipe tree, they add
# only +2.9% army DPS together, and spending them starves the 전설 target (A0NE: 243k DPS)
# that the plan is assembling from a 62k-DPS army. Set True to reproduce the A/B numbers.
#
# Guard tried and rejected: vetoing fallback recipes that consume a unit inside the plan
# target's producer tree. It suppressed almost every fallback (1-2 actions per 10 episodes)
# and still scored 2 wins vs the 3-win baseline. Round-window (r>=28/30/32), per-episode
# budget (3/10/20), idle-only, dead-target and duplicate-only guards were measured too; every
# one of them scored <= the baseline. None is shipped.
FUSE_FALLBACK = False


def current_missing_opportunities(env):
    found = []
    if ep.USE_OTAMA and any(attacker.raw == ep.OTAMA and id(attacker) not in env.otama_used for attacker in env.army):
        found.append('otama')
    if ep.USE_DWT and env.graduated and not env.dwt_bought and env.res['gold'] >= ep.TRAIT_COST:
        found.append('dwt')
    if ep.USE_OUT and env.graduated and any(attacker.raw == ep.OUT_CASTER for attacker in env.army):
        found.append('out')
    if ep.HANGBEOP == '긴급소집' and env.r >= ep.HANGBEOP_ROUND and env.wildcards == 0:
        specials = [attacker.raw for attacker in env.army if ep.is_special(attacker.raw)]
        if specials:
            found.append('hangbeop')
    return found


def preview_current_plan(army, res, have_r00h):
    """First cited recipe ability current advance_target/apply_steps would apply.

    Also returns the reserved holds that walk would record when no step applies.
    Reads army/res only; does not mutate them and does not call apply_steps.
    """
    reserved = {}
    if not ep.PLAN:
        return None, reserved
    target = ep.pick_target(army, ep.prospective_levels(have_r00h))
    if not target:
        return None, reserved
    partial = {}
    for key, count in target[1].items():
        for _ in range(count):
            have = {}
            for attacker in army:
                have[attacker.raw] = have.get(attacker.raw, 0) + 1
            for held, held_count in reserved.items():
                have[held] = have.get(held, 0) - held_count
            acc = []
            if ep._plan(key, have, ep.PLAN_DEPTH, acc):
                if acc and ep.can_pay(res, acc):
                    return acc[0][0], reserved
                owned = sum(1 for attacker in army if attacker.raw == key)
                if owned > reserved.get(key, 0):
                    reserved[key] = reserved.get(key, 0) + 1
            else:
                before = dict(have)
                after = dict(have)
                ep._miss(key, after, ep.PLAN_DEPTH)
                for unit, owned_count in before.items():
                    held = owned_count - after.get(unit, 0)
                    if held > 0:
                        partial[unit] = partial.get(unit, 0) + held
    for unit, held in partial.items():
        reserved[unit] = reserved.get(unit, 0) + held
    ingredients_ready = all(
        sum(1 for attacker in army if attacker.raw == key) >= need
        for key, need in target[1].items()
    )
    reserved_ok = not any(item not in target[1] for item in reserved)
    if ingredients_ready and reserved_ok and ep.can_pay(res, [target]):
        return target[0], reserved
    return None, reserved


def next_plan_recipe_ability(army, res, have_r00h):
    """Return the next cited recipe ability id, or None. Does not mutate."""
    ability, _reserved = preview_current_plan(army, res, have_r00h)
    return ability


# ---------------------------------------------------------------------------------------------
# Deep-target chain mode (POLICY switch, not a map rule).
#
# Default None = today's behaviour: no reservation, no forced build, no extra state touched.
# Set to a rawcode (e.g. 'h03M') to hold the PO/UV commons the target's recipe tree still needs
# and build the tree bottom-up the moment its leaf multiset is in stock.
#
# Measured motive: EASY opens 55-85 PO commons per episode and h03M needs exactly 42
# (h001 1, h002 8, h003 9, h004 6, h005 2, h006 1, h007 3, h008 8, h009 4, verified by recursion
# in scratch/true_leaves.py). The unchanged teacher fuses 24-52 times per episode and spends
# those leaves on +100..+400 DPS intermediates, so the multiset is never satisfied. One h03M is
# 2,612,305 planned DPS; EASY round 35 needs ~119,077 raw. The tree is 21 recipes / 29 zero-gold
# steps / depth 4, and the build completes in a single tick.
DEEP_CHAIN_TARGET = None
# Round from which chain steps may be applied. Default 0 = build as soon as the multiset allows.
DEEP_CHAIN_BUILD_ROUND = 0


def chain_need(env, target=None):
    """chain_state() over the env's current army."""
    target = target or DEEP_CHAIN_TARGET
    counts: dict = {}
    for attacker in env.army:
        counts[attacker.raw] = counts.get(attacker.raw, 0) + 1
    if not target:
        return {'target': None, 'counts': counts, 'ready': [], 'reserved': {},
                'need': {}, 'other_need': {}, 'satisfiable': False, 'complete': False}
    state = chain_state(counts, target, done=getattr(env, 'deep_chain_applied', None))
    state['counts'] = counts
    return state


def chain_state(counts: dict, target: str, done: dict | None = None):
    """Plan `target` against `counts`: what to build now, and what must not be spent.

    Returns:
      ready        chain recipes whose whole subtree is payable from stock right now, in an
                   order that can be applied directly (see ep.chain_ready). The list ends with
                   the target recipe itself.
      satisfiable  True when the whole tree is covered by stock - the "multiset satisfied"
                   signal the evidence table reports, and the precondition for `ready`.
      complete     True when the target unit is already owned.
      reserved     {raw: n} units an OFF-chain fusion may not take: every input the remaining
                   plan still eats, capped by what is owned.
      need         {leaf: n} leaves the remaining build still has to acquire from wisp draws.
    """
    body = ep.leaf_multiset(target)
    walked, missing, _leftover, _covered = ep.chain_partial(counts, target)
    complete = counts.get(target, 0) > 0
    # Reserve EVERY input the remaining plan still eats - leaves and already-built chain
    # intermediates alike - capped by what is owned. Leaves only was measured and is not enough:
    # the greedy fallback then eats the intermediates themselves, so a tree that has already
    # produced h020 (7,464 planned DPS) loses it again and never converges.
    reserved = {raw: min(counts.get(raw, 0), n) for raw, n in walked.items()}
    need = {k: v for k, v in missing.items() if k in body}
    other = {k: v for k, v in missing.items() if k not in body}
    return {'target': target,
            'ready': [] if complete else ep.chain_ready(counts, target, done),
            'reserved': reserved,
            'need': need,
            'other_need': other,
            'satisfiable': not missing,
            'complete': complete}


def chain_allowed(state, ability: str) -> bool:
    """True when `ability` may fire under the reservation.

    Passes when it is a subtree step that is ready right now (including the target itself), or
    when it consumes nothing the reservation is holding. Everything else is the leaf destruction
    this mode exists to stop.
    """
    if ability in (state.get('ready') or ()):
        return True
    reserved = state.get('reserved') or {}
    if not reserved:
        return True
    counts = state.get('counts') or {}
    rc = ep.recipe_by_ability().get(ability)
    if rc is None:
        return True
    return not any(counts.get(k, 0) - reserved.get(k, 0) < n for k, n in rc[1].items())


def _chain_blocked_ability(state, ability: str) -> bool:
    """Inverse of chain_allowed, for the call sites that filter a candidate."""
    return not chain_allowed(state, ability)


def chain_blocked(state, mask) -> list:
    """Legal fusions the gate refuses, with the units it would have eaten.

    This is the behavioural change being measured: each of these would have fired under the
    unchanged teacher. Returns [(ability, {raw: n})].
    """
    counts = state.get('counts') or {}
    reserved = state.get('reserved') or {}
    byab = ep.recipe_by_ability()
    out = []
    for ability in mask.get('available_fuses', ()):
        if chain_allowed(state, ability):
            continue
        rc = byab.get(ability) or (None, {}, 0, 0, None)
        hit = {k: n for k, n in (rc[1] or {}).items()
               if counts.get(k, 0) - reserved.get(k, 0) < n}
        out.append((ability, hit))
    return out


def best_available_fuse(env, mask, reserved=None, blocked=None):
    """Highest planned-DPS legal fusion as (gain, ability), or None when none adds power.

    POLICY choice, not a map rule. The map does not require the teacher to leave a legal
    조합 unused, and the EASY seed 1000 loss ends with 9 gold-0/wood-0 recipes still legal.
    Every modelled recipe turns 2-7 ingredient units into exactly one unit, so a positive
    gain (output DPS minus ingredient DPS at prospective upgrade levels) is a strict power
    increase at the same one-slot cost - hence the gain ranking instead of an arbitrary
    legal recipe. Ranked by gain, not by raw output DPS, so a recipe that trades four cheap
    units for one slightly stronger unit loses to one that upgrades two into a much stronger.

    Callers decide when it may fire; on its own this does not read env state beyond
    have_r00h, and it does not mutate env.
    """
    legal = set(mask.get('available_fuses', ()))
    if not legal:
        return None
    held = reserved or {}
    plan_lv = ep.prospective_levels(env.have_r00h) if ep.PLAN else None
    best = None
    for ability, units, _gold, _wood, out in ep.recipes():
        if ability not in legal or any(unit in held for unit in units):
            continue
        if blocked is not None and blocked(ability):
            continue
        gain = sum(ep.unit_dps(raw, plan_lv) * n for raw, n in out)
        gain -= sum(ep.unit_dps(raw, plan_lv) * n for raw, n in units.items())
        if gain <= 0:
            continue
        if best is None or gain > best[0]:
            best = (gain, ability)
    return best


# ---------------------------------------------------------------------------------------------
# Surplus sales (Kdt(12) :83544-:83547). POLICY, not a map rule: the map fixes what a sale pays
# (ep.SELL_WISPS / ep.SELL_WISP_CHANCE); WHICH surplus unit to sell is a player decision.
#
# A unit is surplus when the current plan target does not reserve it. `reserved` is the same walk
# preview_current_plan/chain_state use, so a unit the plan still eats is never offered for sale.
#
# The gate is DPS-equivalence, not a tuned threshold: one sale removes exactly one unit and pays
# `ep.sell_value(tag)` random wisps, so the sale only survives when
#
#     sell_value(tag) * ep.wisp_draw_dps()  >=  unit_dps(sold unit)
#
# i.e. the wisps it pays can at least replace the DPS it destroyed. Measured on EASY the four sell
# rarities are 69-46,151 planned DPS against a 31-DPS mean common wisp draw, so uncommon/loot/rare
# sales only clear the bar on a duplicate-or-better, while a special sale is a clear loss at any
# count. SELL_REQUIRE_REPLACEMENT=False sells anyway to reproduce the raw faucet measurement.
# ---------------------------------------------------------------------------------------------
SELL_SURPLUS_UNITS = True  # set False to expose the masks without the teacher ever using them
SELL_REQUIRE_REPLACEMENT = True  # only sell when the wisps paid can replace the sold unit's DPS


def sell_surplus(env, mask, reserved):
    """Best legal sale whose wisps can replace the unit it consumes, or None."""
    if not SELL_SURPLUS_UNITS or getattr(env, 'profile', 'compat') != 'autonomous':
        return None
    reserved = reserved or {}
    counts: dict = {}
    for attacker in env.army:
        counts[attacker.raw] = counts.get(attacker.raw, 0) + 1
    try:
        levels = ep.prospective_levels(getattr(env, 'have_r00h', False))
    except Exception:
        levels = None
    draw = ep.wisp_draw_dps(levels)
    best = None
    for attacker in env.army:
        tag = ep.sell_tag(attacker.raw)
        if tag not in ep.SELL_RARITIES:
            continue
        action = f'sell:{tag}:{attacker.uid}'
        if mask.get(action) != 'allowed':
            continue
        if counts.get(attacker.raw, 0) <= reserved.get(attacker.raw, 0):
            continue  # every owned copy is held by the plan
        if SELL_REQUIRE_REPLACEMENT:
            bought = ep.sell_value(tag) * draw
            if bought < ep.unit_dps(attacker.raw, levels):
                continue  # the wisps cannot replace the unit this sale destroys
            score = (bought / max(1.0, ep.unit_dps(attacker.raw, levels)), -attacker.uid)
        else:
            score = (ep.sell_value(tag), -attacker.uid)
        if best is None or score > best[0]:
            best = (score, action)
    return best[1] if best else None


def _ship_keep(env):
    if not ep.PLAN:
        return 0
    env._sync_levels()
    target = ep.pick_target(env.army, ep.prospective_levels(env.have_r00h))
    if not target:
        return 0
    return target[1].get(ep.SHIP, 0)


def _gamble_plan(env):
    reserve = 0
    order = ep.GAMBLE_ORDER
    if ep.PLAN:
        env._sync_levels()
        planned = ep.pick_target(env.army, ep.prospective_levels(env.have_r00h))
        if planned:
            if ep.TARGET_WOOD_RESERVE:
                reserve = planned[3]
            if any(item in ('h05X', 'h05Y') for item in planned[1]) and 'h06D' in ep.GAMBLE_ORDER:
                order = tuple(item for item in ('h06D',) + ep.GAMBLE_ORDER if item in set(ep.GAMBLE_ORDER))
                seen = set()
                order = tuple(item for item in order if not (item in seen or seen.add(item)))
    return reserve, order


def choose_teacher_action(env):
    """Return one legal policy action derived from current state, plus metadata."""
    skipped = current_missing_opportunities(env)
    meta = {
        'basis': 'current env observation/state and cited heuristic rules',
        'skipped_missing': skipped,
        'timing_limitations': [item['name'] for item in TIMING_LIMITATIONS],
    }
    mask = env.mask()
    # --- deep-target chain mode: build every ready subtree, and gate off-chain fusions.
    chain = None
    chain_holds: dict = {}
    if DEEP_CHAIN_TARGET and not env.graduated:
        chain = chain_need(env)
        chain_holds = chain.get('reserved') or {}
        meta['deep_chain'] = {
            'target': DEEP_CHAIN_TARGET,
            'need': sum(chain['need'].values()) + sum(chain.get('other_need', {}).values()),
            'satisfiable': bool(chain['satisfiable']),
            'complete': bool(chain['complete']),
            'reserved': sum(chain_holds.values()),
            'ready': len(chain.get('ready') or ()),
            'blocked': len(chain_blocked(chain, mask)),
        }
        # Apply every chain step whose ingredients are in stock right now. Applying the whole
        # ready prefix in one tick keeps the build ahead of the lane pressure: each step is a
        # strict upgrade (h00D 150 -> h00B 401 -> h020 7,464 DPS) and costs 0 gold / 0 wood, so
        # waiting only risks the leaves being eaten by a later tick's off-chain fallback.
        applied = 0
        log = env.deep_chain_applied
        while not env.terminated and env.r >= DEEP_CHAIN_BUILD_ROUND:
            counts = {}
            for attacker in env.army:
                counts[attacker.raw] = counts.get(attacker.raw, 0) + 1
            # chain_ready returns an ordered list that is feasible end-to-end and already
            # charged against the tree's multiplicity, so apply the whole list rather than one
            # entry: re-deriving it per step lost the remaining budget and stalled the build
            # (measured: h03M finished at round 8 with all leaves granted instead of round 1).
            ready = [ab for ab in ep.chain_ready(counts, DEEP_CHAIN_TARGET, log)
                     if ab in env.mask().get('available_fuses', ())]
            if not ready:
                break
            progressed = False
            for ability in ready:
                if env.terminated:
                    break
                if ability not in env.mask().get('available_fuses', ()):
                    continue
                log[ability] = log.get(ability, 0) + 1
                env.step('fuse:' + ability)
                applied += 1
                progressed = True
            mask = env.mask()
            if not progressed:
                break
        if applied:
            chain = chain_need(env)
            chain_holds = chain.get('reserved') or {}
            mask = env.mask()
            meta['deep_chain']['built_steps'] = applied
            meta['deep_chain']['ready'] = 0
            meta['deep_chain']['reserved'] = sum(chain_holds.values())
        meta['deep_chain']['built'] = sum(1 for a in env.army if a.raw == DEEP_CHAIN_TARGET)
        if env.terminated:
            return 'noop', meta
    if mask.get('buy_supply') == 'allowed':
        return 'buy_supply', meta
    if (
        env.graduated
        and env.wood_stock
        and env.res['gold'] >= ep.WOOD_BUY_COST + ep.MID_GOLD
        and mask.get('buy_wood') == 'allowed'
    ):
        return 'buy_wood', meta
    if env.graduated and env.rare_left and env.res['gold'] >= ep.RARE_COST and mask.get('buy_rare') == 'allowed':
        return 'buy_rare', meta
    if ep.SELL_SHIPS:
        extra = sum(1 for attacker in env.army if attacker.raw == ep.SHIP) - _ship_keep(env)
        if extra > 0 and mask.get('sell_ship') == 'allowed':
            return 'sell_ship', meta
    if mask.get('open_wisp') == 'allowed':
        return 'open_wisp', meta
    if mask.get('open_evolution') == 'allowed':
        return 'open_evolution', meta
    if mask.get('select_wisp') == 'allowed':
        return 'select_wisp', meta
    env._sync_levels()
    plan_ability, plan_reserved = preview_current_plan(env.army, env.res, env.have_r00h)
    plan_holds = plan_reserved
    if chain_holds:
        plan_holds = dict(plan_reserved)
        for raw, n in chain_holds.items():
            plan_holds[raw] = max(plan_holds.get(raw, 0), n)
    # A sale pays randomly drawn wisps, which then cost nothing to turn into units; issuing it once per
    # teacher tick (before the fusion branches, which would otherwise consume the same unit) keeps the
    # conversion ahead of the plan's own shopping. The reservation above is what makes it safe: a unit
    # the plan still needs is never in the candidate set.
    sale = sell_surplus(env, mask, plan_holds)
    if sale is not None:
        meta['sale_source'] = 'surplus'
        return sale, meta
    if plan_ability:
        action = 'fuse:' + plan_ability
        if plan_ability in mask.get('available_fuses', []) and not (
                chain is not None and _chain_blocked_ability(chain, plan_ability)):
            meta['fuse_source'] = 'plan_target'
            return action, meta
        meta['plan_ability_unmasked'] = action
        # The plan step stays untaken this tick, but its held leaves stay protected in
        # `plan_holds`: the fallback must not spend units a later target recipe is gathering.
        plan_reserved = {}
    reserve, order = _gamble_plan(env)
    for kind in order:
        action = GAMBLE_ACTIONS[kind]
        gold_cost, wood_cost = {
            'h06D': (ep.HIGHU_GOLD, ep.HIGHU_WOOD),
            'h069': (ep.ABSALOM_GOLD, ep.ABSALOM_WOOD),
            'h06C': (ep.MID_GOLD, ep.MID_WOOD),
        }[kind]
        if env.res['gold'] >= gold_cost and env.res['wood'] - reserve >= wood_cost and mask.get(action) == 'allowed':
            return action, meta
    if env.r < 10 and mask.get('gamble_h06B') == 'allowed':
        return 'gamble_h06B', meta
    if mask.get('dig') == 'allowed':
        return 'dig', meta
    if mask.get('search') == 'allowed':
        return 'search', meta
    if ep.GREEDY_FUSE_UNTIL is None or env.r < ep.GREEDY_FUSE_UNTIL:
        env._sync_levels()
        plan_lv = ep.prospective_levels(env.have_r00h) if ep.PLAN else None
        ability = ep.choose_next_fuse(env.army, env.res, plan_lv, plan_reserved)
        if ability and chain is not None and _chain_blocked_ability(chain, ability):
            meta['deep_chain']['blocked_greedy'] = ability
            ability = None
        action = 'fuse:' + ability if ability else None
        if action and action.split(':', 1)[1] in mask.get('available_fuses', []):
            meta['fuse_source'] = 'greedy'
            return action, meta
        if action:
            meta['rejected'] = action
            raise RuntimeError('teacher fuse recipe not in current legal mask: ' + action)
    if FUSE_FALLBACK:
        # `plan_holds` (not the cleared `plan_reserved`) keeps the plan's held leaves out of
        # the fallback's ingredient set even on the tick where the plan step itself is unmasked.
        fallback = best_available_fuse(
            env, mask, plan_holds,
            (lambda ab: _chain_blocked_ability(chain, ab)) if chain is not None else None)
        if fallback is not None:
            meta['fuse_source'] = 'available_fallback'
            meta['fuse_gain'] = round(fallback[0], 3)
            return 'fuse:' + fallback[1], meta
    env._sync_levels()
    uid = ep.choose_next_upgrade(env.army, env.res, env.levels, env.have_r00h)
    if uid:
        action = 'research:' + uid
        if uid in mask.get('available_research', []):
            return action, meta
        raise RuntimeError('teacher research not in current legal mask: ' + action)
    if mask.get('advance') == 'allowed':
        return 'advance', meta
    raise RuntimeError('teacher found no legal action')


def play_teacher(env, max_actions=10000):
    skipped_seen = []
    steps = 0
    while not env.terminated:
        steps += 1
        if steps > max_actions:
            raise RuntimeError('teacher exceeded max_actions=%s' % max_actions)
        action, meta = choose_teacher_action(env)
        if meta.get('skipped_missing'):
            skipped_seen.append({'round': env.r, 'skipped': list(meta['skipped_missing']), 'next': action})
        fusions_before = env.fusions
        obs, _reward, _done, info = env.step(action)
        if not info.get('accepted'):
            raise RuntimeError('teacher action rejected: ' + action)
        if action.startswith('fuse:') and env.fusions <= fusions_before:
            raise RuntimeError('teacher fuse made no progress: ' + action)
    return env.result(), skipped_seen
