"""항법 (navigation) choice catalog from the 2.331 script. Only choices with a fully traced effect are implemented.

Mechanism: custom-UI sync events. AcF(prefix, code) (:4035) registers BlzTriggerRegisterPlayerSyncEvent for
Player(0..3); the payload S2I(BlzGetTriggerSyncData()) is the sub-choice index.
  NAVI_1IDX -> HPo -> UPo (연합세력)     NAVI_2IDX -> lxt     NAVI_3IDX -> axt     NAVI_4IDX -> Vxt
  NAVI_5IDX -> ALo (random: NLo=Mto(1,4) category, WLo=Mto(1,3) choice, Ev re-roll rules)
Direct handlers (HPo :14555, ILo :15979 -> CPo, oLo :62816 -> PPo, qPo :65579 -> gPo) reject Dk<20 and return if
DW is already set; HPo/ILo/oLo/ALo set DW before calling. qPo does not, but gPo sets DW itself in every success
branch (:5813/:5831/:5849) and its failure branches (Ev conditions) return without effect, so it is still one-time.
"""
from __future__ import annotations

CHOICES = [
    # (action, category fn, idx, name, status, reason, cite)
    ('navi:UPo:1', 'UPo', 1, '일석이조', 'partial', 'modelled: Av=1; pPo retro yEt(sum of xWo counters) (:5692 -> :5679); Pco +2 e0IX at Av=1 / +1 at Av=3 per counted policy 조합 with point value>100; classification xWo :77014-:77067 (unit_state has_ability; xnF/pnF add no abilities, xWo reads FirstOfGroup(vI) only, and the QI conditions before xWo are read-only: Step 19). Step43: mco :62207-:62222 is called from o0o :62234-:62242 at Dk==24 for players with Wv false and CO true (DW, Av=1, pPo); the pure rule is navigation.timeout_default. Step43: the env applies the default at the round-end hook (env._advance_end, self.r == 25, through fusion_quest.mco_timeout): DW/Wv one-shot, Av=1, pPo retro yEt. scope: the xWo tWo<4 guard is single-player-safe (the env is player 0) and preflight refuses compat. not modelled: hero test (IsUnitType(UNIT_TYPE_HERO) proxied by upro because base SLK is absent), compat auto-fuse paths (compat only)', ':5686-:5698,:5679,:77014-:77067,:24486,:62207-:62222,:62234-:62242'),
    ('navi:UPo:2', 'UPo', 2, '긴급소집', 'full', 'A09C +3 charges; wildcard:<uid> clones an owned special (RcF :26721); FXo (:69773) +1 grants are modelled through Q005 (step36 audit); Player(7) targets: Hv board from USF (every mode, 32 legal raws), modelled as wildcard_board:<raw>', ':5699-:5708'),
    ('navi:UPo:3', 'UPo', 3, '특성공학', 'full', 'UPo SPo==3 :5716-:5731: Av=3; A082 unavailable (:5721); A0VD on wW enables Pqt/trait_engineering; Kp/chct+1 (:5723); A0K8 level=Kp+1 on wW (:5724); FOOD_USED+1 (:5725).', ':5716-:5731'),
    ('navi:gPo:1', 'gPo', 1, '계엄령', 'partial', 'rejected if Ev>=1. Ev = dco :49320 counter (+1 per counted policy 조합, never decremented; compat auto-fuse not counted). modelled: h0C8 to army at start (holdposition :5868-:5872), A0II level 2 (:5870); vxo :74416 blocks every KING recipe. Step43 decoded h0C8: w3u uabi A0OV,A0VI,A0II,Avul,A0QF; A0II attack rider = NPo GX==2 :21444-:21467 (lv1 550r/300000; lv2 650r/500000 on hits 1-3 then 1200000 on hit 4, counter in SetUnitUserData); A0QF (base Aimp) tip = fixed 1 attack/s, immune to attack-speed modifiers, air move; A0OV (base AId1, Idef=0) carries a zero item-defense field; A0VI (base AIsx, the same base as A0IW +25% AS, Isx1=5.0) is a base-SLK attack-speed field. not modelled: h0C8 ability effects (A0II rider cycle, A0QF, A0VI/A0OV base SLK), A0II lv2 effect, hero test (upro assumption)', ':5806-:5823,:5868-:5872,:74416,:49320,:21444-:21467,war3map.w3u h0C8 uabi'),
    ('navi:gPo:2', 'gPo', 2, '바운티헌터', 'partial', 'rejected if Ev>=2. Ev = dco :49320 counter (+1 per counted policy 조합, never decremented; compat auto-fuse not counted). modelled: h0C8 to army at start (holdposition :5868-:5872); vxo: KING recipes blocked once Ev>=1. Step43: bounty = p0o :63841-:63865 — if vv==2 and the dying unit lacks A913 then Mto(1,10000)<=1+Zp -> Zp=0 and h075 at the vj rect centre facing 270 with Amov removed (:63858-:63861), else Zp+=8 (:63863); h0C8 effects as gPo:1. not modelled: h0C8 ability effects (A0II rider :21444-:21467, A0QF, A0VI/A0OV base SLK), bounty p0o kill roll (h075, Zp pity), hero test (upro assumption)', ':5824-:5841,:5868-:5872,:74423,:63841-:63865,:21444-:21467'),
    ('navi:gPo:3', 'gPo', 3, '로얄로더', 'partial', 'rejected if Ev>=2. Ev = dco :49320 counter (+1 per counted policy 조합, never decremented; compat auto-fuse not counted). modelled: h0C8 to army at start (holdposition :5868-:5872); vxo: KING blocked once Ev>=1; lPo/gCo retro + dco future: A0IW/A0VQ added (presence only) at :13115/:13116 and :49325/:49327. Step43 decoded: A0IW (base AIsx, Isx1=0.25) +25% attack speed; A0VQ (base AItn, Iatt=25000) +25000 damage; hD = sPo (:79325) is registered per top-tier unit type by OcF (:13121) and sPo :69669-:69695 procs 8% (Mto(1,100)<=8) on attacks by A0IW carriers for min(255000+671052.6*(acd-0.38) if acd>0.38, acd*255000/0.38) chaos/universal in 400 radius. not modelled: h0C8 ability effects (A0II rider :21444-:21467, A0QF, A0VI/A0OV base SLK), A0IW/A0VQ stat effects, yW/OcF hD type registration + sPo proc, hero test (upro assumption)', ':5842-:5862,:13110-:13124,:49323-:49337,:69669-:69695,:79325,war3map.w3a A0IW/A0VQ'),
    ('navi:PPo:1', 'PPo', 1, '카지노', 'partial', 'modelled: pv=1, Cv+1, h06B/h06C TechMaxAllowed 0 (all entrypoints), YnF(h06D) pv==1 branches (no 4% h05X, XnF=0); Cv consumed by reroll:<uid> (A0YE lCF :58516). not modelled: dx(이세계) Hx/IUt/wnF branches', ':5576-:5597,:33817,:33829'),
    ('navi:PPo:2', 'PPo', 2, '리스크헷지', 'partial', 'Step41: modelled pv=2, Cv+2, YnF fail +1 lumber AND extra h06G 행운의 토큰 (:33804-:33807), reroll:<uid> lumber waiver (lCF wCF=0). not modelled: RCF (A0YZ 리롤) token waiver (:25868) dx(이세계) only — A0YZ only from A0MA/wnF; wnF(이세계) Bx', ':5599-:5613,:33804'),
    ('navi:PPo:3', 'PPo', 3, '환전소', 'partial', 'modelled: pv=3 :5618, h06D TechMax 0 :5619, h0BU at Vs+220 :5623, A0MA disabled :5625, I009 (Yp) created with charges 0 and given to h0BU :5626-:5633, kompu = GetItemCharges(Yp); ICF +1 콤푸 per h06C while pv==3 :15613-:15614; all 7 charge spend sites with costs 1/3/3/5/2/6/20 (:31534,:55044,:10473,:64490,:66256,:56993,:69842) matching env.EXCHANGE; A0CI/A0EZ/A0DB/A0IY/A0JR/A0BV(유니크 아이템 발굴)/A0MA(랜덤유닛) grant handlers; A0YE available when Cv>0; dx A0MA enable :5634-:5637 mask-gated. Step43: no script line drops or trades I009 (0 UnitDropItem/SetItemDroppable/UnitRemoveItem; the carrier h0BU is Avul) and only CreateItem/SetItemUserData/SetItemCharges and the charge reads touch it. not modelled: the engine inventory surface of the carried I009 — its base item (soul) fields are not in the map bytes (data-absent; only the map diff is stored), so item move/use cannot be verified; the dx(이세계) mode itself is out of the EASY-HELL scope', ':5615-:5645,:15613-:15614,:83323-:83329'),
    ('navi:CPo:1', 'CPo', 1, '최대출력', 'partial', 'KC = h08A helper (b9o :36423, not army); ILo :15968 gates only Dk<20/DW. modelled: R037 flag, KC A0BZ/A0BY/A07X/A07W level 2, A07T removed, A095/A0UY added (state only). Step43: R037 consumer found in map data — w3u h08A upgr=R037,R035,R03A and w3q R037 (base Rugf, effect rmnr, gba1 .7, gba2 250) = 도움소 mana regen; the script writes KC on 18 lines (:5519-:5525,:5538,:5550-:5554,:22165-:22166,:25510-:25511,:36423) and its only two mana writes are GAINS (:22165 +20+R2I(1.5*Dk) cap 100, :25510 마나포션 +300) plus two displays, so there is no mana SPEND site (amcs is engine-side). not modelled: the 도움소 (h08A) skill-cast/mana subsystem — its castable abilities (A0BZ 500/A0BY 700/A07X 620/A07T 320/A07U 200 mana) are player casts of the shop unit that the env has no action for, and h08A.uman/amnr are absent from w3u (base SLK)', ':5512-:5531,:15968-:15979,:22165-:22166,:25510-:25511,:36423,war3map.w3u h08A upgr,war3map.w3q R037'),
    ('navi:CPo:2', 'CPo', 2, '연금술', 'partial', 'KC = h08A helper (b9o :36423, not army); ILo :15968 gates only Dk<20/DW. modelled: R037 flag, A0J2 added to KC (state only). Step43 decoded the cast: Kdt(12,$41304a32,oit) :83278 -> oit :63174-:63244; own-unit gate :63190-:63197; the target must have A0BA (판매::특별) or A0B9 (판매::희귀) or be raw h01C/h015 :63198; ShowUnit+KillUnit the target :63207-:63208; then for each recipe ability in Kj[target raw] every UNIT ingredient row is created dht times at the start location with holdposition (:63210-:63241, +A07Y when the ingredient is undead :63231-:63233); the pure ingredient decode is navigation.alchemy_ingredients. not modelled: the A0J2 연금술 cast (no KC cast action; the env does not call alchemy_ingredients)', ':5532-:5544,:83278,:63174-:63244'),
    ('navi:CPo:3', 'CPo', 3, '역발상', 'partial', 'KC = h08A helper (b9o :36423, not army); ILo :15968 gates only Dk<20/DW. modelled: KC A0BZ/A0BY/A07X/A07T/A07U removed :5550-:5554 (the kept set A07W 100/A082 80/A07Z 150/A07V 25/A081 90 all cost <=150, matching the :5549 message), h05X into army at start with no order :5559, DAo(p,1,1) unique dig stack Jv+1 :5561; h05X keeps its static w3u abilities A07Y,A01S,A0F8,A17T,Avul. not modelled: unique-dig use (Uyo :30898-:30931 via Kdt(12,AG20..AG30) :83311-:83321: Jv-1 :30919, item pool draw Mto(0,pN-1) :30915 + Vvo, item ability add); h05X A0F8 명왕의 검술 (w3a AHbh Hbh3=60000, Hbh1 chance absent -> data_skills fail-closed None); KC casts', ':5545-:5567,:5461-:5475,:30898-:30931,:83311-:83321'),
    ('navi:random', 'ALo', 0, '랜덤 항법', 'full', 'ALo :5878-:5916: NLo=Mto(1,4), WLo=Mto(1,3); Ev>=2 re-rolls NLo=Mto(1,3) then +1 if >=2; Ev==1&WLo==1 re-rolls WLo=Mto(2,3); DW+lW then UPo/gPo/PPo/CPo(WLo). All 12 outcomes dispatch through the same handlers as the direct choices.', ':5878-:5916,:5881-:5909'),
]
GATE = {'round_min': 20, 'one_time_flag': 'DW', 'mechanism': 'BlzTriggerRegisterPlayerSyncEvent NAVI_kIDX'}



# ALo category index -> family prefix (:5902-:5909)
ALO_FAMILY = {1: 'UPo', 2: 'gPo', 3: 'PPo', 4: 'CPo'}


def alo_dispatch(nlo: int, wlo: int) -> str:
    """ALo :5902-:5909 maps (NLo, WLo) to the direct navi action key."""
    return f'navi:{ALO_FAMILY[nlo]}:{wlo}'


def alo_reroll_nlo(draw: int) -> int:
    """ALo :5892-:5894: after Ev>=2, NLo=Mto(1,3); if NLo>=2 then NLo+=1 (skip gPo)."""
    return draw + 1 if draw >= 2 else draw


def alo_roll(mto, ev: int):
    """Source-faithful ALo draw sequence on a shared Mto(lo,hi) callable. Returns (action, draws)."""
    draws = []
    nlo = mto(1, 4); draws.append((1, 4, nlo))
    wlo = mto(1, 3); draws.append((1, 3, wlo))
    if nlo == 2:
        if ev >= 2:
            n2 = mto(1, 3); draws.append((1, 3, n2))
            nlo = alo_reroll_nlo(n2)
        elif ev == 1 and wlo == 1:
            wlo = mto(2, 3); draws.append((2, 3, wlo))
    return alo_dispatch(nlo, wlo), draws


# ── Step43 lane C: decoded 항법 facts and pure map rules ──────────────────────────────────────────
# These encode map rules only. The env does not call most of them yet: where an env/combat hook is needed it
# is staged in scratch/step43/C/patch.md, never silently assumed by the catalog. The mco timeout is the one
# rule the env now runs (env._advance_end -> fusion_quest.mco_timeout); navigation.timeout_default stays the
# pure form the catalog cites.

# 도움소 helper KC = h08A (:36423). 18 script lines touch it; only the four below touch mana, and both
# writes ADD (`SetUnitState(...,MANA,(GetUnitState(...)+x)*1.)`). There is no spend site.
KC_ROUND_MANA = (22165, 20.0, 1.5, 100.0)   # :22153 sro=20+R2I(Dk*1.5), :22162-:22163 cap $64=100
KC_POTION_MANA = (25510, 300.0)             # 마나포션 A0UY -> Qro :25503-:25511


def kc_mana_gain(kind, round_no=None):
    """Mana KC[h08A] gains: 'e0ix' (:22165) or 'potion' (:25510); None otherwise.

    The map's R2I (real->int) conversion is an engine call; truncation and rounding differ only at the
    .5 boundary (1 mana) and no script reader consumes KC mana, so this does not change any behaviour.
    """
    if kind == 'potion':
        return KC_POTION_MANA[1]
    if kind == 'e0ix' and round_no is not None:
        return min(KC_ROUND_MANA[3], KC_ROUND_MANA[1] + int(KC_ROUND_MANA[2] * float(round_no)))
    return None


# mana costs (w3a amcs level 1) of every helpshop skill the script adds/removes; CPo:3 keeps only <=150.
HELPSHOP_MANA = {'A0BZ': 500, 'A0BY': 700, 'A07X': 620, 'A07T': 320, 'A07U': 200, 'A095': 300,
                 'A0UY': 0, 'A0J2': 100, 'A07W': 100, 'A082': 80, 'A07Z': 150, 'A07V': 25, 'A081': 90}

# A0J2 연금술 oit :63198: the target must carry A0BA or A0B9, or be one of the two raws.
ALCHEMY_TARGET_ABILITIES = ('A0BA', 'A0B9')
ALCHEMY_TARGET_RAWS = ('h01C', 'h015')


def alchemy_ingredients(raw):
    """A0J2 oit :63210-:63241: the UNIT rows of every 조합 recipe that produces `raw`, as (raw, count).

    The script walks Kj[target raw] (every recipe ability producing it) and spawns each UNIT row
    `dht` times (:63229). Nothing here is strategy: it is the map's own ingredient table.
    """
    from ordr import episode as ep
    out = []
    for _ability, units, _gold, _wood, results in ep.recipes():
        if any(r == raw for r, _n in results):
            out.extend(units.items())
    return tuple(out)


# unique-dig use Uyo :30898-:30931, registered for 11 spell ids (:83311-:83321, AG20..AG29 + AG30).
UNIQUE_DIG_USES = tuple(f'AG2{i}' for i in range(10)) + ('AG30',)

# mco :62207-:62222 via o0o :62234-:62242: no navigation chosen by the end of round 24 -> 일석이조.
TIMEOUT_ROUND = 24


def timeout_default(round_finished, has_navigation, active=True):
    """mco :62207-:62222: returns 'navi:UPo:1' when the round-24 default fires (:62238 Wv false, CO true)."""
    if active and not has_navigation and round_finished == TIMEOUT_ROUND:
        return 'navi:UPo:1'
    return None


# A0II (h0C8) attack rider: NPo :21444-:21467, the GX==2 damage branch.
A0II_RIDER = {1: (550.0, 300000.0), 2: (650.0, 500000.0)}   # :21451-:21458
A0II_LV2_FINISHER = (650.0, 1200000.0)                     # :21461-:21464
A0II_FINISHER_HITS = 3                                     # SetUnitUserData < 3 then reset


def a0ii_rider(level, hits_since_big=0):
    """(radius, damage, next_counter) for one h0C8 attack at A0II `level`; None when the unit lacks it."""
    if not level or level <= 0:
        return None
    if level == 1:
        return A0II_RIDER[1][0], A0II_RIDER[1][1], 0
    if hits_since_big < A0II_FINISHER_HITS:
        return A0II_RIDER[2][0], A0II_RIDER[2][1], hits_since_big + 1
    return A0II_LV2_FINISHER[0], A0II_LV2_FINISHER[1], 0


# 로얄로더 attack proc: hD = sPo (:79325), registered per top-tier unit type at :13121.
ROYAL_PROC_PCT = 8          # :69683 Mto(1,$64)<=8 and the attacker carries A0IW
ROYAL_PROC_RADIUS = 400.0   # :69689
ROYAL_PROC_FLAT = 255000.0  # :69672, :69678
ROYAL_PROC_SLOPE = 671052.6 # :69678
ROYAL_PROC_BASE_CD = 0.38   # :69677


def royal_proc_damage(attack_cooldown):
    """sPo :69672-:69682: min(flat + slope*(acd-0.38) if acd>0.38 else flat, acd*flat/0.38)."""
    if attack_cooldown is None or attack_cooldown <= 0:
        return None
    damage = ROYAL_PROC_FLAT
    if attack_cooldown > ROYAL_PROC_BASE_CD:
        damage = ROYAL_PROC_FLAT + ROYAL_PROC_SLOPE * (attack_cooldown - ROYAL_PROC_BASE_CD)
    return min(damage, attack_cooldown * (ROYAL_PROC_FLAT / ROYAL_PROC_BASE_CD))


# 바운티헌터 kill roll: p0o :63857-:63865.
BOUNTY_DENOMINATOR = 10000  # :63858 Mto(1,$2710)
BOUNTY_PITY_STEP = 8        # :63863


def bounty_roll(roll, pity):
    """(success, next_pity) for one counted kill; success spawns h075 and resets the pity counter."""
    if roll <= 1 + pity:
        return True, 0
    return False, pity + BOUNTY_PITY_STEP


def implemented():
    return [c[0] for c in CHOICES if c[4] in ('implemented', 'full')]


def partial():
    return [c[0] for c in CHOICES if c[4] == 'partial']


def coverage():
    return {'source_choices': 12, 'random_entry': 1, 'implemented': implemented(), 'partial': partial(),
            'partial_missing': {c[0]: c[5] for c in CHOICES if c[4] == 'partial'},
            'full': [c[0] for c in CHOICES if c[4] == 'full'],
            'unsupported': {c[0]: c[5] for c in CHOICES if c[4] == 'unsupported'}}
