"""Step38 item 3: per-player 조합 아이템 flags vN (ITEM recipe requirement) and the Nv trait-enhancement flag.

Not item-fusion: ITEM means the held 조합 아이템 ability (AI00/AI01/AI02) required by a 조합 recipe.

Map rules (war3map-recovered.j):
- Grant: SaveBoolean(vN,GetPlayerId(p),item,true) + SetPlayerAbilityAvailable(p,item,true) + Gvo effect
  via evo :15225-:15229 (myo :15261), dig :56191-:56193, uyo :23240-:23242.
- Check: tk[1] ITEM = nst = rxo (:80540). rxo :69224-:69236: Gxo=wj, minus 1 when ulo(p,aj)
  (:69218-:69223) holds; Gxo>0 -> reject (yj=1).
- Spend: tk[2] ITEM = Cst = vNo (:80541) -> Blo :73825-:73838 -> bvo :73821-:73824
  (SaveBoolean false + SetPlayerAbilityAvailable false). Gvo effect on y[p] is not removed.
- Nv[p] gates ET02 in Teo :28756 (Nv==0 -> error before l0t); Teo :28787 sets Nv=2 after 조합.
  Nv=1 via A186 WxF :32674 / A0DE nmo :62058 (FOOD_USED-4).
"""
from __future__ import annotations

ITEM_FLAG_SOURCES = {
    'grant': 'evo :15225-:15229 / dig :56191-:56193 / uyo :23240-:23242 SaveBoolean(vN,p,item,true)',
    'check': 'rxo :69224-:69236 via tk[1] ITEM nst :80540',
    'spend': 'vNo :73840 -> Blo :73825 -> bvo :73821-:73824 via tk[2] ITEM Cst :80541',
}
NV_GATED_RECIPES = {'ET02': 'Teo :28756-:28764 (Nv[p]==0 -> 특성강화 error); Teo :28787 sets Nv[p]=2'}
NV_AFTER = {'ET02': 2}
# spell -> (caster raw, (ability, 'inc'|'set', value), player_wide_disable, cite)
NV_TRAITS = {
    'A186': ('H0B2', ('A0X4', 'inc', 1), True, 'WxF :32666-:32680 (Kdt :82194)'),
    'A0DE': ('H08Z', ('A04B', 'set', 2), False, 'nmo :62047-:62065 (Kdt :81906)'),
}
NV_TRAIT_COST = 4  # FOOD_USED<4 -> stop (:32668 / :62051); -4 on success


def _raw(v: str) -> str:
    return bytes.fromhex(v).decode('latin1') if len(v) == 8 and all(c in '0123456789abcdefABCDEF' for c in v) else v


def item_need(recipe: dict) -> tuple:
    """((item raw, wj), ...) for the recipe's ITEM rows."""
    return tuple((_raw(v), int(n)) for t, v, n in recipe['req'] if t == 'ITEM')


def flags(ctx) -> set:
    if not hasattr(ctx, 'item_flags') or ctx.item_flags is None:
        ctx.item_flags = set()
    return ctx.item_flags


def grant(ctx, item: str) -> None:
    flags(ctx).add(item)


def check(ctx, items) -> bool:
    """rxo: reject when wj - (1 if the vN flag holds) > 0."""
    have = flags(ctx)
    return all(n - (1 if it in have else 0) <= 0 for it, n in items)


def spend(ctx, items) -> None:
    """bvo: clear the vN flag (Blo errors only when already false, which check() rules out)."""
    have = flags(ctx)
    for it, _n in items:
        have.discard(it)


def nv_trait_usable(ctx, attacker, spell: str, points: int) -> bool:
    spec = NV_TRAITS.get(spell)
    if not spec or attacker.uid <= 0 or attacker.raw != spec[0] or points < NV_TRAIT_COST:
        return False
    if spec[2] and spell in getattr(ctx, 'player_disabled_abilities', set()):
        return False
    return spell not in (attacker.removed or ())


def apply_nv_trait(ctx, attacker, spell: str) -> None:
    caster, (ab, how, val), player_wide, _cite = NV_TRAITS[spell]
    assert attacker.raw == caster
    lv = dict(attacker.ability_levels or {})
    lv[ab] = (lv.get(ab, 1) + val) if how == 'inc' else val
    attacker.ability_levels = lv
    if player_wide:
        ctx.player_disabled_abilities = set(getattr(ctx, 'player_disabled_abilities', set())) | {spell}
    else:
        attacker.removed = frozenset(set(attacker.removed or ()) | {spell})
    ctx.nv = 1
    ctx.traits -= NV_TRAIT_COST
