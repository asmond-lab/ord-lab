"""Step 16: source-verified Oc story rewards (pure tables/functions). Rule source: war3map-recovered.j of
ORDR_S2_2.331[R]. Paid by the spatial 'exclusive' story mode and by the non-spatial story_track='cited-route'
path (episode.story_payout_table); the legacy STORY tuple stays reachable for optimistic-zero-travel and compat.
Resource mapping (model): gold->res gold, lumber->res wood, XEt e018->select_wisps, yEt e0IX->pending_wisps,
mUt e017->uncommon (KE pool unit), DUt e016->special (oS pool unit), IUt->h0aw_tickets, DUt e019/e01A->select
wisps, CreateUnit h05Y->placed unit. ForGroup/mkF effects: recorded separately as engine/UI utilities,
never granted as rewards."""

# per stage index k: all = every CO player (P0 here); thr = bonus when contribution% >= SM-like threshold;
# mvp = MVP player; roll = 5% myo item (Mto(1,100)<=5) inside the all-player loop; lines = source citations.
PLACED_UNITS = ('h05Y',)  # CreateUnit grants, not pool draws

STAGES = [
    dict(raw='n000', fn='L7F', lines=(71349, 71414), all=dict(gold=180, e018=3, yEt=1), thr=None, mvp=dict(gold=500, yEt=1)),
    dict(raw='n002', fn='s1F', lines=(63899, 63966), all=dict(gold=800, e018=3, yEt=1), thr=None, mvp=dict(gold=1500, yEt=1)),
    dict(raw='n003', fn='u1F', lines=(17741, 17810), all=dict(gold=1000, e018=4, e017=2, yEt=1), thr=None, mvp=dict(gold=2500, yEt=1)),
    dict(raw='n004', fn='v5F', lines=(7581, 7666), all=dict(gold=2000, wood=1, e017=1, e016=2), thr=('yEt', 't5F :7570'), mvp=dict(gold=3000, yEt=1)),
    dict(raw='n005', fn='H5F/T5F', lines=(70446, 70560), all=dict(gold=3000, wood=1, e017=2, e016=2), thr=('yEt', 'X5F :70483'),
         mvp=dict(gold=5000, yEt=1), roll='AI03', unmodelled=()),
    dict(raw='n006', fn='X9Q/h9Q', lines=(19932, 20045), all=dict(gold=4000, wood=3, e017=2, e016=3), thr=('yEt', 'k9Q :19968'),
         mvp=dict(e018=1), roll='AI00'),
    dict(raw='n007', fn='NtQ', lines=(23745, 23836), all=dict(gold=6000, wood=4, e019=2), thr=('wood', ':23824'), mvp=dict(e018=1)),
    # step37: gtQ :15268 IS the n008 all-player body (called by wtQ at :15365); its DUt e019 x3 at Yc (:15283-:15285)
    # was wrongly listed as 'outside the n008 body' and never paid.
    dict(raw='n008', fn='wtQ/gtQ', lines=(15268, 15381), all=dict(gold=8000, wood=4, e019=3, IUt=1), thr=('wood', ':15369'), mvp=dict(e018=1),
         roll='AI02', unmodelled=()),
    dict(raw='n00A', fn='EoQ', lines=(38262, 38358), all=dict(gold=9000, wood=5, e018=1, IUt=1, h05Y=1), thr=('wood', ':38345'), mvp=dict(e018=1), unmodelled=()),
    dict(raw='n001', fn='r8F', lines=(71427, 71522), all=dict(gold=10000, wood=4, yEt=2, IUt=1, e01A=1), thr=('wood', ':71508'), mvp=dict(yEt=1, e018=1), unmodelled=()),
    dict(raw='n00C', fn='I4F', lines=(4760, 4851), all=dict(gold=12500, wood=4, e018=3, e017=2, IUt=1), thr=('wood', ':4837'), mvp=dict(yEt=1, e018=1)),
    dict(raw='n00D', fn='Z4F', lines=(28249, 28347), all=dict(gold=10000, wood=3, e018=3, e016=2, IUt=1), thr=('wood', ':28333'), mvp=dict(yEt=1, e018=1), unmodelled=()),
    dict(raw='n00B', fn='W2F', lines=(29351, 29442), all=dict(gold=5000, wood=3, e018=2, IUt=1), thr=('wood', ':29428'), mvp=dict(yEt=1, e018=1), unmodelled=()),
    dict(raw='n009', fn='a2F', lines=(65124, 65209), all=dict(gold=5000), thr=('yEt', 'Y2F :65113'), mvp=dict(e018=1), unmodelled=()),
]
ITEM_NOT_FROM_STORY = {'AI10': 'myo only in Lgt :19609 (600 gold/2 lumber handler), not a story reward'}

# Step43 lane E: the five side effects the story-stage bodies perform besides the resource/wisp grants above.
# They are write-only in the map (no script reads the tech levels; the hero is wW[p]=H0C4, the story-attacker group is
# cO[gv[p]] filled at :77023-:77025 and :21882), so the faithful model is a recorded state write, not extra combat.
HERO_XP_PER_UNIT = 300                 # AddHeroXP(GetEnumUnit(),$12c,true): m2F :59124 / N7F :21016
HERO_XP_CALLBACKS = {'LCt': (29420, 'm2F', 59123), 'XCt': (65197, 'N7F', 21015)}  # ForGroup call site, callback
# Metadata strings kept verbatim for the provenance scan (they describe, not execute):
#   ForGroup LCt :29420  /  ForGroup XCt :65197  -> AddHeroXP 300 callbacks m2F :59123 / N7F :21015
STORY_REWARD_ABILITY = 'A13A'          # mkF(wW[p],$41313341,true) :65198 (UnitAddAbility + MakePermanent)
STORY_TECH_MARKERS = {4: 'R01N', 7: 'R01O', 8: 'R01P', 9: 'R01Q', 11: 'R01S'}
STORY_TECH_LINES = {'R01N': 70465, 'R01O': 15286, 'R01P': 38337, 'R01Q': 71500, 'R01S': 28325}


def stage_side_effects(index: int) -> dict:
    """Exact side effects of one stage body's reward block (0-based STAGES index)."""
    tech = STORY_TECH_MARKERS.get(index)
    return {
        'techs': [tech] if tech else [],
        'hero_xp_per_story_group_unit': HERO_XP_PER_UNIT if index in (12, 13) else 0,
        'permanent_ability': STORY_REWARD_ABILITY if index == 13 else None,
    }


def credit_damage(credited, damage, max_life):
    """b7F :36286-36301 per-hit credit: full damage while cumulative <= max life, else only the part up to max life.
    (lY rescale on max-life change :36278-36285 not modelled; credit is the trigger's raw GetEventDamage, not engine HP.)"""
    room = max(0.0, max_life - credited)
    return min(damage, room)


def threshold_sm(n_active):
    """v5F :7612-7618 (and per-stage copies): 2 active users -> 30, 3 -> 25, otherwise 20 (SM init 20 :1850)."""
    return 30 if n_active == 2 else 25 if n_active == 3 else 20


def contribution_pct(credit, max_life):
    """100*(credit/maxlife) (:7623). max_life <= 0 is undefined in source -> None (not guessed)."""
    return None if max_life <= 0 else 100.0 * credit / max_life


def threshold_met(pct, sm):
    return pct is not None and pct >= float(sm)  # Q5F>=I2R(SM): equality passes


def payout_units(stage_raw):
    """Unit placements a stage's reward block creates directly (not pool draws, not wisp hands).

    n00A :38335 does CreateUnit(CoQ,$68303559=h05Y,'고대의 배 - 희귀', startX, startY) once per player,
    which is a placement rather than a random draw, so it is listed here apart from payout_wisps.
    """
    st = next((s for s in STAGES if s['raw'] == stage_raw), None)
    if st is None:
        return []
    return [k for k in st['all'] if k in PLACED_UNITS for _ in range(1)]


def payout_wisps(raw, count):
    """Wisp-tier payouts for the story grants recorded as unmodelled.

    e019 (희귀위습 :23817, :15285, :16731, :17660) and e01A (초월위습 :71499) are the same select
    tiers the quest rewards use, so they go on the select hand. h05Y (:38336) is an ordinary unit
    placed on the ground, not a wisp, and returns None so the caller keeps its own placement path.
    """
    if raw in ('e019', 'e01A'):
        return {'select_wisps': count}
    return None


def mvp_index(contribs, my_init=0.0):
    """MY<=wY loop (:71386): ties go to the later slot; with MY=0 an active slot with 0 credit still wins."""
    my, ty = my_init, None
    for p, c in contribs:
        if my <= c:
            my, ty = c, p
    return ty
