"""Step 23 action-inventory AUDIT (metadata only; adds no env action).

Three independent axes per known family (never one merged 'mapped' count):
  candidate_kind  - what the map source says the entry is (player_choice, spell_cast, shop_purchase, ...)
  impl_label      - what the code/catalog labels it (implemented / partial / unsupported / exposed / disabled)
  fidelity        - this audit's judgement: full / partial / unsupported / unknown / passive / alias
'full' requires full_evidence (source effect + conditions + follow-ups + timing/ability uncertainty shown irrelevant).
Source groups from the extractor are AUTO-CANDIDATES (regex hits), never 'verified'. complete_claim is always False.
"""
from __future__ import annotations

import hashlib
import json
import pathlib
import re
import sys

GENERATOR_VERSION = 'action_audit/7 (step 29)'
FIDELITY = ('full', 'partial', 'unsupported', 'unknown', 'passive', 'alias', 'engine-approx')
# step36: 'engine-approx' = every map-data part is modelled and the ONLY residual is pure engine runtime behaviour
# (target acquisition, pathing, order semantics). Such a family must carry engine_external = [{'url', 'quote', 'residual'}]
# (docs/engine-external-evidence.md); tests/test_action_family_full_is_earned.py and eval_preflight.family_gaps_for
# both refuse an engine-approx label without that evidence.
# 'fusion' kind label = map 조합 (combination recipe), not item-fusion.
CANDIDATE_KINDS = ('player_choice', 'spell_cast', 'shop_purchase', 'shop_gamble', 'fusion', 'research', 'unit_command',
                   'item_use', 'quest', 'hidden_trigger', 'env_meta', 'chat_command', 'sync_ui', 'portal')
ROOT = pathlib.Path(__file__).resolve().parents[1]
MAP = pathlib.Path(r'C:/Users/123/Documents/Warcraft III/Maps/Download/ORDR_S2_2.331[R].w3x')
CODE = ('ordr/env.py', 'ordr/linear_policy.py', 'ordr/navigation.py', 'ordr/action_audit.py', 'ordr/action_inventory.py',
        'ordr/episode.py', 'ordr/fusion_counters.py', 'ordr/helper_kc.py', 'ordr/unit_state.py')


def _sha(p):
    return hashlib.sha256(pathlib.Path(p).read_bytes()).hexdigest()


def normalize(key):
    """Concrete env action literal -> family pattern (uids/coords/rawcodes parameterized)."""
    for pfx, pat in (('reroll:', 'reroll:<uid>'), ('wildcard_board:', 'wildcard_board:<raw>'), ('wildcard:', 'wildcard:<uid>'), ('stop:', 'stop:<uid>'),
                     ('fuse:', 'fuse:<ability>'), ('research:', 'research:<upgrade>'), ('select_wisp:', 'select_wisp:<raw>'),
                     ('quest_swap:', 'quest_swap:<slot>'), ('quest:', 'quest:<code>'), ('hidden:', 'hidden:<name>'), ('recycle:', 'recycle:<uid>')):
        if key.startswith(pfx):
            return pat
    if key.startswith('sell:'):
        parts = key.split(':')
        return 'sell:<rarity>:<uid>' if len(parts) == 3 else key
    if key.startswith('move:'):
        return 'move:<uid>:' + key.split(':')[-1]
    if key.startswith('trait:'):
        return 'trait:<spell>@<uid>'
    return key


def _probes():
    """Probe states. 'fixture' = attribute set directly for auditing (labelled); never used for natural claims."""
    sys.path[:0] = [str(ROOT / 'tests')] if str(ROOT / 'tests') not in sys.path else []
    from ordr.env import EpisodeEnv
    from test_wildcard_autonomy import auto_env
    from ordr import episode as ep
    out = []
    e = EpisodeEnv(); e.reset(1000); out.append(('compat_reset', 'natural', e))
    # step 29: every autonomous probe runs on the TEST arithmetic roll fixture (auto_env); production autonomous resets fail closed
    out.append(('autonomous_reset', 'fixture:test-arithmetic-roll', auto_env(1000)))
    e = auto_env(1000); e.r = 20; out.append(('autonomous_r20', 'fixture:test-arithmetic-roll,r=20', e))
    e = auto_env(1000); e.r = 20; e.step('navi:PPo:3'); e.kompu = 20; out.append(('ppo3_kompu20', 'fixture:test-arithmetic-roll,r=20,kompu=20', e))
    e = auto_env(1000); e.r = 20; e.step('navi:UPo:2'); e.army.append(ep.make_attacker('h01C')); e._ensure_ids()
    out.append(('upo2_special', 'fixture:test-arithmetic-roll,r=20,+h01C', e))
    e = auto_env(1000); e.r = 20; e.step('navi:PPo:1'); a = ep.make_attacker('h05X'); a.abilities = frozenset({'A0YE'}); e.army.append(a); e._ensure_ids(); e.res['wood'] += 5
    out.append(('ppo1_reroll', 'fixture:test-arithmetic-roll,r=20,+A0YE unit,+5 wood', e))
    e = auto_env(1000); e.r = 20; e.step('navi:UPo:3'); out.append(('upo3_trait', 'fixture:test-arithmetic-roll,r=20', e))
    e = auto_env(1000, mode='event'); e.step('advance'); out.append(('event_combat', 'fixture:test-arithmetic-roll', e))
    return out


def production_integration():
    """Step 29: real production autonomous resets (no fixture) for TRAIN 1000-1004 - recorded, never hidden."""
    from ordr.env import EpisodeEnv
    from ordr.rules import Difficulty
    from ordr.fidelity import FidelityConfig
    from ordr import quest_source as QS
    out = {}
    for s in range(1000, 1005):
        try:
            EpisodeEnv().reset(s, Difficulty.EASY, config=FidelityConfig(wisp_track='held'), control_mode='policy', profile='autonomous')
            out[str(s)] = 'ok: guarded-map-lcg (engine arithmetic pinned: Blizzard.j ModuloInteger remainder)'
        except QS.InvalidSimulation as ex:
            out[str(s)] = 'blocked: InvalidSimulation: ' + str(ex)
    return out


def probe_actions():
    import ordr.linear_policy as lp
    rows = []
    for name, kind, e in _probes():
        m = e.mask(); obs = e.observe(); legal = set(lp.policy_legal_actions(obs))
        keys = {k: v for k, v in m.items() if not isinstance(v, list)}
        for f in m.get('available_fuses', []):
            keys['fuse:' + f] = 'allowed'
        for r in m.get('available_research', []):
            keys['research:' + r] = 'allowed'
        for k in sorted(keys):
            v = keys[k]
            rows.append({'probe': name, 'probe_kind': kind, 'roll_source': getattr(e, 'roll_source', 'unknown'), 'action': k, 'family': normalize(k), 'env_mask': v,
                         'policy_supported': bool(lp.action_supported(k)), 'policy_legal': k in legal})
    return rows


def _tests_mentioning(literal):
    hits = []
    for p in sorted((ROOT / 'tests').glob('test_*.py')):
        if literal in p.read_text(encoding='utf-8', errors='replace'):
            hits.append(p.name)
    return hits


def _fam(sid, kind, impl, fid, reason, env_actions, *, phase='build', profiles=('autonomous',), src=(), eng=(), eff='unit tests (fixture)',
         path='fixture', remaining=(), full_evidence=None, test_literal=None):
    return {'stable_id': sid, 'candidate_kind': kind, 'impl_label': impl, 'fidelity': fid, 'fidelity_reason': reason,
            'env_actions': list(env_actions), 'phase': phase, 'profiles': list(profiles), 'source_evidence': list(src),
            'engine_assumptions': list(eng), 'effect_test_evidence': eff, 'path': path, 'remaining_unmodelled': list(remaining),
            'full_evidence': full_evidence, 'tests': _tests_mentioning(test_literal or env_actions[0].split('<')[0].rstrip(':@') if env_actions else sid)}


# Step36: sell_* / recycle_uid - every effect line is checked and the mid-combat item is closed (step34 dispatch, shared
# ctx.army, pinned by tests/test_step36_sell_full.py). They are NOT promoted: w3a gives these casts a casting time (acas)
# that the env does not apply, so each keeps exactly that one residual. The evidence below is attached once it is closed.
_SELL_TESTS = ['tests/test_wisp_sale_sources.py', 'tests/test_step36_sell_full.py']
STEP36_SELL_EVIDENCE = {
    'sell_rare': {'source': 'war3map-recovered.j A9F :5312-:5321', 'implementation': 'ordr/env.py _sell (rare)',
                  'checks': ['ShowUnit+KillUnit consume one unit', 'yEt 2 (:5319)', '+1 lumber, no roll (:5321)', 'mid-combat sale leaves the fight'], 'tests': _SELL_TESTS},
    'sell_special': {'source': 'war3map-recovered.j V5o :31016-:31024', 'implementation': 'ordr/env.py _sell (special)',
                     'checks': ['yEt 1 (:31023)', 'Mto(1,$64)<=35 lumber (:31024)', 'mid-combat sale leaves the fight'], 'tests': _SELL_TESTS},
    'sell_uncommon': {'source': 'war3map-recovered.j s9F :69309-:69321', 'implementation': 'ordr/env.py _sell (uncommon)',
                      'checks': ['Mto(1,$64)<=50 -> yEt 1 (:69315)', 'independent Mto(1,$64)<=20 lumber on both outcomes (:69321)', 'mid-combat sale leaves the fight'], 'tests': _SELL_TESTS},
    'sell_loot': {'source': 'war3map-recovered.j g5o :52399-:52408', 'implementation': 'ordr/env.py _sell (loot)',
                  'checks': ['Mto(1,$64)<=37 -> yEt 1 (:52405)', 'nested Mto(1,$64)<=40 lumber (:52408)', 'mid-combat sale leaves the fight'], 'tests': _SELL_TESTS},
    'recycle_uid': {'source': 'war3map-recovered.j G5o :13251-:13270', 'implementation': 'ordr/env.py _recycle(victim)',
                    'checks': ['caster is the sold unit (GetTriggerUnit)', 'Wo+1 (:13258)', 'every 3rd: yEt 1 + 35% lumber (:13260-:13266)', 'Cdo :8657 quest read per sale', 'mid-combat sale leaves the fight'], 'tests': _SELL_TESTS},
}


STEP38_CLOCK_FAMILIES = ('recycle_uid', 'sell_rare', 'sell_special', 'sell_uncommon', 'sell_loot', 'search',
                         'exchange:A0CI', 'exchange:A0DB', 'exchange:A0EZ', 'exchange:A0IY', 'exchange:A0JR',
                         'exchange:A0BV', 'exchange:A0MA', 'reroll', 'wildcard')
CLOCK_NOTE = "Step38 game clock (ordr/game_clock.py, autonomous profile, event step mode): the Kdt(12) handler runs at SPELL_EFFECT (gdt :53120 on EVENT_PLAYER_UNIT_SPELL_EFFECT :85466), i.e. order + w3a acas + caster w3u ucpt (base SLK values where the map does not override, engine-external); acdn starts at the effect and gates the mask ('cooldown'); a move/stop order before the effect cancels it; 'wait' advances the clock to the next landing/cooldown end. "

# Step43: engine-external evidence for the ONE remaining residual of the `advance` family (engine target
# acquisition). Quoted verbatim; the jassdoc quote is the same string as ordr.orders.ACQUIRE_RANGE_EVIDENCE
# (docs/engine-external-evidence.md Step43, pinned by tests/test_advance_engine_approx.py). The community
# unitstatistics.com page was rejected by the probe: it states no patch/engine version, so it cannot
# register an engine-external value.
ADVANCE_ENGINE_EXTERNAL = (
    {'url': 'https://github.com/lep/jassdoc/blob/master/common.j',
     'quote': ("Sets a unit's acquire range. This is the value that a unit uses to choose targets to "
               "engage with. Note that this is not the attack range. When acquisition range is greater "
               "than attack range, the unit will attempt to move towards acquired targets, and then attack."),
     'residual': "acquisition is a separate uacq-driven engine step from attack range: the engine selects "
                 "targets by uacq and walks the unit when uacq > ua1r; the env selects the nearest line unit "
                 "within ua1r from the unit's station, with no uacq term and no chase"},
    {'url': 'https://world-editor-tutorials.thehelper.net/uniteditor.php',
     'quote': ("Combat - Acquisition Range (Real) The range at which a unit/building/hero will automatically "
               "look for targets, and move or attack the target as necessary. Note that the attacking range of "
               "a unit/building/hero can never be greater than its acquisition range (see Unit Editor field "
               "\"Combat - Attack x - Range\")."),
     'residual': "ua1r is a cap inside the acquisition radius rather than the engagement radius: the env "
                 "applies ua1r alone and never reads uacq (ordr.orders.MAP_ACQUIRE_RANGE_FIELD), so retarget "
                 "cadence and the uacq > ua1r walk-to-target branch stay unmodelled"},
)


def families():
    from ordr import navigation as nav
    out = []
    eng_nav = ['hero test = uppercase raw ASSUMPTION (no base SLK)', 'unit base fields beyond w3u unknown']
    for action, fn, idx, name, status, reason, cite in nav.CHOICES:
        if action == 'navi:random':
            # Step38 item 4: ALo body modelled; dispatches to the same 12 handlers. full_evidence earned.
            out.append(_fam(action, 'player_choice', 'implemented', 'full', reason,
                            ['navi:random'], src=[cite], remaining=[], path='natural',
                            test_literal='navi:random',
                            full_evidence={'source': 'war3map-recovered.j ALo :5878-:5916',
                                           'implementation': 'ordr/navigation.py alo_roll + env navi:random -> direct handler',
                                           'checks': ['NLo=Mto(1,4) then WLo=Mto(1,3) on shared OI',
                                                      'Ev>=2: NLo=Mto(1,3) then +1 if >=2 (skip gPo)',
                                                      'Ev==1 and WLo==1: WLo=Mto(2,3)',
                                                      'DW spent then UPo/gPo/PPo/CPo(WLo)'],
                                           'tests': ['tests/test_step38_navi_random.py']}))
            continue
        why = ('catalog says implemented, but ' + reason) if status == 'implemented' else reason
        why = f'{why} [{cite}]'
        if status == 'full':
            rem, fid = [], 'full'
            fe = {'source': f'war3map-recovered.j {cite}', 'implementation': f'ordr/env.py {action}',
                  'checks': [reason], 'tests': ['tests/test_step38_navi_random.py', 'tests/test_navi_trait_points.py']}
            out.append(_fam(action, 'player_choice', 'implemented', fid, why, [action], src=[cite],
                            remaining=rem, path='natural', full_evidence=fe))
            continue
        rem = [reason.split('not modelled:', 1)[1].strip()] if 'not modelled:' in reason else [reason]
        out.append(_fam(action, 'player_choice', status, 'partial' if status in ('implemented', 'partial') else 'unsupported', why,
                        [action], src=[cite], eng=eng_nav, remaining=rem, path='natural (TRAIN replay/fixed-rule, steps 18-22) + fixture'))
    for ab, h in (('A0CI', 'Vio'), ('A0EZ', 'ico'), ('A0DB', 'Eco'), ('A0IY', 'pco'), ('A0JR', 'qio')):
        out.append(_fam(f'exchange:{ab}', 'spell_cast', 'implemented', 'engine-approx', f'exchange {ab} ({h}) :83323-:83327: cost/roll/grant modelled; native has no phase gate, so the env allows it in any phase when the mask does. ' + CLOCK_NOTE + f'{ab} is ANcl-based on the shop h0BU (ucpt 0): acdn 0.2 s applied; base ANcl Cast1 0 and DataB1 (target type) 0 = no target, so aran 700 never applies; amcs base 0.',
                        [f'exchange:{ab}'], src=[':83323-:83327', 'war3map.w3a ' + ab + ' acdn/aran', 'war3map.w3u h0BU ucpt'], eng=['engine-external: casting-event order, cooldown start, base SLK (game_clock.ENGINE_EXTERNAL)'], remaining=['engine runtime only: base SLK mirror not Reforged-labelled; queued (shift) orders'],
                        path='fixture only (natural 콤푸 0: wood 0 blocks h06C)'))
    for ab, h, tip, extra in (
            ('A0BV', 'kco', '유니크 아이템 발굴',
             'A0BV tip 유니크 아이템 발굴 (anam 환전소_유니크아이템발굴): kco :56989-:57006 spends 6 콤푸 then DAo(p,1,1) Jv unique dig stack (cap 10) and SetPlayerAbilityAvailable false (one-time).'),
            ('A0MA', 'sco', '랜덤유닛',
             'A0MA tip 랜덤유닛 (anam 환전소_랜덤유닛): sco :69835-:69862 spends 20 콤푸 then wv[Mto(0,13)]+A0YZ(리롤) and h06G 행운의 토큰; PPo :5625 disables unless dx :5637 (이세계).'),
    ):
        out.append(_fam(f'exchange:{ab}', 'spell_cast', 'implemented', 'engine-approx',
                        f'exchange {ab} ({h}, {tip}) :83328-:83329: ' + extra + ' ' + CLOCK_NOTE +
                        f'{ab} is ANcl-based on the shop h0BU (ucpt 0): acdn 0.2 s applied; base ANcl Cast1 0 and DataB1 0 = no target, so aran 700 never applies; amcs base 0.',
                        [f'exchange:{ab}'], src=[':83328-:83329', f'war3map.w3a {ab} atp1/aub1', 'war3map.w3u h0BU ucpt'],
                        eng=['engine-external: casting-event order, cooldown start, base SLK (game_clock.ENGINE_EXTERNAL)'],
                        remaining=['engine runtime only: base SLK mirror not Reforged-labelled; queued (shift) orders'],
                        path='fixture only (natural 콤푸 0: wood 0 blocks h06C)'))
    G = [  # (sid, kind, impl, fidelity, reason, env_actions, phase, profiles, remaining, path)
        ('reroll', 'spell_cast', 'implemented', 'engine-approx', 'Step40: A0YE (희귀 리롤) cast lands at order + acas + caster ucpt (game_clock). lCF :58516-:58561 via Kdt(12,$41305945,eWt) :83556 (eWt=lCF): Cv/lumber gate (pv==2 -> wCF=0), ShowUnit+KillUnit the caster (intentional consume, same pattern as sell_*/recycle), Mto(0,41) redraw until oO[wCF]!=bCF, CreateUnit at caster TCF/KCF, UnitAddAbility A0YE, holdposition. Mid-combat: env in-round dispatch runs any mask-allowed map action (COMBAT_SUPPORTED mask-allowed:*); lCF has no phase gate; RoundCombat shares ctx.army by reference, so the KillUnit leaves the fight (tests/test_step40_reroll.py). ' + CLOCK_NOTE + 'A0YE is map-overridden acas=2.0 acdn=0 (war3map.w3a). The caster death has no handler: Zdt :34570-:34573 (gb :79182, EVENT_PLAYER_UNIT_DEATH :85456-:85457) evaluates RF row 9 for the dead type - JcF :4052-:4057 registrations (:6948-:6950, :38227, :55643, :62681, :63270, :74282, :81471, :83022-:83026, :83505-:83531, :83969-:83971) contain no oO raw, and XF :78775 has no condition/action; every A0YE carrier comes from nU/CU/HE/oO and nU == oO (:17600, :33840, :55287, :75140, :58551).', ['reroll:<uid>'], 'build+combat', ('autonomous',), ['engine runtime only: base SLK mirror (castpt/Cast1 where the map has no override) not Reforged-labelled; backswing; queued orders'], 'natural + fixture'),
        ('wildcard', 'spell_cast', 'implemented', 'engine-approx', 'Step43: A09C (anam 와일드카드-특별함, tip [와일드카드]) RcF :26721-:26762 via Kdt(12). war3map.w3a A09C: aran=99999 at all 4 levels (base ANcl Rng1 500 overridden - no range check can bind), Ncl2=1 unit target, atar air,ground,invulnerable (no ownership filter), acdn=5.0, no amcs. Legality RcF :26733 (owner is Player(7) or the caster) and :26741 (A0BA>0 or raw h01C/h015). Targets: own special units AND the Player(7) Hv board (USF :29747-:30089 -> timer :85369-:85371 -> Aw=feo :79262 -> tQ :84049 -> kvt=USF :80845; no dx/pv gate): 30 Hv raws carry A0BA plus h015/h01C = 32 legal raws, h010 illegal (ordr/wildcard_board.py). Clone = CreateUnit(Player, target type, player start) :26749 + holdposition :26750, charge level-1 or UnitRemoveAbility :26753/:26755. The earlier "board filled by ISF :15993 in dx(이세계) only" was wrong: ISF is a different board (wv[0..13], no A0BA). ' + CLOCK_NOTE + 'A09C acas=2.0 (war3map.w3a), acdn=5.0.', ['wildcard:<uid>', 'wildcard_board:<raw>'], 'build+combat', ('autonomous',), ['engine runtime only: base SLK mirror (castpt/Cast1 where the map has no override) not Reforged-labelled; backswing; queued orders'], 'natural + fixture'),
        ('trait', 'spell_cast', 'partial', 'partial', 'Step43 lane E: all 60 Kdt(12) trait-use rows are decoded and their ability-state transition is executable (ordr/traits.py TRAIT_HANDLERS / apply_use, parsed from each handler body by ordr/trait_use.py). Shared body: FOOD_USED<4 -> stop (djo :49411, test at :49414) and FOOD_USED-4 in every body, then IncUnitAbilityLevel / SetUnitAbilityLevel(...,2) / UnitAddAbility on GetTriggerUnit(), UnitRemoveAbility or SetPlayerAbilityAvailable(...,false). 12 non-standard bodies return create/replace/disable plans. Step36/38 clock evidence for the three tooltip-proc spells is unchanged.', ['trait:<spell>@<uid>'], 'build+combat', ('autonomous',), ['A0TE calls hio :6324-:6338 (Mto(1,$64)<=2 at :6333), not modelled', 'cSo :37952-:37959 and hbt :53970-:53977 recreate the unit and copy hero XP/STR/AGI/INT via gCo (:37959/:53977); hero stat state not modelled', 'A11Y TriggerExecute(tn=U5=o3o :62346) spell-effect body not modelled', 'A04E also sets Nv[p]=1 (:62058), outside the parsed ability table', '34 rows are state_only (ability granted/incremented; no decoded combat proc): A04E A04L A0AF A0AZ A0BT A0CK A0DX A0MI A0OO A0OT A0P0 A0PF A0Q8 A0RS A0S2 A0SA A0T3 A0TE A0VO A11E A11G A11O A11Q A11X A11Y A126 A129 A12D A12Z A130 A14M A19C A1AV A203'], 'fixture'),
        ('fuse_recipe', 'fusion', 'exposed', 'partial', 'fuse_recipe = 조합 recipes (map tip 조합(Z); not item-fusion). Reads qj/sk/fj at :45245 onward (267 recipes); UNIT/GOLD/WOOD/CHCT/IFCT modelled (IFCT = lumber wj+Lv[p]: cxo :38611 check, WNo :32092-:32097 spend and Lv+=Pv=5 :57282, bound :82991-:83000), KING/UBAN as pass-checks; SKPT/RMAX/ITEM(조합 아이템) gated in the autonomous env (step35/38); SPEC/GREN are board-only (no handler, no carrier); TEST (board-only ITEM-type x2) unread. Step43: the mco round-24 항법 default is modelled by env._advance_end through fusion_quest.mco_timeout (o0o :62238-:62242 -> mco :62207-:62221 -> pPo :5679); PICK is a pass-check and the 25 hex fj GOLD rows are parsed by ordr/fusion.py, both pinned by tests/test_fusion_hex_fj.py', ['fuse:<ability>'], 'build', ('compat', 'autonomous'), ['QI quest grants', 'UBAN ban mode'], 'natural'),
        ('select_wisp_pick', 'item_use', 'implemented', 'alias', 'Not a separate input: this name is the linear_policy feature kind (SELECT_FEATURES at linear_policy.py:55), and the executable map action is select_wisp:<raw>. Both the mask and the env route through the same one-charge spend, so there is nothing extra to model.', ['select_wisp:<raw>'], 'build', ('autonomous',), [], 'natural'),
        ('move_stop', 'unit_command', 'partial', 'partial', 'Step42: spatial :15993 four-corner catalog + stop:<uid>. Order IDs cited (jassdoc: stop=851972, move=851986, smart=851971, patrol=851990, attack=851983; ordr/orders.py). Speed from map umvs (world.motion_fields). NOT engine-approx: pathing (engine navmesh/collision uncited) and attack/patrol/smart not exposed as actions. docs/engine-external-evidence.md Step42.', ['move:<uid>:entry', 'move:<uid>:exit', 'move:<uid>:oc', 'move:<uid>:start', 'stop:<uid>'], 'build+combat', ('spatial_experimental',), ['pathing (engine navmesh/collision uncited)', 'attack/patrol/smart orders (IDs cited in ordr/orders.py, actions not modelled)'], 'fixture'),
        ('quest_swap', 'quest', 'disabled', 'alias', 'Not a map input: quest:<code> (accept any code) was a compat-only env shortcut and is fail-closed (unavailable) in the autonomous mask. The map\'s quest inputs are the start deal t5t :4906/x5t :4898 and the B1t :6636 slot reroll (sync QUST_INDX :83982), which the autonomous env exposes as quest_swap:<slot> and audits under quest_reroll_slot, together with all 18 quest completion rewards. Step36: relabelled alias because its three listed gaps (t5t assignment, B1t reroll, rewards) are modelled there.', ['quest:<code>'], 'build', ('compat',), [], 'none (autonomous)'),
        ('recycle_uid', 'spell_cast', 'implemented', 'engine-approx', 'Step38: A09G cast lands at order + acas + seller ucpt (game_clock). G5o :13251-:13270 on the A09G caster (Kdt(12) :83543, cWt=G5o :80701): GetTriggerUnit is the sold unit, so the player picks it (recycle:<uid>); ShowUnit+KillUnit, Wo+1 (:13258), every 3rd sale (`P5o-P5o/3*3==0` :13260) yEt 1 (:13262) + Mto(1,$64)<=35 lumber (:13263); the 9-sale Q016 quest Cdo :8652-:8665 is read on every sale. Same body as the full `recycle` family; this is its per-unit input. Mid-combat: the env in-round dispatch runs any mask-allowed map action (env.py COMBAT_SUPPORTED mask-allowed:*), the mask has no phase term (the handler has none), and RoundCombat shares ctx.army by reference, so a mid-round sale removes the unit from the fight in progress (tests/test_step36_sell_full.py).', ['recycle:<uid>'], 'build+combat', ('autonomous',), ['engine runtime only: base SLK mirror (castpt/Cast1 where the map has no override) not Reforged-labelled; backswing; queued orders'], 'natural (step24/25 fixed rule) + fixture'),
        ('sell_rare', 'spell_cast', 'implemented', 'engine-approx', 'Step38: A0B9 cast lands at order + acas + seller ucpt (game_clock). A9F :5312 via Kdt(12,$41304239,mWt) :83546: ShowUnit(false)+KillUnit, then yEt 2 (:5319) and +1 lumber (:5321), no roll. Rarity = the A0B9 sell ability in the unit\'s own w3u uabi (not a script table). Consumes exactly one unit. The h060/$41304242 ship sale is a different handler (w5o, family sell_ship). Mid-combat: the env in-round dispatch runs any mask-allowed map action (env.py COMBAT_SUPPORTED mask-allowed:*), the mask has no phase term (the handler has none), and RoundCombat shares ctx.army by reference, so a mid-round sale removes the unit from the fight in progress (tests/test_step36_sell_full.py).', ['sell:rare:<uid>'], 'build+combat', ('autonomous',), ['engine runtime only: base SLK mirror (castpt/Cast1 where the map has no override) not Reforged-labelled; backswing; queued orders'], 'natural + fixture'),
        ('sell_special', 'spell_cast', 'implemented', 'engine-approx', 'Step38: A0BA cast lands at order + acas + seller ucpt (game_clock). V5o :31016 via Kdt(12,$41304241,LWt) :83545: yEt 1 (:31023) + Mto(1,$64)<=35 lumber (:31024). Rarity tag A0BA. Consumes exactly one unit. The h01C/h015 wildcard exception (:26741) is a RcF rule, not a sell rule. Mid-combat: the env in-round dispatch runs any mask-allowed map action (env.py COMBAT_SUPPORTED mask-allowed:*), the mask has no phase term (the handler has none), and RoundCombat shares ctx.army by reference, so a mid-round sale removes the unit from the fight in progress (tests/test_step36_sell_full.py).', ['sell:special:<uid>'], 'build+combat', ('autonomous',), ['engine runtime only: base SLK mirror (castpt/Cast1 where the map has no override) not Reforged-labelled; backswing; queued orders'], 'natural + fixture'),
        ('sell_uncommon', 'spell_cast', 'implemented', 'engine-approx', 'Step38: A0B8 cast lands at order + acas + seller ucpt (game_clock). s9F :69309 via Kdt(12,$41304238,PWt) :83544: Mto(1,$64)<=50 -> yEt 1 (:69315/:69317), then a SECOND independent Mto(1,$64)<=20 -> lumber (:69321) that runs on both outcomes. Rarity tag A0B8. Consumes exactly one unit. Mid-combat: the env in-round dispatch runs any mask-allowed map action (env.py COMBAT_SUPPORTED mask-allowed:*), the mask has no phase term (the handler has none), and RoundCombat shares ctx.army by reference, so a mid-round sale removes the unit from the fight in progress (tests/test_step36_sell_full.py).', ['sell:uncommon:<uid>'], 'build+combat', ('autonomous',), ['engine runtime only: base SLK mirror (castpt/Cast1 where the map has no override) not Reforged-labelled; backswing; queued orders'], 'natural + fixture'),
        ('sell_loot', 'spell_cast', 'implemented', 'engine-approx', 'Step38: A080 cast lands at order + acas + seller ucpt (game_clock). g5o :52399 via Kdt(12,$41303830,GWt) :83547: Mto(1,$64)<=37 -> yEt 1 (:52405/:52407) and, nested inside it, Mto(1,$64)<=40 -> lumber (:52408). Rarity tag A080. Consumes exactly one unit. Mid-combat: the env in-round dispatch runs any mask-allowed map action (env.py COMBAT_SUPPORTED mask-allowed:*), the mask has no phase term (the handler has none), and RoundCombat shares ctx.army by reference, so a mid-round sale removes the unit from the fight in progress (tests/test_step36_sell_full.py).', ['sell:loot:<uid>'], 'build+combat', ('autonomous',), ['engine runtime only: base SLK mirror (castpt/Cast1 where the map has no override) not Reforged-labelled; backswing; queued orders'], 'natural + fixture'),
        ('quest_reroll_slot', 'sync_ui', 'implemented', 'full', 'Step42: Dgo :4888 TriggerExecute(HA,code) assign bodies modelled for all 18 SOURCE quests (OkF/okF/sIo/Oro/kLo/NXo/jso/UGo/RWF/jAo/pHt/DUo/IAo/ypo/xVo/hjF/Edo/Opo). Each sets open[p]+slot_index[p]=aA and first-time once_flag -> TriggerAddCondition|JcF (env quest_dgo_open/slot/listener; UI cosmetic skipped). B1t gates/Mto/swap-remove/qA + deal t5t/x5t Mto on shared OI cited+tested. Deal order :5190-:5195 -> t5t :4906-:4914 -> x5t :4898-:4904; swap B1t :6636-:6660 draws Mto(0,a1t) :6652 BEFORE the old code returns (:6656-:6657). Family surface FULL. Scope limit, not a residual: the shared OI stream starts from the engine GetRandomInt at :4114 (no SetRandomSeed in the map) and its interleaving with other handlers is the env global action order; neither is a map rule and no family can assert it - the same ground as RESOLVED_BLOCKERS "rng".', ['quest_swap:<slot>'], 'build+combat', ('autonomous',), [], 'fixture (step25/26/41/42)'),
        ('hidden', 'hidden_trigger', 'implemented', 'partial',
         '히든미션 (map :7694). Targets: creep1 1단계 크립 듀공 (n00E :19046), creep2 파파구 (:73613), creep3 슈슈 (:10076), seaking/bell/door/… Reachable only by air (umvt fly / A1BE). Track cited-air: air DPS raids while ground stays on lane (legacy-full-army-absence remains available but uncited). Autonomous defaults to cited-air.',
         ['hidden:<name>'], 'combat', ('compat', 'autonomous'), ['legacy army-absence uncited; spatial pathing to remote rects; destructable HP exactness'], 'natural'),
        ('story_portal', 'portal', 'implemented', 'partial', 'Step37 (user decision 05:23 KST item 3): the story is map behaviour on every difficulty and now runs in the autonomous env (autonomous_rl.make_env: story_track cited-route + spatial GROUND_GRID_MODE; eval_preflight probes that exact reset). Source: r7F :68388 (oQ condition :83503, fired at game start :5197) spawns stage 0 n000 at Oc (Z7F :34048, rv+1 :34059); each kill pays the stage body (story_rewards.STAGES) and spawns the next (e.g. u7F :71420-:71425 -> RF,11,1); o0o :62253-:62300 ends the game at the end of round 35 when rv<=9/11/12/13 on Lp 3/4/5/6 (episode.STORY_DEADLINE, finish()). The story units have uaen 0 (no attack) and no umvs. Units reach the story only by walking into their entry rect Sc (RiF :26933-:26945, blocked while Ct/lA!=0) and leave through hc (HiF :14958-:14971 -> start location :84095); the player issues those walks with move:<uid>:entry/oc/exit/start (move_stop family). portal_story_entry / portal_story_return / story_attack are informational mask keys, not inputs. Step37 source fixes: the n008 body gtQ :15268 pays e019 x3 (:15285) - it had been listed as outside the body; e016/e017/e019 story grants are HELD in the autonomous profile (open_e016/open_e017/open_e019). Step38 item 2: creation coordinates traced for the initial wisps / open_wisp / random and round wisps (Zyt :35008/:35011) and select wisps (e018 CKt :8148/:8151) through aPt :8119-:8134 (uW[0]=gh :85923/:81197 + Jyt jo offsets :85291-:85310, start location otherwise, -225 when Ao), fusion outputs at the caster position (v6t :72546-:72555 -> KNo :18304-:18313), open_evolution at Oj[0] (Rqt :22069), shop/gamble outputs (OCF :22437-:22462 buy_supply/h0AX, dnF :49530-:49559, ICF :15603/:15608, JnF :17589/:17593: h060 start, uv via aPt, tO/UU at Oj[0], else start); e01A is held and opened by walking into mc/Gc/rc (open_e01A family). RiF blocked branch traced: TimerStart(KMo(p),0,false,tq=KiF :79661) and KiF :18616-:18619 only prints a message and recycles the timer, so there is no retry (the unit stays on its order inside Sc). Step43 lane E: hidden creep2 h060 traced to EDt :10056-:10083 (Mto(1,2)==1 -> h060 +2 wood, else +7; next n00G); A904 is the zero-armour marker (w3a Idef lvl1=0 over base AId1 DefenseBonus); fusion output position is the exact v6t branch rule (undead+A0TJ -> Oj[p], otherwise caster xy) in portals.fusion_output_position; reward side effects are recorded into write-only state per stage: tech R01N :70465 / R01O :15286 / R01P :38337 / R01Q :71500 / R01S :28325, AddHeroXP 300 per story-group unit (m2F :59124 via :29420, N7F :21016 via :65197) and A13A permanent (:65198) via story_rewards.stage_side_effects. No reader exists for tech levels, the hero XP or A13A (env.py:188 documents techs as write-only).', ['portal_story_entry', 'portal_story_return', 'story_attack'], 'build+combat', ('autonomous',), ['A04Q Def1/Def2/Def5/Def7/Def8 field semantics are engine metadata absent from the map (values recorded in ordr/portals.py; story units have uaen 0)', 'ground-grid-experimental pathing (wpm 32x32 walkability, 4-connected BFS; engine navmesh/collision uncited)', 'fusion output position when the caster has no traced position (v6t :72546; env gap, the map has no third branch)'], 'natural'),
        ('advance', 'env_meta', 'exposed', 'engine-approx',
         "The env round advance. Map clocks: spawn tick set Tk=35 :28078 / l0o :58286 / :58329; round-start "
         "TriggerRegisterTimerEvent(Rk,.5,true) :16553. Step38 wait advances cast clock. Step42: attack order ID 851983 "
         "cited (jassdoc; ordr/orders.py); ua1r from war3map.w3u used in lane range helpers. "
         "Step43: every map-data part is modelled; the only residual is pure engine runtime. The map never orders lane "
         "combat - of the 571 Issue*Order sites (docs/engine-external-evidence.md Step43) the 21 attack + 1 attackonce "
         "calls sit in ability/summon handlers and no lane-combat handler reacts to GetIssuedOrderId() (:6050/:6053), so "
         "lane attacks are left to engine acquisition: there is no map order left to transcribe. The env models that "
         "acquisition as nearest line row within the attacker's ua1r measured from its station (hits instant); it never "
         "reads uacq and never chases. DROPPED residual (Step43): 'wave ua1r/ua1b/ua1c absent' is not a gap of this "
         "family - waves are never Attackers (round_spawns -> (hp, armor, speed, raw) -> LineRow([hp, armor, speed, pos, "
         "boss]) and LineRow carries no attack data), the lane loop iterates ctx.army only, _tick has no enemy-damage "
         "path, and all 97 player-pool units carry Avul with uhpm=10, so wave attack data cannot change any modelled "
         "number. KNOWN w3u data defect (recorded, not invented): h011 (oS/JU/EU, recipe A01P) has ua1b=400/ua1c=0.55 "
         "but no ua1r, and h05P (VE/kU) has no ua1b and no ua1r; the hrif base SLK is not in the unpack and no "
         "Reforged-labelled source gives its range, so episode.make_attacker flags them with UA1R_MISSING/UA1B_MISSING "
         "sentinels (episode.missing_weapon_fields()) instead of guessing, and tests/test_advance_engine_approx.py pins "
         "both rawcodes. The jassdoc SetUnitAcquireRange quote is the Step43 entry already in "
         "docs/engine-external-evidence.md; the World Editor field-reference quote lives only in this file's "
         "ADVANCE_ENGINE_EXTERNAL table (docs/ was outside this change's lane).",
         ['advance', 'noop', 'attack_in_range_lane', 'wait'], 'any', ('compat', 'autonomous'),
         ["engine target acquisition is modelled as 'nearest line unit within the attacker's ua1r from its station', "
          "not as the engine's uacq-driven acquisition and chase."],
         'natural'),
        ('open_wisp', 'item_use', 'implemented', 'full', 'Zyt :34970-:35016 line-matched: Mto(1,$2710)<=24 -> $68303630 h060 and the special branch returns WITHOUT advancing Oo (picks[0] untouched); parity gate ModuloInteger(Oo[hyt]+1,2)==0; even branch redraws until Gyt!=ryt and keeps the lower LoadInteger(vo,...) count (Ryt<=Xyt ties to Gyt); odd branch draws once; SaveInteger(vo,...)+1 with Oo+1 per real pick; aPt(hyt,gyt) then CreateUnit(Player(hyt),gyt) with the Ao-keyed warehouse ability add for non-h060 (:35013-:35018: A0TJ when Ao[p] else A07Y; step37 audit: the earlier text said A0TJ/A0OV). Step37: the autonomous env stamps A07Y on every common (Ao starts false; only Pho :24516 flips it) via env._stamp_commons; the ability only enables the separate warehouse family, so the pick body is unaffected. Implementation ordr/episode.py:491 wisp_pick_mto over the shared OI; the old PO[g if 0<=g<=8 else 0] clamp was removed to match po[Gyt] exactly.', ['open_wisp'], 'build', ('autonomous',), [], 'natural'),
        ('open_evolution', 'item_use', 'implemented', 'partial', 'Step43 lane E: Rqt e0HP opening (:22059-:22080): ShowUnit+KillUnit, CreateUnit tO[Mto(0,12)] at Oj[p] (:22067); UQ[p]=PlaceRandomUnit(hQ,Player(NEUTRAL_PASSIVE),startX,startY) (:22070) drawn from the 32-member hQ pool (:83572-:83603, all weight 1.), paused + Ane2 (:22071-:22072), JQ=0 (:22073). ddt :49370-:49405 is wired to the lane loop: line deaths pass their A9A1 tag level, Vdt=level-1 selects the lane (:49372), JQ[Vdt]+1 (:49384); at $8c (140) CQ is set and the 0.02 s timer starts (:49385-:49403); adt :35816-:35842 fades 100 ticks = 2.0 s and creates a unit of UQ type at UQ position (:35827). The env is single-player, so one global counter models lane 0 only; the map has four per-lane arrays JQ/UQ/CQ[Vdt] (:22070, :49384, :49385, :49403) and lanes 1-3 are not modelled.', ['open_evolution'], 'build', ('compat', 'autonomous'), ['per-lane state for the hQ evolution body: UQ[Vdt] is the PlaceRandomUnit(hQ) body (:22070), JQ[Vdt] its exp and CQ[Vdt] its activation (Vdt = A9A1 level - 1, :49372-:49385, :49403); the single-player model keeps one global counter for lane 0 and does not model lanes 1-3', 'A9A1 gate on line rows: modelled LineRow defaults to tag level 1 (lane 0); the map stamps mZo+1 / K0o+1 per lane (:8592, :36720, :58298)'], 'natural'),
    ]
    for sid, kind, impl, fid, why, acts, ph, prof, rem, path in G:
        extra = {}
        if sid == 'quest_reroll_slot':
            extra['full_evidence'] = {
                'source': 'war3map-recovered.j Dgo :4888-:4895; assign OkF..Opo; HA :83362-:83449',
                'implementation': 'ordr/quest_source.ASSIGN_BODIES + env._on_quest_assigned (quest_dgo_*)',
                'checks': [
                    'all 18 SOURCE codes have ASSIGN_BODIES citing map fn/line/once_flag/listener',
                    'deal/swap sets quest_dgo_open+slot and once-only quest_dgo_listener',
                    'legacy Q000/Q002/Q003 p0 booleans still set',
                    'B1t gates/Mto/qA on shared OI (prior steps)',
                ],
            }
        if sid == 'open_wisp':
            extra['full_evidence'] = {
                'source': 'war3map-recovered.j Zyt :34970-:35016',
                'implementation': 'ordr/episode.py wisp_pick_mto (autonomous) / wisp_pick (compat)',
                'checks': [
                    'special roll Mto(1,$2710)<=24 returns $68303630 (h060) and does NOT touch Oo/picks',
                    'parity gate ModuloInteger(Oo[hyt]+1,2)==0 == (picks[0]+1)%2==0',
                    'even branch redraws until Gyt!=ryt and keeps the lower count, Ryt<=Xyt ties to Gyt',
                    'odd branch single Mto(0,8) draw, po[Gyt] with no clamp',
                    'SaveInteger(vo,...,+1) and Oo[myt]+1 once per real pick',
                ],
                'tests': ['tests/test_wisp_pick_source.py', 'tests/test_action_family_full_is_earned.py'],
                'divergence_fixed': 'removed the PO[g if 0<=g<=8 else 0] clamp the source does not have',
            }
        if sid in STEP36_SELL_EVIDENCE and fid == 'full':
            extra['full_evidence'] = STEP36_SELL_EVIDENCE[sid]
        out.append(_fam(sid, kind, impl, fid, why, acts, phase=ph, profiles=prof, remaining=rem, path=path,
                        test_literal=acts[0].split('<')[0], **extra))
    reviewed = {
        'buy_supply': ('implemented', 'full',
                       'OCF :22425-:22469 line-matched (registration Kdt(13,$68304158,Wxt) :83276, Wxt=OCF :80584): '
                       'ShowUnit+KillUnit consume the token; PLAYER_STATE_RESOURCE_GOLD +30 (:22435) is the refund; '
                       'three branches Mto(1,$3e8)<=10 -> $68303630 h060 (:22436), Mto(1,$64)<=50 -> uv[Mto(1,9)] '
                       '(:22446), else tO[Mto(0,12)] (:22456); the 1-in-1000 branch announces separately (:22440) and '
                       'the join announces again (:22466) - both present in source. w3u h0AX supplies ugol=100, usma=2, '
                       'usrg=3600; usrg is out of scope by arithmetic (3600s >> 41 rounds x 30s), not by omission. Step37: the uv branch adds A0TJ when Ao[p] else A07Y (:22453-:22456); the autonomous env stamps A07Y (Ao false, env._stamp_commons) and the warehouse move those abilities enable is the separate warehouse family.',
                       [], 'natural'),
        'buy_wood': ('implemented', 'full',
                     'qMt :65504-:65515 (registration Kdt(13,$6830414b,qst) :83083, qst=qMt :80574): ShowUnit+KillUnit '
                     'consume the token, LUMBER +1 (:65511), w[BMt]-1 stock decrement (:65512). The earlier note citing Loo '
                     'was WRONG: Loo is the GOLD gamble registered on $4830415a (:83086 oxt=Loo), and it only GRANTS wood '
                     'stock on graduation (`set w[Uoo]=w[Uoo]+5` :19767 then `AddUnitToStock(Vs[$6830414b],w[Uoo],7)`), which '
                     'is what WOOD_BUY_STOCK=5 and the max 7 encode. w3u h0AK: ugol=10000 (the shop charges it), usma=7.',
                     [], 'natural'),
        'buy_h0az': ('implemented', 'full',
                     'Loo :65574-:65585 (registration Kdt(13,$4830415a,oxt) :83086, oxt=Loo :80577): ShowUnit+'
                     'UnitApplyTimedLife consume the token; Mto(1,$64)>30 -> Mto($1f4,$1194) gold (:19746-:19747) i.e. 70% for '
                     '500..4500, else Mto($12c,$190) i.e. 300..400 when the roll is 30 or under (:19753); the running total '
                     'Vp[p] accumulates the WIN ONLY (:19758) and graduation fires at `Vp[Uoo]>=$88b8` = 35000 (:19760), which is '
                     'what HIGH_CAP encodes. w3u H0AZ ugol=500 usma=7 usrg=9 match HIGH_COST/HIGH_STOCK/HIGH_RESTOCK. The env '
                     'resets the restock clock when stock hits HIGH_STOCK (:1522-:1523) and clears graduated when the cap is '
                     'reached (:1533-:1534), matching `set Vs[Uoo]=CreateUnit(...,$68303843,...)` shop replacement.',
                     [], 'natural'),
        'buy_rare': ('implemented', 'full',
                     'JnF :17589-:17611 (registration Kdt(13,$48304230,Fxt) :83087, Fxt=JnF :80578): ShowUnit+'
                     'UnitApplyTimedLife consume the token; Mto(1,$64)<=99 -> PlaceRandomUnit(nU) and, unless the result is '
                     '$68303558 (h05X), UnitAddAbility($41305945 = A0YE); else PlaceRandomUnit(kU). Both branches '
                     'IssueImmediateOrder holdposition and announce over ALL players. Model matches: rare_pick_branch draws '
                     'randint(1,100)<=99, picks from pool nU else kU, and env stamps A0YE only on the nU branch when '
                     'raw != h05X.',
                     [], 'natural'),
        'buy_h0aw': ('implemented', 'partial',
                     'wnF :75119-:75161 (registration Kdt(13,$48304157,sxt) :83228, sxt=wnF :80581): ShowUnit+KillUnit consume the ticket, Hx[p]-1 (:75132), iE[p]+1 (:75133); KnF=15 (:75128) plus Bx[p] when pv==2 (:75134-:75136). `Mto(1,$64)>KnF` (:75137) is the FAILURE branch: pv==1 and Mto(1,2)==1 -> oO[Mto(0,41)] + A0YE (:75138-:75140, 카지노), else $68303647 h06G (:75143); a pv==2 failure adds 15 to Bx (:75147-:75148). Otherwise SUCCESS: cE+1, Bx=0, wv[Mto(0,13)] + A0YZ + holdposition (:75152-:75156). Step36 audit correction: the earlier text had the success/failure labels swapped. H0AW requires R00P (w3u ureq) which only the rp[2] 이세계 block researches (:5176-:5179), so in the autonomous profile buy_h0aw now carries the isekai gate and runs the same body as isekai_gamble (ep.isekai_draw on the shared OI); compat keeps its legacy body for the fixtures. H0AW_GOLD 3500 / H0AW_WOOD 5 are w3u ugol/ulum.',
                     ['A0YZ granted on the wv branch (:75155) has a cast handler Kdt(12,$4130595a,TWt) :83557 that is not modelled (isekai-only)'], 'natural'),
        'recycle': ('implemented', 'full',
                    'G5o :13251-:13270 (registration cWt=G5o :80701, A09G): ShowUnit+KillUnit consume the sold unit, '
                    'Wo[p]+1 (:13258), and every THIRD sale (`P5o-P5o/3*3==0` :13260) pays yEt 1 random wisp (:13262) plus '
                    'Mto(1,$64)<=35 -> LUMBER +1 (:13263-:13266). The env does army.remove + recycled+=1, `%3==0` -> '
                    '_random_wisp() plus `_mto(1,100)<=35`, exactly that order. The separate 리사이클 quest is '
                    'Cdo :8652-:8665 (`Wo[ndo]>=9` with `Wk[ndo]` active) and pays GetObjectName($65303138) x2 via '
                    '`gVo(Nk[ndo]+1)`; env models it as select_wisps += 2 behind `_recycle_quest_active()`, which requires '
                    'the dealt quest code Q016 (`$51303136` decodes to the four characters Q016), and checks '
                    '`recycled >= 9` on EVERY sale, matching Cdo\'s per-sale loop. No profile or difficulty term: the source '
                    'has none, and the earlier env-only `profile != autonomous` gate was removed once the source was read.',
                    [], 'natural'),
        'research': ('implemented', 'full',
                     'MSF :20434-:20520 (the research-finish handler): GetResearched() is the upgrade id, and `SetPlayerTechResearched(ZSF,YSF,GetPlayerTechCount(ZSF,uSF,true)+1)` raises that upgrade by one; the four `if GetResearched()==$52...` blocks that follow are CASCADES that also raise listed children (e.g. $52303034 -> five other ids). ordr/upgrades.py reads the whole w3q (110 upgrades, gold/wood/base/mod/areq/levels) and parses MSF into cascades(), and research(uid, levels) increments the researched id then every cascade child, which is exactly the handler. next_cost adds gold_inc * lv per level. The action is exposed as research:<uid> and appears in available_research only when the gold, wood and areq conditions hold. Research TIME is not modelled and research completes instantly; the w3q carries a build time but the env decision model has no clock to spend it on, and that gap is stated next to COMBAT_SUPPORTED rather than hidden.',
                     [], 'natural'),
        'trait_engineering': ('implemented', 'full',
                             "Pqt :24731-:24775 (registration Jxt=Pqt :80596): the navigation gate is K6F() and the handler rejects when fewer than 2 random wisps are held (`if iqt<2 then` with the '필요 개수 : 2개' message, :24738-:24743) and when LUMBER < 1 (:24744-:24749); it then walks the player's units and removes two wisps plus one lumber before granting the trait point. The env requires navigation=='특성공학' with held_wisps>=2 and wood>=1 in the mask, and the action spends exactly two held wisps and one wood for one trait point.",
                             [], 'natural'),
        'search': ('implemented', 'engine-approx',
                   'xjF :22702-:22748 (called from bqt :22750 as the chest-open body): Jp+1 (:22707); `if sjF<50 then FjF=Mto(1,2) else FjF=1` (:22708-:22712); an ES holder rolls `Mto(1,$64)<=35` -> QjF=1 else 2 (:22718-:22724); a US holder forces QjF=2 (:22725-:22727); FjF==1 with US and sjF<50 pays XEt(Player,QjF) = e018 select wisps (:22729-:22732, XEt :4745), FjF==1 otherwise pays yEt(Player,QjF) random wisps (:22736), FjF==2 pays mUt(Player,QjF) = e017 (:22741, mUt :4750), whose use handler BjF :7150-:7166 is PlaceRandomUnit(KE); then `if (not Pp)and Mto(1,$3e8)<=25` adds one berry gE[p] (:22743-:22744), Pp being set only on game-end paths (:11065, :62306). Step36: the autonomous profile now draws FjF/ES/berry with Mto on the shared OI (it used the python stream) and tracks gE as obs berries; spending berries is the separate berry_shop family. Cooldown is w3a A05D acdn (100.0, 80.0 at level 2 via AI10). Step37: e017 is created at Zc (:81306) and BjF fires on entering gc (:81305, ScF :83716), two disjoint rects, so the autonomous env holds it (obs held_e017) and the player opens it with open_e017 (BjF :7162 PlaceRandomUnit(KE)). Step38: the autonomous profile runs A05D on the game clock (ordr/game_clock.py): caster wW H0C4 (ucpt 0, :36411), base AHta Cast1 0 and Rng1 99999 (point target, no walk), amcs base 0; the 100 s / 80 s cooldown starts at the effect and carries across rounds via game_t0 += round_seconds (compat keeps whole rounds).',
                   ['engine runtime only: base SLK mirror not Reforged-labelled; queued orders'], 'natural'),
        'dig': ('implemented', 'full',
                'jyo :56151-:56205 (registration Xxt=jyo :80606): the A0G0 stack guard returns early (:56157-:56161); vyo=Mto(1,$64) (:56164); the stack ability is decremented and re-added (:56165-:56167); the pool choice is `(vyo<=90 and WN[pyo]>0)or pN[pyo]==0` (:56168), i.e. NORMAL when the roll is 90 or under and the normal pool is non-empty, OR unconditionally when the unique pool is empty - which is exactly `(roll<=DIG_NORMAL_PCT and normal) or not unique` in dig_item; the index is Mto(0,pool-1) and Vvo(p,idx,0/1) picks it (:56171-:56184); jv/hv count normal and unique draws (:56176, :56183); Gvo then applies the item effect (:56194). The env decrements dig_stack, draws through dig_item and applies apply_item_effect. The jv/hv counters are not carried and are not read by any other rule.',
                [], 'natural'),
        'gamble_h069': ('implemented', 'full',
                         'mnF :61110-:61136 (registration Qxt=mnF :80579): ShowUnit+KillUnit consume the token, CE[p]+1 (:61121); Mto(1,$64)<=55 sends $68303048 (h00H) and ADDS $41303947 (A09G, the sell ability) (:61122-:61125), else $68303130 (h010) with holdposition (:61129-:61130). absalom_gamble draws randint(1,100)<=55 -> h00H else h010, matching both rawcodes and the threshold. w3u h069 ugol=500 ulum=1 match ABSALOM_GOLD/WOOD.',
                         [], 'natural'),
        'fuse': ('implemented', 'partial',
                 'Source name = 조합 (combination recipe; map tip atp1="|cff1e90ff조합|cffffcc00(Z)|r" on A011). Action key remains fuse:<ability> (not item-fusion). ITEM requirement type = 조합 아이템 held-flag (AI00/AI01/AI02), not "ITEM x3" / item fusion. MODELED = UNIT/GOLD/WOOD/CHCT/IFCT/ITEM plus display-only UPUN and the two pass-checks KING (fails only when vv[p]>0, 패왕의길) and UBAN (fails only under an active ban table). IFCT (Step33) is a lumber requirement with a per-player inflation: tk[1]=cxo :38611-:38619 rejects when wj+Lv[p] exceeds lumber, tk[2]=WNo :32092-:32097 spends wj+Lv[p] and adds Pv[p]=5 (:57282) to Lv; the env tracks Lv as res[ifct_lv], which the player sees on the recipe board (:63557). Step35: SKPT (tk[1]=yxo :78725-:78732 rejects when wj > FOOD_USED; tk[2]=SNo :27487-:27491 spends it; bound :80538-:80539/:82961-:82970) and RMAX (tk[1]=Txo :29163-:29171 rejects when Dk > wj; tk[2]=kNo :56662 empty; bound :80546-:80547/:83001-:83010) are evaluated by the autonomous env against the observed trait points and round (ep.gated_recipes: A18P needs/spends 4 trait points, A1A6 only until round 40). Step38 item 3: 조합 아이템 / ITEM tk (tk[1]=rxo :69224 via nst :80540; ulo :69218; tk[2]=vNo :73840 -> Blo :73825 / bvo :73821) is modelled as per-player item_flags: grant via evo :15227 / dig :56192 / myo, check via IF.check, spend via IF.spend (Gvo effect stays). The three 조합 carriers A011 ([제한] 마르코 via Tro/Kdt spell), ET02 (태양의신/nika et chat→Teo), ET07 (세계의가희/u-ta et chat→PUF) are in gated_recipes; ET02 also needs Nv!=0 (Teo :28756) set by A186 WxF :32674 or A0DE nmo :62058, and Teo :28787 sets Nv=2 after 조합. TEST (ITEM x2) and SPEC/GREN remain board-only. Remaining blocked: RDUN 14 and PICK 6 gate on A800 (:34938 Zxo, :48388), which only the isekai (hell+) mode grants (isekai-only). 조합 is exposed as fuse:<ability> (API key kept); blocked recipes are excluded from the legal mask rather than silently allowed.',
                 ['RDUN x14 (isekai-only)', 'PICK x6 (isekai-only, unreachable on easy)'], 'natural'),
        'sell_ship': ('implemented', 'full',
                     'w5o :74464-:74476 (registration rWt=w5o :80706): ShowUnit+KillUnit consume the sold h060, then XEt(Player(K5o),1) pays ONE SELECT WISP (:74471) and LUMBER +1 (:74473). The env removes the ship and adds exactly one select_wisp plus one wood. Note the contrast with recycle/sell: those pay RANDOM wisps (yEt), this one pays a SELECT wisp (XEt), and the env keeps the two grant kinds distinct.', [], 'natural'),
        'gamble_h06B': ('implemented', 'full',
                       'dnF :49507-:49560 (registration xxt=dnF :80582): ShowUnit+KillUnit consume the token, PE[p]+1 '
                       '(:49516), then Mto(1,$64)<=15 FAIL (LE[p]+1 and a TriggerEvaluate(pQ), :49517-:49526), then '
                       'Mto(1,$64)<=2 -> CreateUnit($68303630) = h060 (GE[p]+1, :49527-:49541), then Mto(1,$64)<=50 -> '
                       'uv[Mto(1,9)] with holdposition (:49542-:49550), else PlaceRandomUnit. gamble_pick draws 15 / 2 / '
                       '50 in that order and falls through to pool UU; the A12 pool note is the PlaceRandomUnit stand-in. '
                       'w3u h06B ugol=200 ulum=1 usma=99 match GAMBLE_GOLD/WOOD.', [], 'natural'),
        'gamble_h06C': ('implemented', 'full',
                       'ICF :15600-:15640 (registration Nxt=ICF :80583): rE[p]+1 (:15612); `if pv[qnF]==3` grants an item '
                       'charge (:15613-:15614) and otherwise runs Mto(1,$64)<=30 FAIL then Mto(1,$3e8)<=45 ship then '
                       'PlaceRandomUnit(JU). mid_gamble draws 30 / 45-out-of-1000 in that order and falls through to pool '
                       'JU. w3u h06C ugol=1000 ulum=2 match MID_GOLD/WOOD. The pv==3 item-charge side effect is the one '
                       'piece the env does not carry, and it is listed in this reason rather than hidden: pv=3 is the '
                       '도박광 navigation, so without that navigation the branch cannot fire.', [], 'natural'),
        'gamble_h06D': ('implemented', 'full',
                       'YnF :33784-:33852 (registration Ixt=YnF :80580): EE[p]+1 (:33798); Mto(1,$64)<=30 FAIL pays '
                       '$68303647 and, when pv==2, ALSO LUMBER +1 (:33804-:33808); `pv!=1 and Mto(1,$64)<=4` pays $68303558 '
                       '(h05X, :33822); `if pv[GnF]==1 then XnF=0` (:33842) else XnF stays 50, and the tail picks EU when '
                       'Mto(1,$64)<=XnF else CU. highunit_gamble_branch_mto implements exactly that order with xn=0 for pv==1 '
                       'and 50 otherwise. w3u h06D ugol=2000 ulum=4 match HIGHU_GOLD/WOOD.', [], 'natural'),
        'gamble': ('implemented', 'full',
                   'The bare `gamble` key is the policy-facing alias for the h06B handler dnF :49507, which is the same '
                   'body documented under gamble_h06B: 15% fail, 2% h060, 50% uv[Mto(1,9)], else PlaceRandomUnit. The env '
                   'routes both names through ep.gamble_pick, so they cannot diverge. w3u h06B ugol=200 ulum=1.',
                   '[]', 'natural'),
        'gamble_h06B': ('implemented', 'full',
                       'dnF :49507-:49560 (registration xxt=dnF :80582): ShowUnit+KillUnit consume the token, PE[p]+1 '
                       '(:49516), then Mto(1,$64)<=15 FAIL (LE[p]+1 and a TriggerEvaluate(pQ), :49517-:49526), then '
                       'Mto(1,$64)<=2 -> CreateUnit($68303630) = h060 (GE[p]+1, :49527-:49541), then Mto(1,$64)<=50 -> '
                       'uv[Mto(1,9)] with holdposition (:49542-:49550), else PlaceRandomUnit. gamble_pick draws 15 / 2 / '
                       '50 in that order and falls through to pool UU. w3u h06B ugol=200 ulum=1 usma=99 match '
                       'GAMBLE_GOLD/WOOD.', [], 'natural'),
        'gamble_h06C': ('implemented', 'full',
                       'ICF :15600-:15640 (registration Nxt=ICF :80583): rE[p]+1 (:15612); `if pv[qnF]==3` grants an item '
                       'charge (:15613-:15614) and otherwise runs Mto(1,$64)<=30 FAIL then Mto(1,$3e8)<=45 ship then '
                       'PlaceRandomUnit(JU). mid_gamble draws 30 then 45-of-1000 in that order and falls through to '
                       'pool JU. w3u h06C ugol=1000 ulum=2 match MID_GOLD/WOOD.', [], 'natural'),
        'gamble_h06D': ('implemented', 'full',
                       'YnF :33784-:33852 (registration Ixt=YnF :80580): EE[p]+1 (:33798); Mto(1,$64)<=30 FAIL pays '
                       '$68303647 and, when pv==2, ALSO LUMBER +1 (:33804-:33808); `pv!=1 and Mto(1,$64)<=4` pays $68303558 '
                       '(h05X, :33822); `if pv[GnF]==1 then XnF=0` (:33842) else XnF stays 50, then EU when '
                       'Mto(1,$64)<=XnF else CU. highunit_gamble_branch_mto implements exactly that order. w3u h06D '
                       'ugol=2000 ulum=4 match HIGHU_GOLD/WOOD.', [], 'natural'),
        'gamble': ('implemented', 'full',
                   'The bare `gamble` key is the policy-facing alias for the h06B handler dnF :49507, the same body '
                   'documented under gamble_h06B: 15% fail, 2% h060, 50% uv[Mto(1,9)], else PlaceRandomUnit. The env '
                   'routes both names through ep.gamble_pick, so they cannot diverge. w3u h06B ugol=200 ulum=1.',
                   [], 'natural'),
        'select_wisp': ('implemented', 'full',
                        "e018 (흔함선택위습) is granted by XEt :4745-:4749 (DUt(...,$65303138,...)), e.g. search US branch :22732, sell_ship :74471, the Q016 recycle quest :8662 (x2) and Q001 :63270 (x3). Each e018 use handler is one of the nine `GetUnitTypeId(GetTriggerUnit())!=$65303138` bodies (CKt :8135-:8160 for uv[1], then :14472, :50252, :52816, :53596, :60547, :69814, :70887, :74727): qt+1 (:8144), ShowUnit+KillUnit, CreateUnit(Player, uv[k]) with holdposition - i.e. the player chooses which of uv[1..9] to take. The env spends one select_wisp per select_wisp:<raw> over ep.UV and does qt+1 in _e018_used. Step36 correction: Q004 and Q006 were listed here as select-wisp grants; they pay e017 (random KE) and e019 (random HE/VE) and are now modelled as such under quest_reroll_slot. The uid-less `select_wisp` mask entry is only the availability probe.",
                        [], 'natural'),
        'buy_h06f': ('implemented', 'full',
                     'Eoo :10747-:10763 (registration: the h06F sold-unit callback is `txt=function Eoo` :80576): ShowUnit+KillUnit '
                     'consume the token; Mto(1,$64)>25 pays Mto(10,50) with a 75% chance (:10753-:10754), else Mto(3,5) '
                     '(:10758). cheap_gamble draws randint(1,100)>25 then the matching range, so the branch and both '
                     'intervals are identical. w3u h06F: ugol=10 (CHEAP_COST) and usrg=11 (CHEAP_RESTOCK); there is no usma, '
                     'so the engine default of one item in stock is what the model encodes as CHEAP stock 1, and the env '
                     'refills one per usrg of GAME time across rounds (:2257-:2259), which is the engine rule the map relies '
                     'on rather than a rule the map states.',
                     [], 'natural'),
        'buy_h0al': ('implemented', 'full',
                     'VMt :31061-:31070 (registration Kdt(13,$6830414c,fst) :83084, fst=VMt :80575): ShowUnit+KillUnit '
                     'consume the token and PLAYER_STATE_RESOURCE_FOOD_USED +1 (:31067), announced as 특성포인트 1 획득 '
                     '(:31066). The env spends one stock and one H0AL_COST of gold and adds one trait point, which is '
                     'exactly FOOD_USED as a counter.',
                     [], 'natural'),
        'buy_h0ax': ('implemented', 'full',
                     'Same OCF :22425-:22469 handler as h0AX, because h062 registers the sold-unit callback per item on '
                     'the same function Wxt (:80584, :83276). The env routes it through shop_h062.roll_h0ax, whose three '
                     'branches mirror OCF: SHIP_ROLL Mto(1,$3e8)<=10 -> $68303630, UV_ROLL Mto(1,$64)<=50 -> uv[Mto(1,9)], '
                     'else TO_UNITS[Mto(0,12)]. Cost 100 is w3u h0AX ugol and the refund 30 is the +30 at :22435.',
                     [], 'natural'),
    }
    for k in ():
        kind = 'shop_gamble' if k.startswith('gamble') else 'shop_purchase'
        out.append(_fam(k, kind, 'exposed', 'unknown', 'not re-audited this step (body evidence from earlier steps not re-checked)', [k],
                        profiles=('compat', 'autonomous'), remaining=['not re-audited'], path='natural', test_literal=k))
    for k, (impl, fid, why, rem, ph) in reviewed.items():
        kind = 'shop_gamble' if k.startswith('gamble') else 'shop_purchase'
        extra = {}
        if k == 'dig':
            extra['full_evidence'] = {
                'source': 'war3map-recovered.j jyo :56151-:56205',
                'implementation': 'ordr/episode.py dig_item + apply_item_effect',
                'checks': [
                    'A0G0 stack guard (:56157-:56161)',
                    'pool choice (vyo<=90 and WN>0) or pN==0 (:56168)',
                    'index Mto(0,pool-1) through Vvo (:56171-:56184)',
                ],
                'tests': ['tests/test_final_family_sources.py'],
            }
        if k == 'gamble_h069':
            extra['full_evidence'] = {
                'source': 'war3map-recovered.j mnF :61110-:61136',
                'implementation': 'ordr/episode.py absalom_gamble',
                'checks': [
                    'Mto(1,$64)<=55 -> $68303048 plus A09G (:61122-:61125)',
                    'else $68303130 with holdposition (:61129)',
                    'w3u h069 ugol=500 ulum=1',
                ],
                'tests': ['tests/test_final_family_sources.py'],
            }
        if k == 'research':
            extra['full_evidence'] = {
                'source': 'war3map-recovered.j MSF :20434-:20520',
                'implementation': 'ordr/upgrades.py read_w3q + cascades + research',
                'checks': [
                    'SetPlayerTechResearched raises the researched id',
                    'four cascade blocks raise children',
                    'w3q carries 110 upgrades',
                ],
                'tests': ['tests/test_final_family_sources.py'],
            }
        if k == 'trait_engineering':
            extra['full_evidence'] = {
                'source': 'war3map-recovered.j Pqt :24731-:24775',
                'implementation': 'ordr/env.py trait_engineering branch',
                'checks': [
                    'rejects below 2 wisps (:24738)',
                    'rejects below 1 lumber (:24744)',
                    'spends two wisps and one lumber for one trait point',
                ],
                'tests': ['tests/test_final_family_sources.py'],
            }
        if k == 'buy_supply':
            extra['full_evidence'] = {
                'source': 'war3map-recovered.j OCF :22425-:22469',
                'implementation': 'ordr/env.py _buy_supply',
                'checks': [
                    'refund +30 gold (:22435)',
                    'Mto(1,$3e8)<=10 -> h060 (:22436)',
                    'Mto(1,$64)<=50 -> uv[Mto(1,9)] (:22446)',
                    'else tO[Mto(0,12)] (:22456)',
                    'w3u h0AX ugol=100 usma=2',
                ],
                'tests': ['tests/test_buy_supply_source.py'],
            }
        if k == 'buy_wood':
            extra['full_evidence'] = {
                'source': 'war3map-recovered.j qMt :65504-:65515',
                'implementation': 'ordr/env.py _buy_wood',
                'checks': [
                    'LUMBER +1 (:65511)',
                    'w[BMt]-1 (:65512)',
                    'w3u h0AK ugol=10000 usma=7',
                    'initial 5 from Loo :19767',
                ],
                'tests': ['tests/test_buy_supply_source.py'],
            }
        if k == 'buy_h0az':
            extra['full_evidence'] = {
                'source': 'war3map-recovered.j Loo :65574-:65585',
                'implementation': 'ordr/env.py _buy_h0az',
                'checks': [
                    'Mto(1,$64)>30 -> Mto($1f4,$1194)',
                    'else Mto($12c,$190)',
                    'cap $88b8 = 35000 (:19760)',
                    'w3u H0AZ ugol=500 usma=7 usrg=9',
                ],
                'tests': ['tests/test_buy_supply_source.py'],
            }
        if k == 'buy_rare':
            extra['full_evidence'] = {
                'source': 'war3map-recovered.j JnF :17589-:17611',
                'implementation': 'ordr/env.py _buy_rare',
                'checks': [
                    'Mto(1,$64)<=99 -> nU else kU (:17597)',
                    'A0YE only on nU, not h05X (:17599)',
                    'holdposition (:17605)',
                ],
                'tests': ['tests/test_buy_supply_source.py'],
            }
        if k == 'buy_h06f':
            extra['full_evidence'] = {
                'source': 'war3map-recovered.j Eoo :10747-:10763',
                'implementation': 'ordr/env.py _buy_h06f',
                'checks': [
                    'Mto(1,$64)>25 -> Mto(10,50) (:10753)',
                    'else Mto(3,5) (:10758)',
                    'w3u h06F ugol=10 usrg=11',
                ],
                'tests': ['tests/test_buy_supply_source.py'],
            }
        if k == 'sell_ship':
            extra['full_evidence'] = {
                'source': 'war3map-recovered.j w5o :74464-:74476',
                'implementation': 'ordr/env.py _sell_ship',
                'checks': [
                    'XEt(Player,1) ONE SELECT wisp (:74471)',
                    'LUMBER +1 (:74473)',
                    'ShowUnit+KillUnit (:74468)',
                ],
                'tests': ['tests/test_sell_ship_source.py'],
            }
        if k == 'recycle':
            extra['full_evidence'] = {
                'source': 'war3map-recovered.j G5o :13251-:13270',
                'implementation': 'ordr/env.py _recycle',
                'checks': [
                    'Wo[p]+1 (:13258)',
                    'every third sale pays one wisp (:13260)',
                    '35% lumber (:13263)',
                    'quest at Wo>=9 on every sale (:8657)',
                ],
                'tests': ['tests/test_buy_supply_source.py'],
            }
        if k == 'select_wisp':
            extra['full_evidence'] = {
                'source': 'war3map-recovered.j XEt :4745-:4749 (e018 grant); CKt :8135-:8160 and eight sibling e018 handlers',
                'implementation': 'ordr/env.py select_wisp:<raw> + _e018_used',
                'checks': [
                    'XEt creates $65303138 e018 (:4748)',
                    'each e018 handler creates one uv[k] (:8151) -> player choice over ep.UV',
                    'qt+1 per use (:8144)',
                    'Q004/Q006 are NOT e018 grants (e017 :22513, e019 :74372) - fixed step36',
                ],
                'tests': ['tests/test_quest_rewards.py', 'tests/test_buy_supply_source.py'],
            }
        if k == 'gamble_h06B':
            extra['full_evidence'] = {
                'source': 'war3map-recovered.j dnF :49507-:49560',
                'implementation': 'ordr/episode.py gamble_pick',
                'checks': [
                    '15% fail (:49517)',
                    '2% h060 (:49527)',
                    '50% uv[Mto(1,9)] (:49542)',
                    'w3u h06B ugol=200 ulum=1',
                ],
                'tests': ['tests/test_gamble_sources.py'],
            }
        if k == 'gamble_h06C':
            extra['full_evidence'] = {
                'source': 'war3map-recovered.j ICF :15600-:15640',
                'implementation': 'ordr/episode.py mid_gamble',
                'checks': [
                    '30% fail',
                    'Mto(1,$3e8)<=45 ship',
                    'w3u h06C ugol=1000 ulum=2',
                ],
                'tests': ['tests/test_gamble_sources.py'],
            }
        if k == 'gamble_h06D':
            extra['full_evidence'] = {
                'source': 'war3map-recovered.j YnF :33784-:33852',
                'implementation': 'ordr/episode.py highunit_gamble_branch_mto',
                'checks': [
                    '30% fail + lumber when pv==2 (:33804)',
                    'pv!=1 and <=4 h05X (:33822)',
                    'XnF=0 for pv==1 else 50 (:33842)',
                    'w3u h06D ugol=2000 ulum=4',
                ],
                'tests': ['tests/test_gamble_sources.py'],
            }
        if k == 'gamble':
            extra['full_evidence'] = {
                'source': 'war3map-recovered.j dnF :49507',
                'implementation': 'ordr/episode.py gamble_pick',
                'checks': [
                    'both keys route through gamble_pick',
                ],
                'tests': ['tests/test_gamble_sources.py'],
            }
        if k == 'buy_h0al':
            extra['full_evidence'] = {
                'source': 'war3map-recovered.j VMt :31061-:31070',
                'implementation': 'ordr/env.py buy_h0al branch',
                'checks': [
                    'FOOD_USED +1 (:31067)',
                    'cost 15000, stock max 1',
                ],
                'tests': ['tests/test_buy_supply_source.py'],
            }
        if k == 'buy_h0ax':
            extra['full_evidence'] = {
                'source': 'war3map-recovered.j OCF :22425-:22469',
                'implementation': 'ordr/shop_h062.roll_h0ax',
                'checks': [
                    'three branches match OCF',
                    'cost 100 refund 30',
                ],
                'tests': ['tests/test_buy_supply_source.py'],
            }
        out.append(_fam(k, kind, impl, fid, why, [k], phase=ph, profiles=('autonomous',), remaining=rem,
                        path='natural', test_literal=k, **extra))
    out.append(_fam('open_e017', 'item_use', 'implemented', 'full',
                    'Step37: e017 (안흔함위습) is created by mUt :4750-:4754 at Zc (:81306), and its handler BjF :7150-:7166 is an '
                    'enter-region trigger on gc (:81305, ScF :83716), a disjoint rect, so the player decides when to open it. BjF: '
                    'type guard $65303137 (:7155), ShowUnit+KillUnit (:7160-:7161), PlaceRandomUnit(KE) for the owner (:7162), '
                    'holdposition (:7163). Grants: search FjF==2 x QjF (:22741), Q004 x1 (:22513). The env holds the count '
                    '(obs held_e017) and open_e017 pops one KE unit by the accepted PlaceRandomUnit model.',
                    ['open_e017'], src=[':7150', ':4750'], path='natural', remaining=[],
                    full_evidence={'source': 'war3map-recovered.j BjF :7150-:7166, mUt :4750-:4754',
                                   'implementation': 'ordr/env.py open_e017 / _open_e017',
                                   'checks': ['spawn Zc :81306 disjoint from enter-rect gc :81305 -> held', 'PlaceRandomUnit(KE) :7162',
                                              'grant sites :22741 (search) and :22513 (Q004)'],
                                   'tests': ['tests/test_step37_held_e017.py', 'tests/test_quest_rewards.py']},
                    test_literal='open_e017'))
    out.append(_fam('open_e019', 'item_use', 'implemented', 'full',
                    'Step37: e019 (희귀위습) is created by gUt :74353-:74357 at Yc (:81308); its handler ikF :55269-:55295 is an '
                    'enter-region trigger on uc (:81307, ScF :83768), a disjoint rect, so it is held. ikF: type guard $65303139 (:55277), '
                    'ShowUnit+KillUnit (:55283-:55284), Mto(1,$64)<=99 -> PlaceRandomUnit(HE) + A0YE (:55285-:55287) else '
                    'PlaceRandomUnit(VE) (:55289), holdposition. Grant: Q006 x1 (:74372).',
                    ['open_e019'], src=[':55269', ':74353'], path='natural', remaining=[],
                    full_evidence={'source': 'war3map-recovered.j ikF :55269-:55295, gUt :74353-:74357',
                                   'implementation': 'ordr/env.py open_e019 / _open_e019',
                                   'checks': ['spawn Yc :81308 disjoint from enter-rect uc :81307 -> held',
                                              'Mto(1,$64)<=99 -> HE + A0YE else VE (:55285-:55289)', 'grant site :74372 (Q006)'],
                                   'tests': ['tests/test_step37_held_e017.py', 'tests/test_quest_rewards.py']},
                    test_literal='open_e019'))
    out.append(_fam('open_e016', 'item_use', 'implemented', 'full',
                    'Step37: e016 is created by DUt :4734-:4743 from the story bodies (n004 v5F, n005, n006, n00D: '
                    'story_rewards.STAGES e016) at Qc (:81283, e.g. :70462-:70464); its handler dxF :49768-:49789 is an enter-region '
                    'trigger on Fc (:81282, ScF :83702), a disjoint rect, so it is held. dxF: type guard $65303136 (:49776), '
                    'ShowUnit+KillUnit (:49782-:49783), PlaceRandomUnit(oS) at the start location (:49771/:49775/:49784), '
                    'holdposition (:49785). The env holds the count (obs held_e016) and open_e016 pops one oS unit by the accepted '
                    'PlaceRandomUnit model at the start location.',
                    ['open_e016'], src=[':49768', ':4734'], path='natural', remaining=[],
                    full_evidence={'source': 'war3map-recovered.j dxF :49768-:49789, DUt :4734-:4743',
                                   'implementation': 'ordr/env.py open_e016 / _open_e016; ordr/episode.py _source_story_reward (autonomous: held)',
                                   'checks': ['spawn Qc :81283 disjoint from enter-rect Fc :81282 -> held', 'PlaceRandomUnit(oS) :49784 at start location',
                                              'grant sites: story bodies with e016 (story_rewards.STAGES)'],
                                   'tests': ['tests/test_step37_story_autonomous.py']},
                    test_literal='open_e016'))
    out.append(_fam('open_e01A', 'item_use', 'implemented', 'full',
                    'Step38: e01A (초월위습) is created by DUt :4734-:4743 from the n001 story body r8F (:71499, story_rewards n001 e01A 1) '
                    'and has three enter-region handlers: ScF(mc,xAt) :83770 / ScF(Gc,NAt) :83771 / ScF(rc,WAt) :83772 with xAt=rOF, '
                    'NAt=YOF, WAt=yOF (:80735-:80737). Each guards the type $65303141 (:68483/:33578/:78145), ShowUnit+KillUnit, and '
                    'creates at the start location with holdposition: rOF h0BR (:68491), YOF h04S (:33586), yOF h05X + h060 '
                    '(:78153/:78156). The player picks the rect, so the env holds the count (obs held_e01A) and open_e01A:<mc|Gc|rc> '
                    'runs that handler. Before Step38 it was paid as a select wisp (wrong body).',
                    ['open_e01A:mc', 'open_e01A:Gc', 'open_e01A:rc'], src=[':33570', ':68475', ':78137', ':83770'], path='natural', remaining=[],
                    full_evidence={'source': 'war3map-recovered.j rOF :68475-:68496, YOF :33570-:33591, yOF :78137-:78161, ScF :83770-:83772',
                                   'implementation': 'ordr/env.py open_e01A:<rect> / _open_e01A; ordr/episode.py _source_story_reward (autonomous: held)',
                                   'checks': ['three rects mc/Gc/rc (:81300-:81302) map to rOF/YOF/yOF', 'outputs h0BR / h04S / h05X+h060 at start location, holdposition',
                                              'grant site r8F DUt :71499'],
                                   'tests': ['tests/test_step38_creation_coords.py']},
                    test_literal='open_e01A'))
    out.append(_fam('warehouse', 'spell_cast', 'implemented', 'full',
                    '창고로 이동 (A07Y tip) / 창고 나가기 (A0TJ tip) / 자동꺼내기 (Pho). Commons stamp A07Y or A0TJ by Ao[p] '
                    '(:8153,:22453,...). WNF :32072-:32090 undead: FtF :5200 instant SetUnitX/Y to uW centre Y-225, swap to A0TJ, '
                    'holdposition; jNF :55750-:55765 restores A07Y at uW centre. Env actions warehouse:store:<uid> / '
                    'warehouse:take:<uid>; lane combat skips A0TJ units. warehouse:ao_toggle runs the Pho gate the map runs: '
                    'Pho :24505-:24515 rejects unless the selected h06J lies inside MW[player] (:24511), then :24516 flips '
                    'Ao[p]; MW is assigned in yio :85927-:85930 from Ri/Xi/gi/Zi :81235-:81238 and the selector is created at '
                    'the MW centre (:10665), so the gate accepts every reachable env state. Step43: the last residual '
                    '(non-undead A07Y->eW branch, WNF :32084-:32086) is modelled and provably unreachable because every raw '
                    'the env can store/take is UV and every UV unit is undead in w3u utyp. Fusion nCF/v6t Oj placement for '
                    'A0TJ casters already cited.',
                    ['warehouse:store:<uid>', 'warehouse:take:<uid>', 'warehouse:ao_toggle'],
                    src=[':32072', ':55750', ':24516', ':24511', ':5200', 'war3map.w3a A07Y/A0TJ anam/atp1'],
                    path='natural',
                    remaining=[],
                    full_evidence={'source': 'war3map-recovered.j Pho :24505-:24524, MW :81235-:81238 / yio :85927-:85930, h06J :10665, WNF :32072-:32091, jNF :55750-:55767, eW :81284/:81313-:81315',
                                   'implementation': 'ordr/env.py _warehouse; ordr/warehouse.py pho_gate/pho_toggle/wnf_branch/mw rects',
                                   'checks': ['Pho gate: rect test against MW[player] (:24511) before the Ao flip (:24516)',
                                              'store: A07Y cast -> aPt, FtF to uW centre Y-225, swap to A0TJ, holdposition (:32077-:32090)',
                                              'take: A0TJ cast -> uW centre, restore A07Y (:55755-:55765)',
                                              'non-undead eW branch modelled but unreachable: the env only stores/takes ep.UV and all UV units are undead'],
                                   'tests': ['tests/test_warehouse.py', 'tests/test_step39_warehouse.py', 'tests/test_step37_warehouse_stamp.py']},
                    test_literal='warehouse'))
    out.append(_fam('berry_shop', 'player_choice', 'implemented', 'partial',
                    '베리 shop (UI label 베리). Skin spend TDo :28427-:28450: cost Xto(dE id), unlock Dlo, rebuild QnF/MkF. '
                    'Catalog ids 20-26: 흰색 날개/검은색 날개/파란색 날개/물 날개/불 날개/개인 오라/배틀 오라 (costs 50/50/50/100/100/100/150). '
                    'Env berry_shop:skin:<raw>:<id> spends gE and stamps ft[] ability. Search earn :22743 wired (autonomous). '
                    'Title shop aDo :35332 (칭호, account/clear gates), 포네그리프/원피스/clear berry earns, save-code gE :51359 remain.',
                    ['berry_shop:skin:<raw>:<id>'], src=[':28427', ':84696-:84709', ':22743'],
                    path='natural',
                    remaining=['title shop aDo :35332 (등록된 계정 / 클리어 칭호)', '포네그리프 :6074 / 원피스 :62565 / clear :56384 berry earns', 'save-code berries :51359'],
                    test_literal='berry_shop'))
    from ordr import game_clock as GC
    for f in out:
        if f['stable_id'] in STEP38_CLOCK_FAMILIES and f['fidelity'] == 'engine-approx':
            f['engine_external'] = [dict(e) for e in GC.ENGINE_EXTERNAL]
        elif f['stable_id'] == 'advance' and f['fidelity'] == 'engine-approx':
            # Step43: _fam's eng= is engine_assumptions, so the acquisition evidence needs its own table.
            f['engine_external'] = [dict(e) for e in ADVANCE_ENGINE_EXTERNAL]
    return sorted(out, key=lambda r: r['stable_id'])


def source_groups():
    from ordr import action_inventory as ai
    from ordr.objects import UNPACK
    text = (UNPACK / 'war3map-recovered.j').read_bytes().decode('utf8', errors='replace')
    inv = ai.extract_script(text, 'war3map-recovered.j')
    groups = {}
    for c in inv:
        g = groups.setdefault(c['category'], {'records': 0, 'verification': 'auto-candidate', 'player_entrypoint': {}})
        g['records'] += 1
        pe = str(c['player_entrypoint']); g['player_entrypoint'][pe] = g['player_entrypoint'].get(pe, 0) + 1
        if c['category'] == 'chat_command':
            g['alias_strings'] = g.get('alias_strings', 0) + len(c['params'].get('aliases', []))
        if c['category'] == 'event_registration' and c.get('boilerplate'):
            g['library_boilerplate'] = g.get('library_boilerplate', 0) + 1
    groups['engine_native_command'] = {'records': len(ai.ENGINE_COMMANDS), 'verification': 'auto-candidate', 'player_entrypoint': {'True': len(ai.ENGINE_COMMANDS)},
                                       'note': 'engine built-ins (not in map script)'}
    sync = ai.sync_registry(text)
    return dict(sorted(groups.items())), {'count': len(sync), 'records': [{k: x[k] for k in ('prefix', 'function', 'line', 'category', 'param')} for x in sync]}


def build():
    from ordr.objects import UNPACK
    prov = {'generator_version': GENERATOR_VERSION, 'rng_fidelity': 'OPEN-BUT-GATED: shared-OI arithmetic is pinned to the map expression set OI=ModuloInteger($10dcd*OI+1,$7fffffff) (:4117) with the canonical Blizzard.j ModuloInteger (truncating division plus the `if (modulus < 0) then modulus + divisor` guard), so OI stays in [0, 2^31-1) and Mto (:4111) always returns inside its requested band - the earlier negative-OI observation (OI -1017563188 -> Mto(1,100) -46) was a float-division defect in combat.modulo_integer, now corrected. Remaining gate is the unconverted draw sites plus unmodelled content, not the arithmetic. step25-27 natural traces stay contaminated (correction sidecars).', 'map_path': str(MAP),
            'map_sha256': _sha(MAP) if MAP.exists() else 'map_file_missing',
            'inputs_sha256': {n: _sha(UNPACK / n) for n in ('war3map-recovered.j', 'war3map.w3u', 'war3map.w3a', 'war3map.w3t', 'war3map.w3q') if (UNPACK / n).exists()},
            'code_sha256': {c: _sha(ROOT / c) for c in CODE}, 'probe_config': 'see probe_actions[].probe/probe_kind'}
    probes = probe_actions()
    prod = production_integration()
    fams = families()
    famset = {f for r in fams for f in r['env_actions']}
    import ordr.linear_policy as lp
    for r in fams:
        r['policy_supported'] = {a: any(p['policy_supported'] for p in probes if p['family'] == a) for a in r['env_actions']}
    allg = sorted(({'action': p['action'], 'family': p['family'], 'probe': p['probe'], 'env_mask': p['env_mask']}
                   for p in probes if p['env_mask'] == 'allowed' and not p['policy_supported']), key=lambda g: (g['family'], g['action'], g['probe']))
    gaps = [g for g in allg if not g['probe'].startswith('compat')]  # autonomous/policy probes only
    compat_legacy = [g for g in allg if g['probe'].startswith('compat')]  # legacy compat keys (not policy actions by design)
    groups, sync = source_groups()
    from collections import Counter
    cov = {}
    for prof in ('compat', 'autonomous', 'spatial_experimental'):
        rs = [r for r in fams if prof in r['profiles']]
        cov[prof] = {'families': len(rs), 'by_fidelity': dict(sorted(Counter(r['fidelity'] for r in rs).items())),
                     'note': 'family counts only; no completion percentage (denominator unknown)'}
    unc = sorted({p['family'] for p in probes if p['family'] not in famset})
    pri = [
        {'rank': 1, 'item': '경제 경로: step24 ledger - 목재는 전투보상 4개뿐이고 테스트 규칙의 h06B 4회가 전부 소모; recycle:<uid> 자연 경로 실측 후 h06C/환전소 연결',
         'criteria': ['경제자원 자연경로', '자율정책 선택폭'], 'evidence': ['step20 ppo3_variant wood 0', 'step21 gpo_variant Ev 0', 'step22 CPo1/2 no branch']},
        {'rank': 2, 'item': 'unknown 재감사: shop/gamble/research/select_wisp/open_wisp/quest 등 노출 패밀리 다수가 이번 감사에서 body 미재확인(unknown)',
         'criteria': ['맵근거완결도'], 'evidence': ['families fidelity=unknown count', 'source_groups spell_reaction auto-candidates']},
        {'rank': 3, 'item': '전투·시공간: trait/KC cast time·mana·cooldown, 바운티 처치판정, 전투중 exchange/navi 동기화 미지원',
         'criteria': ['전투/시공간 정확도'], 'evidence': ['trait fidelity reason', 'navi:gPo:2 remaining', 'exchange phase build only']},
    ]
    fc = dict(sorted(Counter(r['fidelity'] for r in fams).items()))
    return {'provenance': prov, 'complete_claim': False,
            'denominator_note': 'families = audit-known env/source action families; source_groups = regex auto-candidates; neither is the full player action count',
            'limits': ['dynamic registrations outside extractor regexes', 'engine default commands (only 10 listed)', 'sync payload variants',
                       'base SLK unavailable', 'only families listed were body-checked in steps 17-22; others unknown'],
            'families': fams, 'probe_actions': probes, 'policy_gaps': gaps, 'compat_legacy_keys': compat_legacy, 'source_groups': groups, 'sync29': sync,
            'coverage_by_profile': cov, 'top_priorities': pri, 'production_integration': prod,
            'summary': {'rng_fidelity': 'open-but-gated',
                        'fixture_conditional': 'natural autonomous reset succeeds on guarded-map-lcg for TRAIN 1000-1004; policy_gaps, probe_rows and coverage are computed from those natural runs, while the unconverted draw sites (wisp pick, pending-wisp 33% wood lcF, rare reroll lCF, PlaceRandomUnit) and unmodelled content remain the gate; family fidelity is a separate axis',
                        'families_total': len(fams), 'families_by_fidelity': fc, 'policy_gaps': len(gaps),
                        'unclassified_env_families': unc, 'probe_rows': len(probes),
                        'source_group_records': {k: v['records'] for k, v in groups.items()}, 'sync_records': sync['count']}}


if __name__ == '__main__':
    out = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else 'scratch/step23/action_audit.json')
    s = json.dumps(build(), ensure_ascii=False, indent=1, sort_keys=True)
    out.write_text(s, encoding='utf-8'); print(hashlib.sha256(s.encode()).hexdigest()[:16])
