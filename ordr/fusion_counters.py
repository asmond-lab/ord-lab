"""Step 17: 일석이조 fusion counters. Source (war3map-recovered.j): l0t :4332 (Fusion; TriggerEvaluate(QI) :4351 after the
recipe creates units into vI via KNo :18319) -> QI conditions in main order: Lst=xWo (:83017) then Zxt=Pco (:83322).
xWo :77014-77067 classifies FirstOfGroup(vI) only (one unit per fusion). Counters are only written in xWo (+1), declared
:600-:631, never reset or decremented in the script. pPo :5679 retro-grants yEt(sum). Pco :24486: Av in {1,3} and
GetUnitPointValue>100 -> yEt 1, Av==1 -> +1 more. No RNG anywhere in this chain."""

COUNTERS = ('Uv', 'dp', 'Dp', 'tv', 'sv', 'Bp', 'fp', 'Hp', 'bp')
ZV = ('h05S', 'h07N', 'h05W', 'h0CK')  # Zv[0..3] :13592-13595
_CHAIN = (('A905', 'dp'), ('A906', 'Dp'), ('A907', 'tv'), ('A909', 'sv'), ('A910', 'Bp'), ('A912', 'fp'), ('A07N', 'Hp'))


def is_hero(raw):
    """IsUnitType(UNIT_TYPE_HERO) as the map tests it; see HERO_TAG_ABILITY.

    The map's predicate is `GetUnitAbilityLevel(u,$4130374f)>0 and IsUnitType(u,UNIT_TYPE_HERO)`. The
    unit table shows the uppercase-rawcode shortcut is wrong in both directions (h06B/C/D are
    lowercase heroes; H0B0/H0AZ/... are uppercase non-heroes), so the field-backed test is used.
    """
    from ordr.episode import is_hero_unit
    return is_hero_unit(raw)


HERO_TAG_ABILITY = 0x4130374F


def classify(raw, uabi):
    """xWo elseif chain (:77021-:77065). Returns the counter name or None (not counted)."""
    ab = set(a for a in str(uabi).split(',') if a)
    if 'A07O' in ab and is_hero(raw):
        return 'Uv'
    for a, name in _CHAIN:
        if a in ab:
            return name
    return 'bp' if raw in ZV else None


def pco_grant(av, point_value):
    """Pco :24488-:24499 -> number of e0IX (yEt) units."""
    if av is None or av <= 0 or av == 2 or point_value <= 100:
        return 0
    return 2 if av == 1 else 1


AV = {'일석이조': 1, '긴급소집': 2, '특성공학': 3}  # UPo sets Av (:5691/:5703/:5720); mco :62213 also sets 1 (timeout default, not modelled)
UNSUPPORTED = ('compat auto-fuse paths (_fuse greedy, advance_target/apply_steps) are not counted',
               'engine-synchronous unit-creation triggers between CreateUnit and QI are not modelled (none write the counted ids in the script)',
               'Pco for UPo:3 (Av=3) shares the same counted path limits',
               'mco :62205 timeout default to 일석이조 not modelled',
               'other players (tWo<4 for Uv) not modelled')


def classify_unit(attacker):
    """xWo order on an actual unit using unit_state.has_ability (static w3u + script overlay)."""
    from ordr.unit_state import has_ability
    if has_ability(attacker, 'A07O') and is_hero(attacker.raw):
        return 'Uv'
    for a, name in _CHAIN:
        if has_ability(attacker, a):
            return name
    return 'bp' if attacker.raw in ZV else None


# Step 19 source facts for what can change a fusion result's abilities before xWo reads them.
QI_SOURCE = {
    'xnF_pnF': 'KNo :18313-18319: CreateUnit then pnF/xnF (:18277/:18291) only add the unit to groups xU/sU; no ability change',
    'before_xWo': ('yUo', 'FAo', 'ppo', 'GWF', 'vAo', 'Cqt', 'WHt', 'Kpo'),  # QI conditions :9475..:78580 (registration order)
    'before_xWo_effect': 'read-only on FirstOfGroup(vI) (GetUnitAbilityLevel/GetUnitTypeId) - one-time quest/challenge rewards, not modelled',
    'after_Pco': 'dco :49315 (adds A0IW/A0VQ for 로얄로더, after classification)',
    'A910': 'only UnitAddAbility in USF :29946 on Player(7) recipe-board units; never on player fusion results -> Bp unreachable here',
    'counted_id_writes': 'A905/A906/A907/A910 writes only in USF (Player(7)); no Remove/SetLevel of counted ids anywhere; no SetUnitPointValue',
}


# Step 21 패왕의길. dco :49318 / gCo :13112 / lPo :58705 share one ability test (hero part = is_hero ASSUMPTION).
EV_EXCLUDED = ('H0BK', 'h057')  # :49319 GetUnitTypeId != $4830424b / $68303537


def top_tier_abilities(attacker):
    from ordr.unit_state import has_ability
    return ((has_ability(attacker, 'A07O') and is_hero(attacker.raw))
            or any(has_ability(attacker, a) for a in ('A905', 'A906', 'A907', 'A909')))


def top_tier(attacker):
    """dco: Ev[p]+1 condition (only Ev writer, :49320; never decremented)."""
    return top_tier_abilities(attacker) and attacker.raw not in EV_EXCLUDED


def king_blocked(vv, ev):
    """vxo :74416 KING recipe check: vv==1 always fails; vv 2/3 fail once Ev>=1; vv==0 passes."""
    return vv == 1 or (vv > 0 and ev >= 1)


def _king():
    from ordr.fusion import parse_recipes
    return frozenset(a for a, r in parse_recipes().items() if any(t == 'KING' for t, _v, _n in r['req']))


KING_RECIPES = _king()
ROYAL_ABILITIES = ('A0IW', 'A0VQ')  # dco :49325/:49327, gCo :13115/:13116 (permanent); effects not modelled
