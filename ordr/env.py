"""Round-boundary reset/step environment over existing episode transitions.

Decision grain: economy actions are instantaneous at a round decision point
after income; `advance` resolves one combat round at the existing dt=0.1
internal loop (spawn, research-at-combat-start, attacks, in-combat H0AZ/h06F
shops, boss-timeout), then increments the round if the player did not lose.
This is not a realtime engine and not a Gym-complete wrapper.

Executable actions: noop, advance, buy_supply, gamble (h06B), fuse, select_wisp.
Portal/story travel actions stay UNKNOWN and are never executed. Positions are
not invented. Unexposed original spending (wood, rare, otama, ships, DWT, OUT,
hangbeop, PLAN, named gambles) runs only inside ordr.legacy_drivers.play_current_heuristic
(compat regression path; never imported by autonomous code).
"""
from __future__ import annotations

import random

from ordr import episode as ep
from ordr import upgrades as UP
from ordr.action_interface import legal_action_mask
from ordr.fidelity import FidelityConfig
from ordr import shop_h062
from ordr import unit_state as US
from ordr import navigation as NAV
from ordr import world as WORLD
from ordr import fusion_counters as FC
from ordr import fusion_quest as FQ
from ordr import helper_kc as KCH
from ordr import quest_source as QS
from ordr import game_clock as GC
from ordr import wildcard_board as WB
from ordr.rules import STARTING_DEATHS, UCZ_SNAPSHOT_DK, Difficulty, unit_count_zero_map

EXECUTABLE = frozenset({'noop', 'advance', 'buy_supply', 'gamble', 'fuse', 'select_wisp', 'isekai_gamble'})
REWARD_CLEAR = 1
REWARD_DEFEAT = -1


STEP_MODES = ('round', 'event')
PROFILES = ('compat', 'autonomous')
MODES = ('off', 'isekai')  # 이세계 is a start-of-game MODE (rp[2]), not a difficulty: :17840-:17848 toggle, :5180 dx=true
# Mid-combat actions in step_mode='event'. The map has no mid-round phase ban (G5o :13251, V5o :31016, A9F :5312, s9F :69309,
# OCF :22425, Pqt :24731, B1t :6645, RcF :26723 carry no round/combat test), so besides the dedicated branches every action the
# mask allows also runs mid-round ('mask-allowed:*'). Research completes instantly (WC3 research time not modeled, same as build).
COMBAT_SUPPORTED = ('advance', 'research:*', 'trait:*', 'move:*', 'stop:*', 'mask-allowed:*')


class EpisodeEnv:
    def reset(self, *args, **kwargs):
        try:
            out = self._reset_impl(*args, **kwargs)
            if self.profile == 'autonomous':
                self._stamp_commons()  # step37: commons granted at setup carry A07Y like every later grant
            return out
        except QS.InvalidSimulation as ex:
            self.invalid = 'reset failed: ' + str(ex)  # never returned as an episode
            raise

    def _reset_impl(self, seed, difficulty=Difficulty.EASY, dt=0.1, *, config=None, control_mode='legacy', auto_research=None, auto_shop=None, heritage=None, step_mode='round', profile='compat', spatial=None, roll_state=None, mode='off'):
        config = config if config is not None else FidelityConfig()
        # 이세계 mode (:405 `boolean dx=false`, toggled through unit Ls at :17840-:17848, applied at :5180
        # `set dx=true` + :5181 `TriggerEvaluate(IQ)` -> ISF board :15993). Hell+ only: :17827
        # `if Lp<4 then` prints 지옥 난이도 이상에서만 ... (:17828) and returns (:17829). Lp is Difficulty.value,
        # so HELL==4 is the lowest difficulty that can pick the mode.
        if mode not in MODES:
            raise ValueError(f'mode must be one of {MODES}')
        if mode == 'isekai' and int(difficulty) < int(Difficulty.HELL):
            raise ValueError('이세계 mode requires HELL or above (:17827 if Lp<4 then ... return)')
        self.mode = mode
        self.isekai = (mode == 'isekai')
        self._next_uid = 1  # episode-scoped unit identity counter (unit_state.assign_ids)
        if heritage is not None and heritage not in ep.HERITAGE:
            raise ValueError('heritage must be one of ep.HERITAGE keys')
        self.heritage = heritage
        self.locked_shops = tuple(ep.HERITAGE[heritage][1]) if heritage is not None else ()
        if control_mode not in ('legacy', 'policy'):
            raise ValueError('control_mode must be legacy or policy')
        self.control_mode = control_mode
        if step_mode not in STEP_MODES:
            raise ValueError(f'step_mode must be one of {STEP_MODES}')
        if step_mode == 'event' and control_mode != 'policy':
            raise ValueError("step_mode='event' requires control_mode='policy'")
        self.step_mode = step_mode
        self._rc = None  # live ep.RoundCombat while phase == 'combat' (event mode only)
        if auto_research is None:
            auto_research = control_mode != 'policy'
        if auto_shop is None:
            auto_shop = control_mode != 'policy'
        self.auto_research = bool(auto_research)
        self.auto_shop = bool(auto_shop)
        if profile not in PROFILES:
            raise ValueError(f'profile must be one of {PROFILES}')
        if profile == 'autonomous':
            # contract: every strategic decision is a policy action; only game-native automation remains
            if control_mode != 'policy' or self.auto_research or self.auto_shop:
                raise ValueError("profile='autonomous' requires control_mode='policy' with auto_research/auto_shop off")
            if config.wisp_track != 'held':
                raise ValueError("profile='autonomous' requires FidelityConfig(wisp_track='held') (no env wisp opening)")
        if spatial not in (None, WORLD.GROUND_GRID_MODE):
            raise ValueError(f'spatial must be None or {WORLD.GROUND_GRID_MODE!r}')
        if spatial and profile != 'autonomous':
            raise ValueError('spatial mode requires profile=autonomous')
        self.spatial = spatial
        if spatial:
            self.station_of = self._sp_station      # RoundCombat reads attacker position through ctx hooks
            self.spatial_tick = self._sp_tick
            self.spatial_skip = self._sp_skip
            self.spatial_known_xy = self._sp_known_xy
            self.spatial_story_xy = self._sp_story_xy
            self.story_attrib = []
            self.story_counters = {'spatial': 0, 'legacy_abstract': 0}
            self.spatial_story_mode = 'exclusive'  # spatial verification contract; legacy hidden story path off for the Oc entity
        else:
            for k in ('station_of', 'spatial_tick', 'spatial_skip', 'spatial_known_xy', 'spatial_story_xy', 'story_attrib', 'story_counters', 'spatial_story_mode'):
                self.__dict__.pop(k, None)
        self.profile = profile
        # step38: game clock for w3a cast times / cooldowns. Only the autonomous profile in event step mode (production,
        # autonomous_rl.make_env) has decision points inside a round, so only there can a cast land between decisions;
        # compat and round-mode keep instant casts (their fixtures and body tests are unchanged).
        self.cast_clock = profile == 'autonomous' and step_mode == 'event'
        self.game_t0 = 0.0          # game seconds at the start of the current round (sum of played round lengths)
        self.pending_casts = []     # [{'land', 'action', 'key', 'ability', 'acdn', 'uid'}] cast ordered, SPELL_EFFECT pending
        self.cooldowns = {}         # (caster_key, ability) -> game second the ability is ready again
        self.cast_log = []
        self._landing = False
        if self.cast_clock:
            self.cast_tick = self._cast_tick  # RoundCombat calls ctx.cast_tick(rc, t) at the start of every tick
        else:
            self.__dict__.pop('cast_tick', None)
        self.ledger = []
        self._step_ledger = []
        self._terminal_reward_emitted = False
        self.combat_mandatory_gold_delta = 0
        self.combat_mandatory_wood_delta = 0
        self.combat_auto_gold_delta = 0
        self.combat_auto_wood_delta = 0
        if difficulty not in ep.END_ROUND:
            raise NotImplementedError('difficulty not modeled')
        self.seed = seed
        self.difficulty = difficulty
        self.dt = dt
        self.config = config
        self.story_enabled = ep.USE_STORY and config.story_track in ('optimistic-zero-travel', 'cited-route')
        self.story_travel = 0.0
        self.end_round = ep.END_ROUND[difficulty]
        self.rng = random.Random(seed)
        from ordr.combat import RollState
        self.invalid = None
        _oi0 = random.Random((seed * 2654435761) & 0xFFFFFFFF).randint(1, 1000000)
        if roll_state is not None:  # TEST-ONLY arithmetic fixture (unit tests); production/default never passes it
            self.yto_state, self.roll_source = roll_state, 'test-fixture'
        elif profile == 'autonomous':  # step 28: fail-closed shared OI
            self.yto_state, self.roll_source = QS.GuardedRollState(_oi0), 'guarded-map-lcg'
        else:
            self.yto_state, self.roll_source = RollState(_oi0), 'compat-unguarded'
        self.counts = {}
        self.picks = [0]
        self.army = [ep.make_attacker(ep.wisp_pick(self.rng, self.counts, self.picks)) for _ in range(5)]
        if profile == 'autonomous':
            for a in self.army:  # step38: the initial wisps are Zyt picks, so they are created where Zyt creates (aPt)
                self._apt_spawn(a, 'Zyt :35008/:35011 (initial wisps)')
        self.res = {'gold': ep.START_GOLD, 'wood': 0, 'chct': ep.START_CHCT}
        self.stock = ep.SUPPLY_STOCK
        self.cheap = 1
        self.cheap_t = 0.0
        self.fusions = 0
        self.procs = [0]
        self.gambles = {}
        self.traits = 0
        self.item_flags = set()  # step38 item 3: vN[p] flags (evo :15227 grant, bvo :73823 spend)
        self.nv = 0  # Nv[p] (WxF :32674 / nmo :62058 -> 1; Teo :28787 -> 2)
        self.player_disabled_abilities = set()  # SetPlayerAbilityAvailable(p,ab,false) e.g. A186 :32677
        self.outs = 0
        self.select_wisps = 0
        self.selects_used = 0
        self.navigation = None  # 항법 (DW one-time): None until HPo/ILo/oLo/qPo/ALo sets it
        self.ww_ability_levels = {}  # wW[p] ability levels (A0K8 via UPo:3 :5724)
        self.held_wisps = 0  # e0IX units held (wisp_track='held' only)
        self.evolution_wisps = 1 if self.config.wisp_track == 'held' else 0  # b9o :36427 e0HP 진화체위습
        self.evolution_exp = 0  # JQ[p] 경험치 "0 / 140" (:22074)
        self.evolution_active = False  # CQ[p] (:49386)
        self._evolution_opened = False
        self.evolution_body = None
        self.evolution_body_xy = None
        self.evolution_activate_at = None
        self.story_hero_xp = 0
        self.story_hero_ability = None
        # 'wildcard_level' is an alias property over wildcard_charges: the map holds ONE A09C charge pool
        # (navi:UPo:2 :5704-5708 +3, FXo :69773 +1, RcF :26732 reads/spends it).
        self.top_tier_ability_level = 0  # oVo :16038 'A0C0' level on wW[p] (Q014 reward)
        self.pv = 0  # pv[p] 도박광 sub-choice (oLo->PPo); 0 = not chosen
        self.kc = KCH.initial()  # KC[p] h08A helper (b9o :36423), not in army
        self.techs = set()  # SetPlayerTechResearched writes with no modelled reader (R037)
        self.unique_dig_stack = 0  # Jv[p] (DAo kind 1); A0BV/kco and CPo:3 grant via DAo; Uyo consumer still unmodelled
        self.vv = 0  # vv[p] 패왕의길 sub-choice (gPo); 0 = none
        self.top_tier = 0  # Ev[p]: +1 per counted fusion (dco :49320), never decremented
        self.kompu = None  # Yp[p] I009 charges (콤푸); None = Yp null (PPo:3 not chosen)
        self.exchange_used = frozenset()  # A0JR/A0BV SetPlayerAbilityAvailable false after one use
        self.rare_reroll_charges = 2  # Cv[p]: set Cv[Aoo]=2 (:57272); A0YE reroll action (lCF :58516) not modelled
        self.world = WORLD.World()  # per-uid position state (known only from traced CreateUnit coordinates)
        self._world_r = None
        self.fusion_counters = {k: 0 for k in ('Uv', 'dp', 'Dp', 'tv', 'sv', 'Bp', 'fp', 'Hp', 'bp')}  # xWo :77014 (Step 17)
        self.wildcard_charges = 0  # the one A09C charge pool: navi:UPo:2 +3 (:5704-5708) and FXo Q005 +1 (:69773); separate from the legacy self.wildcards
        self.ships_sold = 0
        self.otama_wood = 0
        self.otama_used = set()
        self.boss_left = {}
        self.boss_hp_initial = {}
        self.story_k = 0
        self.story_hp = None
        self.story_arm = 0.0
        self.story_done = []
        self.story_damage = 0.0
        self.story_rewards = dict(gold=0, wood=0, select_wisps=0, random_wisps=0, specials=0, uncommons=0)
        self.dwt_bought = 0
        self.specials_got = 0
        self.uncommons_got = 0
        self.high_made = 0
        self.boss_timeout = False
        self.fuses_this_round = 0
        self.wildcards = 0
        self.research_gold = [0]
        self.levels = dict(UP.start_levels())
        self._sync_levels()
        # A11S line-damage level (:57269 `set lp[Aoo]=21`, stamped on every unit created in the lane at
        # :52244/:52245 and :52301/:52324). The growth writes wired below move it: IM04 :14691 +20, TR05
        # :22012 +10, TR29 :27577 -10, AI20 :15221 +5, fNo :51648/:51659 +10 for a created h041/h048.
        # Not modelled: ET02 :28808/:28810 (needs the uQ==2 saint pick and Lp==6) and the h075 chest
        # :62573 (needs a vv==2 chest subsystem). See ordr.combat for the full table.
        self.a11s_level = ep.STARTING_A11S_LEVEL
        self.have_r00h = False
        self.researched = 0
        self.pending_wisps = 0
        self.high = ep.HIGH_STOCK
        self.high_t = 0.0
        self.high_won = 0
        self.graduated = False
        self.wood_attempts = 0
        self.quest_wood_open = False
        self.unique_items = 0
        self.quest_arch_open = False
        self.quest_gamble_open = False
        # Dgo :4889 assign-body effects (OkF/okF/…): open flags + slot index + first-time listener
        self.quest_dgo_open = {}       # (code, player) -> True after assign open[p]=true
        self.quest_dgo_slot = {}       # (code, player) -> aA slot index
        self.quest_dgo_listener = set()  # codes whose once_flag TriggerAddCondition/JcF fired
        self.rare_left = None  # map h08C has no usma/usrg and JnF has no counter: unlimited at RARE_COST
        self.wood_stock = ep.WOOD_BUY_STOCK
        self.h0aw_tickets = 0
        self.held_e017 = 0  # step37: e017 안흔함위습 held (mUt :4750 spawns at Zc :81306; BjF fires on entering gc :81305)
        self.held_e019 = 0  # step37: e019 희귀위습 held (gUt :74353 spawns at Yc :81308; ikF fires on entering uc :81307)
        self.held_e01A = 0  # step38: e01A 초월위습 held (r8F DUt :71499); three enter-rect handlers pick the payout (:83770-:83772)
        self.held_e016 = 0  # step37: e016 held (story DUt at Qc :81283; dxF :49768 fires on entering Fc :81282, ScF :83702)
        self.ao = False  # Ao[p] 자동꺼내기 OFF flag: default false; Pho :24516 / warehouse:ao_toggle flips it
        self.berries = 0  # gE[p] 베리: earn xjF :22743; spend TDo :28427 berry_shop:skin
        self.berry_unlocks = set()  # (unit_raw, skin_id) Dlo/BE
        self.berry_earn_disabled = False  # Pp
        self.isekai_bx = 0    # Bx[p] 리스크헷지 counter (:5594/:75148): +15 per isekai fail while pv==2, reset on success (:75153)
        self.isekai_rolls = 0  # iE[p] 이세계 attempts (:75133, reported :72530)
        self.isekai_successes = 0  # cE[p] 이세계 successes (:75152)
        self.h0ax_stock = shop_h062.H0AX_STOCK_MAX  # assumption: initial stock = usma (see shop_h062.provenance)
        self.h0al_stock = shop_h062.H0AL_STOCK_MAX  # same initial-stock assumption; usrg 3600 > episode
        self.quests = {}
        self.quests_done = 0
        self.quest_log = []
        # Step 26: source quest deal (t5t :4906 / x5t :4898, Player(0..3) :5192) - autonomous only, drawn from the SHARED
        # map OI (Mto :4111 / yto :4470 one state = self.yto_state). Step 25's separate quest RNG was a defect (removed).
        # on_assign before deal: map t5t/x5t call Dgo during assignment (HA TriggerExecute)
        self.quest_state = (QS.QuestState(self.yto_state, on_assign=self._on_quest_assigned)
                            if self.profile == 'autonomous' else None)
        self.qt = 0             # qt[p]: +1 per e018 use (CKt :8143 and 9 sibling handlers); game-cumulative
        self.quest_unpaid = []  # completed quests whose reward could not be paid (empty now that all 18 quests pay)
        self.hidden_hp = {k: v[1] for k, v in ep.HIDDEN_TARGETS.items()}
        self.hidden_done = set()
        self.search_unlocked = False
        self.dig_stack = 0
        self.search_ready_round = 0
        self.search_bonus = 0
        self.fast_unique_done = False
        self.today_only_done = False
        self.gamble_fails = 0
        self.gamble_fail_done = False
        self.high_gamble_fails = 0
        self.mid_gamble_fails = 0
        self.mid_fail_done = False
        self.recycled = 0
        self.recycle_done = False
        # Sell casts other than the common recycle: one counter per rarity (A9F/V5o/s9F/g5o).
        self.sold = {rarity: 0 for rarity in ep.SELL_RARITIES}
        self.sold_lumber = {rarity: 0 for rarity in ep.SELL_RARITIES}
        self.high_fail_done = False
        self.missions_done = 0
        self.here = ep.LC
        self.line = []
        self.deaths = STARTING_DEATHS
        self.lost = False
        self.max_count = 0
        self.r = 1
        self.qp = 0
        self.reserved = {}
        self.reserve = 0
        # POLICY state for the deep-chain mode (heuristic_teacher.DEEP_CHAIN_TARGET): how many
        # copies of each chain recipe have already been applied. chain_ready() needs this to
        # stop a recipe from re-firing once the tree's share of it is built.
        self.deep_chain_applied = {}
        self._apply_income()
        return self.observe()

    def _sync_levels(self):
        ep._LEVELS.clear()
        ep._LEVELS.update(self.levels)

    def rng_state(self):
        return self.rng.getstate()

    @property
    def terminated(self):
        return bool(self.lost or self.r >= self.end_round)

    def _ensure_ids(self):
        self._next_uid = US.assign_ids(self.army, self._next_uid)
        self._sync_world()

    def _sync_world(self):
        w = getattr(self, 'world', None)
        if w is None:
            return
        if self._world_r is not None and self._world_r != self.r and not getattr(self, 'spatial', None):
            # a round resolved: the combat model moves units by policy assumption (lane station), not map-verified
            w.invalidate_all('round resolved; lane-station combat assumption is not a map position')
        self._world_r = self.r
        uids = {a.uid for a in self.army}
        w.drop_missing(uids)
        for a in self.army:
            spawn = a.__dict__.pop('_spawn', None)
            if spawn is not None:
                if spawn[0] is None:
                    w.set_unknown(a.uid, spawn[1])
                else:
                    w.set_known(a.uid, spawn[0], spawn[1], state='known_created', order=spawn[2])
            elif not w.has(a.uid):
                w.set_unknown(a.uid, 'no creation coordinate traced for this env creation site')

    MOVE_TARGETS = ('entry', 'exit', 'oc', 'start')  # initial target catalog (parameterization, not a map limit)

    def _move_target_xy(self, name):
        import ordr.portals as P
        return {'entry': P.rect_center(P.ENTRY_REGIONS[0]), 'exit': P.rect_center(P.EXIT_REGION),
                'oc': P.rect_center(P.OC_RECT), 'start': self._start_xy()}[name]

    def _speed(self, raw):
        v = WORLD.motion_fields(raw)['umvs']
        try:
            v = float(v)
        except (TypeError, ValueError):
            return None
        return v if v > 0 else None

    def ct_state(self):
        """Ct[p]: +1 at boss spawn (l0o :58292, g0o :52235), -1 on boss kill (vlt :74252); a boss alive at the check
        is a loss (Vfo :31509). Between rounds of a running, not-lost episode it is 0; otherwise unknown (None)."""
        if self.terminated or self.lost or self.boss_timeout:
            return None
        if getattr(self, '_rc', None) is not None:
            return self._combat_ct(self._rc)
        return 0

    def la_state(self):
        """lA[p]: +1 only in YZo (:8582) from the H0AO..H0AU mission purchases (Kdt(13,...) :83354-:83360), none of
        which is an env action, so it stays at its initial 0."""
        return None if self.terminated else 0

    def _spatial_mask(self, mask):
        for a in self.army:
            p = self.world.position(a.uid)
            if p['state'] == 'unknown' or self._speed(a.raw) is None:
                continue
            for t in self.MOVE_TARGETS:
                if WORLD.waypoints(p['xy'], self._move_target_xy(t)) is not None:
                    mask[f'move:{a.uid}:{t}'] = 'allowed'
            if p['order'] == 'move':
                mask[f'stop:{a.uid}'] = 'allowed'

    def _spatial_step(self, effective):
        from ordr import orders as ORD
        kind, uid, *rest = effective.split(':')
        uid = int(uid); p = self.world.position(uid)
        if kind == 'stop':
            # IssueImmediateOrder stop = ORD.ORDER_IDS['stop'] (851972); jassdoc EVENT_UNIT_ISSUED_ORDER
            self.world.set_known(uid, p['xy'], p['source'], state=p['state'], order='stop', in_story=p['in_story'])
            return
        # IssuePointOrder move = ORD.ORDER_IDS['move'] (851986); pathing residual remains
        pts = WORLD.waypoints(p['xy'], self._move_target_xy(rest[0]))
        self.world.set_known(uid, p['xy'], p['source'], state=p['state'], order='move', in_story=p['in_story'], path=pts)

    def _sp_station(self, a):
        p = self.world.position(a.uid)
        return p['xy'] if p['state'] != 'unknown' else self.here  # unknown: legacy abstract lane station (not a map position)

    def _sp_known_xy(self, a):
        p = self.world.position(a.uid)
        return p['xy'] if p['state'] != 'unknown' else None

    def _sp_story_xy(self, a):
        """Known xy of a unit standing (not walking) in the story zone; None otherwise (Step 14)."""
        p = self.world.position(a.uid)
        return p['xy'] if (p['state'] != 'unknown' and p['in_story'] and p['order'] != 'move') else None

    def _sp_skip(self, a):
        p = self.world.position(a.uid)
        return p['state'] != 'unknown' and (p['order'] == 'move' or p['in_story'])

    def _combat_ct(self, rc):
        if not rc.boss_raw:
            return 0  # Ct only increments in boss spawns (l0o :58292 / g0o :52235)
        return sum(1 for u in rc.line if len(u) > 4 and u[4] == rc.boss_raw)

    def _sp_tick(self, rc, t, dt):
        """Move walking known units over one combat tick; RiF/HiF fire on the first rect crossing inside the tick."""
        import ordr.portals as P
        for a in list(rc.army):
            p = self.world.position(a.uid)
            if p['state'] == 'unknown' or p['order'] != 'move' or not p['path']:
                continue
            xy, rest, visited = WORLD.advance_along(p['xy'], p['path'], self._speed(a.raw) * dt)
            done = len(rest) <= 1
            self.world.set_known(a.uid, xy, 'ground-grid-experimental walk (tick dt)', state='known_moved',
                                 order=('stop' if done else 'move'), in_story=p['in_story'], path=(None if done else rest))
            prev = p['xy']
            for v in visited:
                rect = P.EXIT_REGION if p['in_story'] else P.ENTRY_REGIONS[0]
                hitp = None if P.rect_contains(rect, *prev) else WORLD.segment_rect_entry(prev, v, rect)
                if hitp is not None:
                    self.world.set_known(a.uid, hitp, 'region entry point', state='known_moved', order='move', in_story=p['in_story'])
                    if p['in_story']:
                        WORLD.portal_return(self.world, a.uid, player_id=0)
                        q = self.world.position(a.uid)
                        self.world.set_known(a.uid, q['xy'], q['source'], state=q['state'], order='stop', in_story=False)
                    else:
                        WORLD.portal_enter(self.world, a.uid, player_id=0, ct=self.ct_state(), la=self.la_state())  # fail-closed: boss_timeout/terminal -> None
                        q = self.world.position(a.uid)
                        if not q['in_story']:
                            # RiF blocked (Ct/lA != 0): TimerStart(KMo(p),0.,false,tq) :26941 with tq=KiF :79661; KiF
                            # :18616-:18619 only shows the 'boss or mission unit alive' text and recycles the timer (Uqo), so
                            # there is no retry: the unit stays inside Sc on its order and must leave and re-enter (traced)
                            self.world.set_known(a.uid, xy, p['source'], state='known_moved', order=('stop' if done else 'move'), path=(None if done else rest))
                    break
                prev = v

    def _start_xy(self):
        return WORLD.start_locations()[0]['xy']

    # Jyt :85291-:85310 (run at init, ExecuteFunc :81393): SaveReal(jo,0,type,dx) / SaveReal(jo,1,type,0.) per common.
    JO_OFFSETS = {'h003': 0.0, 'h002': 256.0, 'h001': 512.0, 'h007': 768.0, 'h004': 1024.0, 'h008': 1280.0,
                  'h005': 1536.0, 'h009': 1792.0, 'h006': 2048.0}

    def _apt_xy(self, raw):
        """aPt :8119-:8134: (ko,no) = player start location; if HaveSavedReal(jo,0,type): GetRectCenter(uW[p]) + (dx,dy),
        and no -= 225 when Ao[p]. uW[0]=gh (:85923) = Rect(-4832.,3168.,-4704.,3296.) (:81197)."""
        if raw in self.JO_OFFSETS:
            x0, y0, x1, y1 = WORLD.rects()['gh']['rect']
            x, y = (x0 + x1) / 2 + self.JO_OFFSETS[raw], (y0 + y1) / 2
            if getattr(self, 'ao', False):
                y -= 225.0
            return (x, y), f'aPt :8126-:8131 uW[0]=gh :85923/:81197 + jo offset {self.JO_OFFSETS[raw]:g} (Jyt :85291)'
        return self._start_xy(), 'aPt :8123-:8125 ' + WORLD.START_SOURCE

    def _shop_spawn(self, new, site, oj_else):
        """OCF :22437-:22462 / dnF :49530-:49559: h060 at the start location; a uv common after aPt (ko,no); the remaining
        branch (tO / PlaceRandomUnit(UU)) at GetRectCenter(Oj[p]) when oj_else, else (ICF :15603/:15608, JnF :17589/:17593)
        the start location. The branch is identified by the raw: uv, UU, tO and h060 are disjoint sets. Autonomous only."""
        if getattr(self, 'profile', None) != 'autonomous':
            return
        if new.raw in self.JO_OFFSETS:
            self._apt_spawn(new, site + ' (uv branch)')
        elif new.raw != 'h060' and oj_else:
            new._spawn = (self.OJ0_XY, site + ' at GetRectCenter(Oj[0]=Mh :58193/:81193)', 'holdposition')
        else:
            new._spawn = (self._start_xy(), site + ' at ' + WORLD.START_SOURCE, 'holdposition')

    def _apt_spawn(self, new, site):
        """Step38 item 2: creation coordinate of a CreateUnit(Player(p),type,ko,no) after aPt(p,type), holdposition.
        Autonomous only (the story and spatial move model live there; compat world/fixtures unchanged)."""
        if getattr(self, 'profile', None) != 'autonomous':
            return
        xy, src = self._apt_xy(new.raw)
        new._spawn = (xy, site + ' at ' + src, 'holdposition')

    def observe(self):
        self._ensure_ids()
        mask = self.mask()
        copied_mask = {}
        for key, value in mask.items():
            copied_mask[key] = list(value) if isinstance(value, list) else value
        obs = {
            'round': self.r,
            'gold': int(self.res['gold']),
            'wood': int(self.res['wood']),
            'deaths': int(self.deaths),
            'berries': int(getattr(self, 'berries', 0)),
            'held_e017': int(getattr(self, 'held_e017', 0)),
            'held_e019': int(getattr(self, 'held_e019', 0)),  # gE[p], shown to the player (e7t :73718 "... 베리")
            'held_e016': int(getattr(self, 'held_e016', 0)),
            'held_e01A': int(getattr(self, 'held_e01A', 0)),
            # step37: the story boss stands at Oc on the map for every player to see (stage index = rv-1, HP bar shown);
            # 0/0 when the story is not simulated.
            'story_stage': int(self._story_live()[0]),
            'story_hp_frac': float(self._story_live()[1]),
            # step38 game clock (autonomous): casting bar and greyed-out (cooldown) command buttons the player sees
            'game_time': float(self.game_now()) if getattr(self, 'cast_clock', False) else 0.0,
            'pending_casts': len(getattr(self, 'pending_casts', ()) or ()),
            'casting_uids': sorted(p['uid'] for p in (getattr(self, 'pending_casts', ()) or ()) if p['uid'] is not None),
            'on_cooldown': (sum(1 for t in self.cooldowns.values() if t > self.game_now() + 1e-9)
                            if getattr(self, 'cast_clock', False) else 0),
            'army': [a.raw for a in self.army],
            'army_size': len(self.army),
            'stock_supply': int(self.stock),
            'select_wisps': int(self.select_wisps),
            'wood_stock': int(self.wood_stock),
            'rare_left': 1,  # informational only: the map has no rare-shop cap (h08C usma/usrg absent, JnF uncounted)
            'chct_charges': ep.charges(self.res),  # Kp[p] 변화가능 횟수 (:57273 init 2; Cxo :8803 checks, oNo :62878 spends)
            # step38 item 3: vN item icons the player holds, and Nv the ET02 command checks
            'item_flags': sorted(getattr(self, 'item_flags', ()) or ()),
            'nv': int(getattr(self, 'nv', 0)),
            # Lv[p] IFCT lumber inflation (WNo :32097 +Pv=5 :57282). Player-visible: the recipe board Ewt (:63786, on the
            # player's own trigger) draws "<wj+Lv>목재 기본 : wj / 증가량 : Lv" (:63557) in a text tag shown only to that
            # player (:63549 SetTextTagVisibility(..., GetLocalPlayer()==Fwt)); gwt repeats it in the recipe text (:63685).
            'ifct_lv': ep.ifct_lv(self.res),
            'line_count': len(self.line),
            'fuses_this_round': int(getattr(self, 'fuses_this_round', 0)),
            'have_r00h': bool(getattr(self, 'have_r00h', False)),
            'fusions_total': int(getattr(self, 'fusions', 0)),
            'fusion_counters': dict(self.fusion_counters),
            'fusion_counter_contract': {'counted_paths': ['policy fuse:<ability> (env._fuse_recipe)'],
                                        'compat_auto_fuse': 'not counted (legacy compat counters missing)',
                                        'dynamic_abilities': 'source-traced (Step 19): no script writes of counted ids on player fusion results before xWo; presence = unit_state.has_ability (w3u + overlay)',
                                        'hero_test': 'source: IsUnitType(UNIT_TYPE_HERO) (dco :49318) via the upro hero-name field; the old uppercase-rawcode shortcut was refuted by h06B/C/D (lowercase heroes) and H0B0/H0AZ (uppercase non-heroes)'},
            'story_reward_contract': {'legacy': 'legacy-compat-not-source-verified',
                                      'spatial_exclusive': 'modelled: e019/e01A wisp grants, h05Y placement, R01O/P/Q story markers (write-only); engine/UI utilities: ForGroup group algebra, Leaderboard display, mkF wrapper'},
            'high_made': int(getattr(self, 'high_made', 0)),
            'upgrades': dict(self.levels),
            'graduated': bool(self.graduated),
            'lost': bool(self.lost),
            'terminated': bool(self.terminated),
            'story_track': self.config.story_track,
            'armor_track': self.config.armor_track,
            'control_mode': self.control_mode,
            'in_combat_shop_purchases': 'legacy_auto' if self.auto_shop else 'disabled',
            'mask': copied_mask,
            'trait_points': int(getattr(self, 'traits', 0)),
            'held_wisps': int(self.held_wisps),
            'wildcard_charges': int(self.wildcard_charges),
            'isekai': bool(getattr(self, 'isekai', False)),
            'isekai_contract': {'toggle': 'rp[2] :17840-:17848 -> :5173-:5181 set dx=true; hell+ only (:17827 if Lp<4 then)',
                                'board': 'ISF :15993 places wv[0..13] (:13678-:13691) for Player(7) - a display board, not player stock',
                                'acquisition': 'the 14 are in no useu/utra list, so no shop teaches them: the H0AW sale callback '
                                               'wnF (:83228 Kdt(13,$48304157,sxt) -> :75119) is the player path; success grants '
                                               'wv[Mto(0,13)] (:75154), and A0MA/sco (:69851, 20 콤푸) grants the same pick',
                                'draw': 'Mto-only on the shared OI: :75137 if Mto(1,$64)>KnF (KnF=15 :75128, +Bx if pv==2 :75135)',
                                'gate': 'w3u H0AW ureq=R00P; R00P is researched only at :5176-:5179 inside the rp[2] block, '
                                        'so the shop does not teach the ticket while the mode is off',
                                'bx': int(getattr(self, 'isekai_bx', 0)), 'rolls': int(getattr(self, 'isekai_rolls', 0)),
                                'successes': int(getattr(self, 'isekai_successes', 0)),
                                'stock': 'tickets = Hx[p], stock of h0AW @$48304157 in the player shop Vs[p]; currently'
                                         ' only casino PPo:1 tops it up (:5594 2*Hx+iE, :5595 AddUnitToStock)'},
            'pv': int(self.pv),
            'recycle_count': int(self.recycled),
            'sold': {k: int(v) for k, v in self.sold.items()},
            'sell_contract': {'rare': 'A9F :5312 via Kdt(12,$41304239,mWt) :83546: yEt 2 (:5319) + lumber 1 (:5321), no roll',
                              'special': 'V5o :31016 via Kdt(12,$41304241,LWt) :83545: yEt 1 (:31023) + Mto(1,100)<=35 lumber (:31024)',
                              'uncommon': 's9F :69309 via Kdt(12,$41304238,PWt) :83544: Mto(1,100)<=50 -> yEt 1 (:69317), then an independent Mto(1,100)<=20 lumber (:69321) on both outcomes',
                              'loot': 'g5o :52399 via Kdt(12,$41303830,GWt) :83547: Mto(1,100)<=37 -> yEt 1 (:52407) with Mto(1,100)<=40 lumber nested inside (:52408)',
                              'rarity': 'the sell ability in the unit w3u uabi (ep.sell_tag / ep.SELL_TAGS); no unit carries two',
                              'target': 'sell:<rarity>:<uid>; each sale removes exactly one unit (ShowUnit false + KillUnit)',
                              'phase': 'any phase: no round/combat guard in the handler (G5o :13251, V5o :31016, A9F :5312, s9F :69309); mid-round the env runs it through the ordinary dispatch when the mask allows it (step33 open_midcombat)'},
            'recycle_contract': {'source': 'A09G Kdt(12) :83543 -> G5o :13251 (caster sold, Wo+1; every 3rd: yEt 1 + Mto(1,100)<=35 lumber 1)',
                                 'target': 'recycle:<uid> (autonomous); plain recycle = legacy compat env-chosen unit',
                                 'nine_sales': '리사이클 +2 e018 is a quest reward (:8657) - autonomous: not granted (quest assignment not modelled); compat: legacy unconditional',
                                 'phase': 'any phase: no round/combat guard in the handler (G5o :13251, V5o :31016, A9F :5312, s9F :69309); mid-round the env runs it through the ordinary dispatch when the mask allows it (step33 open_midcombat)'},
            'quest_slots': ([{'slot': s, 'code': self.quest_state.ba[(0, s)], 'name': QS.SOURCE_QUESTS[self.quest_state.ba[(0, s)]][0],
                              'done': bool(self.quest_state.done[(0, s)]), 'model': QS.SOURCE_QUESTS[self.quest_state.ba[(0, s)]][2]}
                             if self.quest_state.ba[(0, s)] is not None else
                             {'slot': s, 'code': None, 'name': 'empty (out-of-range Mto index)', 'done': True, 'model': 'unmodelled'}
                             for s in range(3)] if self.quest_state is not None else []),
            'rng_contract': {'shared_oi': 'autonomous Mto/yto sites on yto_state: quest deal/reroll, recycle 35%, A0CI/A0EZ/A0DB, combat yto',
                             'blocked': 'dnF/ICF/YnF/mnF gambles and JnF rare are source-verified Mto but still draw on the python rng; the :34970 wisp-open site and the lcF pending-wisp 33% wood roll (:58916) are now on the shared OI because ModuloInteger is pinned to the engine remainder (:4117)',
                             'native': 'PlaceRandomUnit pool picks -> independent per-call uniform draw (all 382 adds weight 1.) from the env seeded rng; engine-external evidence (eval_preflight.ENGINE_EXTERNAL_EVIDENCE, docs/engine-external-evidence.md): weighted pick, entry not consumed, one global unseeded-by-map engine stream, so only the distribution is reproducible',
                             'modulo': 'engine-external: Blizzard.j ModuloInteger (user-accepted 2026-11-10 04:17 KST; the map calls it but never defines it). RESOLVED from canonical Blizzard.j: ModuloInteger = dividend - (dividend/divisor)*divisor '
                                       'with JASS truncating division, then `if (modulus < 0) then set modulus = modulus + divisor`. '
                                       'For the map\'s positive divisor $7fffffff (:4117) the guard makes the remainder non-negative, '
                                       'so OI is always in [0, 2^31-1) and Mto (:4111) always lands inside its requested range - '
                                       'combat.modulo_integer implements exactly that. Earlier note that OI could be negative was '
                                       'the float-division defect, not an engine dependency.',
                             'roll_source': self.roll_source,
                             'fail_closed': 'autonomous: out-of-range OI/Mto raises InvalidSimulation (reset raises; step marks instance invalid); no clamp/re-draw',
                             'compat': 'compat legacy unguarded RollState - not source-verified',
                             'unconverted': 'see scratch/step27/source_rng_table.txt'},
            'quest_unpaid_rewards': list(self.quest_unpaid),
            'qt': int(self.qt),
            'quest_swap_used': bool(self.quest_state.swap_used[0]) if self.quest_state is not None else False,
            'quest_contract': {'assignment': 'random 3 per player at start (t5t :4906 / x5t :4898 Mto pool), one slot reroll before r10 (B1t :6636)',
                               'autonomous': 'source deal of Q000..Q017 at reset; quest_swap:<slot> = B1t; quest:<code> accept-any fail-closed; completion only for assigned slot, once',
                               'rng': 'autonomous: deal/reroll draw from the shared map OI (Mto/yto one state = yto_state, also combat yto, recycle 35%, A0CI/A0EZ/A0DB); not a whole-engine call-order reproduction: other env draws remain python random (step26 rng map)',
                               'gate_only': 'Q004/Q005/Q006: source sets dA then grants item/wildcard atomically; env sets done (slot consumed, reroll blocked as in source) and pays the grant in the same handler: Q004/Q006 -> select_wisps (e017/e019), Q005 -> wildcard_charges via FXo (+1 A09C level) - no quest is gate_only any more',
                               'qt': 'Q001 counts e018 uses (qt, CKt :8143 + siblings), not e018 holdings',
                               'in_combat': 'source B1t has no combat gate (only Dk>=10 / one use, :6645); env event mode allows quest_swap mid-round when the mask allows it',
                               'models': 'all 18 quests modelled incl. Q000/Q002/Q003/Q004/Q005/Q006/Q007/Q014/Q015 rewards (e017/e019/e018/royal-loader/trait-point/wildcard)',
                               'compat': 'legacy accept-any kept for fixtures'},
            'kompu': self.kompu,
            'exchange_contract': {'source': 'PPo :5615-:5645; ICF :15613; Kdt(12) :83323-:83329',
                                  'supported': sorted(EXCHANGE), 'used_one_time': sorted(self.exchange_used),
                                  'unsupported': {},
                                  'modelled': {'A0BV': '유니크 아이템 발굴 kco :56989', 'A0MA': '랜덤유닛 sco :69835 (dx)'},
                                  'mode': ('dx(이세계) on: A0MA enabled' if getattr(self, 'isekai', False) else 'dx(이세계) off: A0MA disabled'),
                                  'phase': 'any phase: native casts have no phase gate (Kdt(12) :83323-:83329); mid-round the env runs an exchange when the mask allows it (charges/kompu still gate it)'},
            'vv': int(self.vv), 'top_tier': int(self.top_tier),
            'kc': {'raw': KCH.RAW, 'abilities': sorted(KCH.abilities(self.kc)), 'levels': {a: KCH.level(self.kc, a) for a in sorted(KCH.abilities(self.kc))}},
            'techs': sorted(self.techs), 'unique_dig_stack': int(self.unique_dig_stack), 'ao': bool(getattr(self, 'ao', False)),
            'helper_contract': {'kc': KCH.SOURCE + ' (helper, not army)', 'casts': 'KC spells/mana/cooldowns not modelled (no kc cast action)',
                                'R037': 'researched flag only: no script reader; w3a areq none (w3u/w3t requirement unchecked)',
                                'unique_dig_stack': 'Jv via DAo kind 1 (A0BV/CPo:3); Uyo unique-dig consumer not modelled'},
            'paewang_contract': {'vv': 'gPo :5801-:5877', 'Ev': 'dco :49320 only writer (+1 per counted policy fusion; compat auto-fuse not counted)',
                                 'modelled': 'Ev caps on choice, KING recipe block (vxo), h0C8 in army (A0II lv2 for 계엄령), 로얄로더 A0IW/A0VQ presence',
                                 'not_modelled': 'h0C8/A0II/A0IW/A0VQ ability effects, yW/OcF hD registration, 바운티헌터 p0o kill roll (h075, Zp), 콰트로/트리플 quests, ALo random'},
            'rare_reroll_charges': int(self.rare_reroll_charges),
            'autonomy': self._autonomy(),
            'navigation_catalog': NAV.coverage(),
            'navigation': self.navigation,
            'units': [{'id': a.uid, 'raw': a.raw, 'ability_levels': dict(a.ability_levels or {}), 'abilities': sorted(a.abilities), 'position': {k: v for k, v in self.world.position(a.uid).items() if k != 'path'}, 'speed': self._speed(a.raw)} for a in self.army],
            'spatial': getattr(self, 'spatial', None), 'ct': self.ct_state(), 'la': self.la_state(),
        }
        if self.step_mode == 'event':
            obs.update(self._event_obs())
        return obs

    def _autonomy(self):
        auto = self.profile == 'autonomous'
        return {'profile': self.profile, 'auto_open_wisps': self.config.wisp_track == 'auto-open', 'auto_plan': False,
                'teacher_deferral': 'not_measured_by_env', 'automatic_strategy_spend': bool(self.auto_research or self.auto_shop),
                'env_chooses_select_wisp_unit': not auto,
                'native_game_automation': ['unit auto-attack in combat', 'income/round rewards']}

    def _event_obs(self):
        rc = self._rc
        if rc is None:
            return {'step_mode': 'event', 'phase': 'build', 'combat_time': 0.0, 'combat_length': 0.0,
                    'next_event': None, 'combat_supported_actions': list(COMBAT_SUPPORTED)}
        now = min(rc.requested, rc.length)
        nxt = min(now + ep.DECISION_INTERVAL, rc.length)
        return {'step_mode': 'event', 'phase': 'combat', 'combat_time': now, 'combat_length': rc.length,
                'next_event': {'kind': 'round_end' if nxt >= rc.length else 'decision_interval', 't': nxt},
                'combat_supported_actions': list(COMBAT_SUPPORTED)}

    def mask(self):
        if getattr(self, 'invalid', None):
            raise QS.InvalidSimulation('env instance invalid: ' + self.invalid)
        mask = self._mask_impl()
        if getattr(self, 'cast_clock', False):
            self._clock_mask(mask)
        return mask

    # ---- step38 game clock -------------------------------------------------------------------------------------
    def game_now(self):
        if getattr(self, '_clock_now', None) is not None:
            return self._clock_now  # inside a combat tick (both step modes)
        rc = getattr(self, '_rc', None)
        return self.game_t0 + (min(rc.t, rc.length) if rc is not None else 0.0)

    def _clock_mask(self, mask):
        """An ability on cooldown (acdn, started at SPELL_EFFECT) is not castable; 'wait' advances to the next clock event."""
        now = self.game_now()
        for key, val in list(mask.items()):
            if val != 'allowed' or not isinstance(key, str):
                continue
            spec = GC.cast_spec(key, self)
            if spec is None:
                continue
            if self.cooldowns.get((spec[1], spec[0]), 0.0) > now + 1e-9:
                mask[key] = 'cooldown'
            elif any(p['action'] == key for p in self.pending_casts):
                mask[key] = 'casting'  # step38 decision: re-issuing the identical pending cast only restarts it (no new effect)
        rc = getattr(self, '_rc', None)
        nxt = self._next_clock_event()
        mask['wait'] = ('allowed' if (rc is not None and not self.terminated and nxt is not None
                                      and nxt - self.game_t0 < min(rc.requested + ep.DECISION_INTERVAL, rc.length))
                        else 'unavailable')

    def _next_clock_event(self):
        now = self.game_now()
        ts = [p['land'] for p in self.pending_casts if p['land'] > now + 1e-9]
        ts += [t for t in self.cooldowns.values() if t > now + 1e-9]
        return min(ts) if ts else None

    def _cancel_casts(self, key):
        kept = [p for p in self.pending_casts if p['key'] != key]
        for p in self.pending_casts:
            if p['key'] == key:
                self.cast_log.append(('cancelled', round(self.game_now(), 3), p['action']))
        self.pending_casts = kept

    def _order_cast(self, action, spec):
        """The cast order is given now; the Kdt(12) handler body runs at SPELL_EFFECT = now + acas + caster ucpt."""
        ability, key, uid, level = spec
        acas, acdn, _src = GC.cast_delay(spec, self)  # acas here is the whole order->effect delay
        self._cancel_casts(key)  # a new order to the same caster replaces its pending cast
        now = self.game_now()
        if acas <= 0.0:
            out = self._step_impl(action)
            if out[3].get('accepted'):
                self.cooldowns[(key, ability)] = now + acdn
                self.cast_log.append(('effect', round(now, 3), action))
            return out
        self.pending_casts.append({'land': now + acas, 'action': action, 'key': key, 'ability': ability, 'acdn': acdn, 'uid': uid})
        self.cast_log.append(('ordered', round(now, 3), action))
        rc = getattr(self, '_rc', None)
        if rc is not None and uid is not None:
            for a in rc.army:
                if a.uid == uid:
                    a.ready = max(a.ready, now + acas - self.game_t0)  # a casting unit does not attack
        return self.observe(), 0, self.terminated, {'accepted': True, 'action': action, 'effective_action': action,
                                                     'ledger': [], 'control_mode': self.control_mode,
                                                     'casting': True, 'lands_at': now + acas}

    def _cast_tick(self, rc, t):
        """RoundCombat hook: land every pending cast whose SPELL_EFFECT time has been reached at tick time t."""
        if not self.pending_casts:
            return
        now = self.game_t0 + t
        self._clock_now = now
        try:
            self._land_due(rc, now)
        finally:
            self._clock_now = None

    def _land_due(self, rc, now):
        for p in self.pending_casts:
            if p['uid'] is not None:
                for a in rc.army:
                    if a.uid == p['uid']:
                        a.ready = max(a.ready, p['land'] - self.game_t0)
        due = sorted((p for p in self.pending_casts if p['land'] <= now + 1e-9), key=lambda p: p['land'])
        if not due:
            return
        self.pending_casts = [p for p in self.pending_casts if p not in due]
        saved_ledger = list(self._step_ledger)
        for p in due:
            self._landing = True; self._voluntary_bypass = True
            try:
                ok = self._executable(p['action']) and self._step_impl(p['action'])[3].get('accepted')
            finally:
                self._landing = False; self._voluntary_bypass = False
            if ok:
                self.cooldowns[(p['key'], p['ability'])] = p['land'] + p['acdn']
                self.cast_log.append(('effect', round(p['land'], 3), p['action']))
            else:
                self.cast_log.append(('fizzled', round(p['land'], 3), p['action']))  # caster gone / no longer castable
            saved_ledger.extend(self._step_ledger)
        self._step_ledger = saved_ledger

    def _mask_impl(self):
        self._ensure_ids()
        story = legal_action_mask(
            story_track=self.config.story_track,
            has_lane_targets=bool(self.line),
        )
        terminated = self.terminated
        gold = self.res['gold']
        wood = self.res['wood']
        mask = {
            'noop': 'unavailable' if terminated else 'allowed',
            'advance': 'unavailable' if terminated else 'allowed',
            'buy_supply': 'allowed' if (not terminated and self.stock > 0 and gold >= ep.SUPPLY_COST) else 'unavailable',
            'gamble': 'allowed' if (not terminated and 'h06B' not in getattr(self, 'locked_shops', ()) and gold >= ep.GAMBLE_GOLD and wood >= ep.GAMBLE_WOOD) else 'unavailable',
            'gamble_h06B': 'allowed' if (not terminated and 'h06B' not in getattr(self, 'locked_shops', ()) and gold >= ep.GAMBLE_GOLD and wood >= ep.GAMBLE_WOOD) else 'unavailable',
            'gamble_h06C': 'allowed' if (not terminated and 'h06C' not in getattr(self, 'locked_shops', ()) and gold >= ep.MID_GOLD and wood >= ep.MID_WOOD) else 'unavailable',
            # 이세계 gambling (wnF :75119-:75157), reached by buying H0AW: `Kdt(13,$48304157,sxt)` :83228.
            # The mode gate is the item's requirement, not a dx test inside wnF: w3u H0AW has ureq='R00P', and
            # R00P is researched ONLY in the rp[2] block at :5176-:5179. So with the mode off the item cannot be
            # learned at all, hence 'unavailable'. Costs H0AW ugol 3500 ulum 5 and one unit of stock Hx[p].
            # The roll itself is `:75137 if Mto(1,$64)>KnF then` with KnF=15 (:75128).
            'isekai_gamble': 'allowed' if (not terminated and getattr(self, 'isekai', False) and self.h0aw_tickets > 0
                                          and gold >= ep.H0AW_GOLD and wood >= ep.H0AW_WOOD) else 'unavailable',
            'gamble_h06D': 'allowed' if (not terminated and 'h06D' not in getattr(self, 'locked_shops', ()) and gold >= ep.HIGHU_GOLD and wood >= ep.HIGHU_WOOD) else 'unavailable',
            'gamble_h069': 'allowed' if (not terminated and gold >= ep.ABSALOM_GOLD and wood >= ep.ABSALOM_WOOD) else 'unavailable',
            'fuse': 'allowed' if (not terminated and self.control_mode == 'legacy' and self._can_fuse()) else 'unavailable',
            'select_wisp': 'allowed' if (not terminated and self.select_wisps > 0) else 'unavailable',
            'sell_ship': 'allowed' if (not terminated and any(a.raw == ep.SHIP for a in self.army)) else 'unavailable',
            'recycle': 'allowed' if (not terminated and any(a.raw in ep.UV for a in self.army)) else 'unavailable',
            'buy_wood': 'allowed' if (not terminated and self.graduated and self.wood_stock and gold >= ep.WOOD_BUY_COST) else 'unavailable',
            'buy_rare': 'allowed' if (not terminated and self.graduated and gold >= ep.RARE_COST) else 'unavailable',
            'buy_h0az': 'allowed' if (not terminated and not self.graduated and self.high and gold >= ep.HIGH_COST) else 'unavailable',
            # step36: in the autonomous profile buy_h0aw is the SAME map input as isekai_gamble (one handler wnF :75119 on
            # one sold item H0AW, Kdt(13,$48304157,sxt) :83228), so it carries the same w3u ureq R00P gate and body.
            'buy_h0aw': 'allowed' if (not terminated and self.h0aw_tickets > 0 and gold >= ep.H0AW_GOLD and self.res['wood'] >= ep.H0AW_WOOD
                                      and (self.profile != 'autonomous' or getattr(self, 'isekai', False))) else 'unavailable',
            'search': 'allowed' if (not terminated and self.search_unlocked
                                    and (self.r >= self.search_ready_round or self.search_bonus > 0)) else 'unavailable',
            'dig': 'allowed' if (not terminated and self.dig_stack > 0) else 'unavailable',
            'buy_h06f': 'allowed' if (not terminated and not self.graduated and self.cheap and gold >= ep.CHEAP_COST) else 'unavailable',
            'buy_h0al': 'allowed' if (not terminated and self.graduated and self.h0al_stock > 0 and gold >= shop_h062.H0AL_COST) else 'unavailable',
            'buy_h0ax': 'allowed' if (not terminated and not self.graduated and self.h0ax_stock > 0 and gold >= shop_h062.H0AX_COST) else 'unavailable',
            'portal_story_entry': story['portal_story_entry'],
            'portal_story_return': story['portal_story_return'],
            'story_attack': story['story_attack'],
            'attack_in_range_lane': 'folded_into_advance',
            'available_fuses': [] if terminated else self._available_fuses(),
            'available_research': [] if terminated else self._available_research(),
        }
        active = sum(1 for state in self.quests.values() if state == 'active')
        for code in ep.QUEST_SPECS:
            mask[f'quest:{code}'] = ('allowed' if (not terminated and code not in self.quests
                                                 and active < ep.QUEST_SLOTS) else 'unavailable')
        air = ep.has_air_unit(self.army)
        hidden_on = self.config.hidden_track in ('legacy-full-army-absence', 'cited-air')
        for hid, spec in ep.HIDDEN_TARGETS.items():
            deadline = spec[4]
            needs = ep.HIDDEN_REQUIRES.get(hid, ())
            ready = all(n in self.hidden_done for n in needs)
            mask[f'hidden:{hid}'] = ('allowed' if (hidden_on and not terminated and air and ready and hid not in self.hidden_done
                                                  and self.hidden_hp.get(hid, 0) > 0
                                                  and (deadline is None or self.r < deadline)) else 'unavailable')
        held = self.config.wisp_track == 'held'
        # The four sell casts (:83544-:83547) are casts on GetTriggerUnit(), so they are per-unit in every
        # profile: sell:<rarity>:<uid> mirrors recycle:<uid>. The rarity is the sell ability the unit carries
        # (ep.sell_tag), never a separate table the script does not have. Which copy to sell is a policy
        # question (heuristic_teacher.sell_surplus); the mask only reports what the map allows.
        if not terminated:
            for a in self.army:
                tag = ep.sell_tag(a.raw)
                if tag in ep.SELL_RARITIES:
                    mask[f'sell:{tag}:{a.uid}'] = 'allowed'
        if self.profile == 'autonomous':
            # e018 select wisp: the player picks one of uv[1..9]; the env never chooses (choose_common is compat-only)
            mask['select_wisp'] = 'unavailable'
            for raw in ep.UV:
                mask[f'select_wisp:{raw}'] = 'allowed' if (not terminated and self.select_wisps > 0) else 'unavailable'
            # G5o (:13251) acts on the casting unit (GetTriggerUnit) of A09G (Kdt(12) :83543): the player picks the unit.
            mask['recycle'] = 'unavailable'
            for a in self.army:
                if US.has_ability(a, 'A09G'):
                    mask[f'recycle:{a.uid}'] = 'allowed' if not terminated else 'unavailable'
            # The four other sell casts (:83544-:83547) also act on GetTriggerUnit(), so they are per-unit too.
            # sell:<rarity>:<uid> mirrors recycle:<uid>; the rarity comes from the sell ability the unit
            # carries (ep.sell_tag), never from a separate table the script does not have.
            # quests are dealt randomly at start (t5t :4906/x5t :4898) with one slot reroll before r10 (B1t :6636);
            # an accept-any 'quest:<code>' is not a map action -> fail-closed (assignment not modelled).
            for code in ep.QUEST_SPECS:
                mask[f'quest:{code}'] = 'unavailable'
            # B1t :6636 (sync QUST_INDX, payload slot 0..2): Dk<10, once per player, slot not completed
            if self.quest_state is not None:
                for s in range(3):
                    mask[f'quest_swap:{s}'] = 'allowed' if (not terminated and self.quest_state.can_swap(s, self.r)) else 'unavailable'
        # HPo (NAVI_1IDX): Dk<20 rejected, DW one-time -> UPo(3) 특성공학. Other 항법 choices are not modelled.
        navi_open = not terminated and self.navigation is None and self.wildcards == 0 and self.r >= ep.HANGBEOP_ROUND
        mask['navi:UPo:1'] = 'allowed' if navi_open else 'unavailable'
        mask['navi:UPo:2'] = 'allowed' if navi_open else 'unavailable'
        mask['navi:UPo:3'] = 'allowed' if navi_open else 'unavailable'
        mask['navi:PPo:1'] = 'allowed' if navi_open else 'unavailable'  # oLo :62816 -> PPo(1)
        mask['navi:PPo:2'] = 'allowed' if navi_open else 'unavailable'
        mask['navi:PPo:3'] = 'allowed' if navi_open else 'unavailable'  # PPo JPo==3 :5615
        for i in (1, 2, 3):  # ILo :15968 -> CPo: only Dk<20 / DW gates
            mask[f'navi:CPo:{i}'] = 'allowed' if navi_open else 'unavailable'
        for i, cap in ((1, 1), (2, 2), (3, 2)):  # qPo :65569 -> gPo: rejected if Ev>=cap (:5807/:5825/:5843)
            mask[f'navi:gPo:{i}'] = 'allowed' if (navi_open and self.top_tier < cap) else 'unavailable'
        mask['navi:random'] = 'allowed' if navi_open else 'unavailable'  # ALo :5878 (NAVI_5IDX)
        for ab, (cost, _n) in EXCHANGE.items():  # h0BU spells (Kdt(12) :83323-:83329)
            ok = not terminated and self.kompu is not None and self.kompu >= cost and ab not in self.exchange_used
            if ab == 'A0MA' and not getattr(self, 'isekai', False):
                ok = False  # PPo :5625 disables A0MA unless dx :5637
            mask[f'exchange:{ab}'] = 'allowed' if ok else 'unavailable'
        # warehouse A07Y/A0TJ (WNF :32072 / jNF :55750) + Pho Ao toggle :24516
        if not terminated:
            for a in self.army:
                if a.raw not in ep.UV:
                    continue
                abs_ = set(a.abilities or ())
                can_store = 'A07Y' in abs_ and 'A0TJ' not in abs_
                can_take = 'A0TJ' in abs_
                mask[f'warehouse:store:{a.uid}'] = 'allowed' if can_store else 'unavailable'
                mask[f'warehouse:take:{a.uid}'] = 'allowed' if can_take else 'unavailable'
            mask['warehouse:ao_toggle'] = 'allowed'
        else:
            mask['warehouse:ao_toggle'] = 'unavailable'
        # berry_shop TDo skins :28427 (ids 20-26) / titles aDo :35332 (kind 1 = the berry-priced rows 39/40/42)
        if not terminated:
            raws = {a.raw for a in self.army} or {list(ep.UV)[0]}
            for raw in raws:
                for sid, spec in ep.BERRY_SKINS.items():
                    key = f'berry_shop:skin:{raw}:{sid}'
                    ok = self.berries >= spec['cost'] and (raw, sid) not in self.berry_unlocks
                    mask[key] = 'allowed' if ok else 'unavailable'
            from ordr import berry as BR
            for tid in BR.BERRY_TITLE_IDS:
                if BR.claim_title(tid, berries=self.berries)['allowed']:
                    mask[f'berry_shop:title:{tid}'] = 'allowed'
        # A0YE 희귀 리롤 (SPELL_EFFECT -> gdt :53121 -> Kdt(12,A0YE) -> lCF :58516): own unit carrying A0YE, Cv>0,
        # lumber>=2 unless pv==2. No phase gate in lCF (Step40: mid-combat via mask-allowed:*).
        if not terminated and self.rare_reroll_charges > 0 and (self.pv == 2 or wood >= 2):
            for a in self.army:
                if 'A0YE' in a.abilities:
                    mask[f'reroll:{a.uid}'] = 'allowed'
        if not terminated and self.wildcard_charges > 0:
            # RcF: own unit with A0BA or h01C/h015, plus the Player(7) board (USF, every mode)
            for a in self.army:
                if ep.is_special(a.raw):
                    mask[f'wildcard:{a.uid}'] = 'allowed'
            for raw in WB.BOARD:
                mask[f'wildcard_board:{raw}'] = 'allowed'
        if getattr(self, 'spatial', None) and not terminated:
            self._spatial_mask(mask)
        # Pqt (A0VD): >=2 e0IX and lumber>=1
        mask['trait_engineering'] = 'allowed' if (not terminated and self.navigation == '특성공학' and self.held_wisps >= 2 and wood >= 1) else 'unavailable'
        mask['open_wisp'] = 'allowed' if (not terminated and held and self.held_wisps > 0) else 'unavailable'
        if self.profile == 'autonomous':  # step37: held e017/e019 opened by the player (BjF :7150 / ikF :55269)
            mask['open_e017'] = 'allowed' if (not terminated and getattr(self, 'held_e017', 0) > 0) else 'unavailable'
            mask['open_e019'] = 'allowed' if (not terminated and getattr(self, 'held_e019', 0) > 0) else 'unavailable'
            mask['open_e016'] = 'allowed' if (not terminated and getattr(self, 'held_e016', 0) > 0) else 'unavailable'
            for rect in self.E01A_RECTS:  # step38: walk the e01A into mc / Gc / rc (ScF :83770-:83772)
                mask['open_e01A:' + rect] = 'allowed' if (not terminated and getattr(self, 'held_e01A', 0) > 0) else 'unavailable'
        mask['open_evolution'] = 'allowed' if (not terminated and self.evolution_wisps > 0) else 'unavailable'
        if not terminated:
            pts = getattr(self, 'traits', 0)
            for a in self.army:
                for spell in US.spells_for_track(self.config.trait_effect_track):
                    if US.can_use(a, spell, pts, self.config.trait_effect_track):
                        mask[f'trait:{spell}@{a.uid}'] = 'allowed'
                if self.profile == 'autonomous':  # step38 item 3: Nv-setting traits A186 (WxF) / A0DE (nmo)
                    from ordr import item_flags as IF
                    for spell in IF.NV_TRAITS:
                        if IF.nv_trait_usable(self, a, spell, pts):
                            mask[f'trait:{spell}@{a.uid}'] = 'allowed'
        if self._rc is not None:
            # No mid-round phase ban: the map has none. G5o :13251, V5o :31016, A9F :5312, s9F :69309 (the four
            # sell casts) and every shop handler open straight into GetTriggerPlayer/GetTriggerUnit and act at
            # once; none reads Dk, lk or a combat flag. RoundCombat binds `self.army = ctx.army`, `self.line =
            # ctx.line` and `self.res = ctx.res` as REFERENCES (episode.py:1898-1902 documents them as shared and
            # updated live), so a unit bought, a recipe fused or a wisp opened mid-round is visible to the very
            # next tick of the fight in progress. The mask therefore keeps reporting what each handler allows.
            pass
        return mask

    def _can_fuse(self):
        self._sync_levels()
        have = {}
        for attacker in self.army:
            have[attacker.raw] = have.get(attacker.raw, 0) + 1
        for key, count in (self.reserved or {}).items():
            have[key] = have.get(key, 0) - count
        for _ab, un, gold_cost, wood_cost, out in ep.recipes():
            if self.res['gold'] < gold_cost or self.res['wood'] < ep.wood_cost(_ab, wood_cost, self.res):
                continue  # IFCT lumber incl. Lv[p] inflation: cxo :38615
            if ep.charges(self.res) < ep.charge_cost(_ab):
                continue  # Cxo :8803: 변화가능 횟수 Kp[p] >= wj
            if any(have.get(key, 0) < n for key, n in un.items()):
                continue
            plan_lv = ep.prospective_levels(self.have_r00h) if ep.PLAN else None
            gain = sum(ep.unit_dps(result, plan_lv) * n for result, n in out) - sum(ep.unit_dps(key, plan_lv) * n for key, n in un.items())
            if gain > 0:
                return True
        return False

    def _available_fuses(self):
        have = {}
        for attacker in self.army:
            have[attacker.raw] = have.get(attacker.raw, 0) + 1
        reserved = {} if self.control_mode == 'policy' else (self.reserved or {})
        for key, count in reserved.items():
            have[key] = have.get(key, 0) - count
        found = []
        for ab, un, gold_cost, wood_cost, _out in ep.recipes():
            if self.res['gold'] < gold_cost or self.res['wood'] < ep.wood_cost(ab, wood_cost, self.res):
                continue  # IFCT lumber incl. Lv[p] inflation: cxo :38615
            if ep.charges(self.res) < ep.charge_cost(ab):
                continue  # Cxo :8803 (CHCT); oNo :62878 spends the charge
            if any(have.get(key, 0) < n for key, n in un.items()):
                continue
            if ab in FC.KING_RECIPES and FC.king_blocked(self.vv, self.top_tier):
                continue  # vxo :74416 KING check
            found.append(ab)
        if self.control_mode == 'policy':
            found += [ab for ab in self._available_gated(have)]
        return sorted(found)

    def _gated_ok(self, ab, have):
        """Step35/38 SKPT/RMAX/ITEM recipes (ep.gated_recipes): yxo :78728 FOOD_USED, Txo :29168 round, rxo :69224
        vN item flag (autonomous only); Teo :28756 Nv gate for ET02; plus gold/lumber/unit/KING checks."""
        from ordr import item_flags as IF
        _ab, un, gold_cost, wood_cost, _out, skpt, rmax, items = ep.gated_recipes()[ab]
        if self.res['gold'] < gold_cost or self.res['wood'] < ep.wood_cost(ab, wood_cost, self.res):
            return False
        if ep.charges(self.res) < ep.charge_cost(ab):
            return False
        if any(have.get(key, 0) < n for key, n in un.items()):
            return False
        if skpt and int(getattr(self, 'traits', 0)) < skpt:
            return False
        if rmax is not None and self.r > rmax:
            return False
        if ab in FC.KING_RECIPES and FC.king_blocked(self.vv, self.top_tier):
            return False
        if items and (self.profile != 'autonomous' or not IF.check(self, items)):
            return False  # rxo :69229-:69235; compat profile leaves ITEM ungated/unavailable
        if ab in IF.NV_GATED_RECIPES and int(getattr(self, 'nv', 0)) == 0:
            return False  # Teo :28756
        return True

    def _available_gated(self, have):
        return [ab for ab in ep.gated_recipes() if self._gated_ok(ab, have)]

    def _available_research(self):
        found = []
        have_r00h = self._rc.have_r00h if self._rc is not None else self.have_r00h  # boss R00H may land mid-combat
        for uid in ep.RESEARCHABLE:
            level = self.levels.get(uid, 0)
            if not UP.can_research(uid, level, have_r00h):
                continue
            gold_cost, wood_cost = UP.next_cost(uid, level)
            if self.res['gold'] < gold_cost or self.res['wood'] < wood_cost:
                continue
            found.append(uid)
        return list(found)

    def _record(self, kind, source, gold_delta, wood_delta):
        if gold_delta == 0 and wood_delta == 0:
            return
        entry = {'kind': kind, 'source': source, 'gold_delta': gold_delta, 'wood_delta': wood_delta}
        self.ledger.append(entry)
        self._step_ledger.append(entry)

    def _gamble_spec(self, action):
        return {
            'gamble': ('h06B', ep.GAMBLE_GOLD, ep.GAMBLE_WOOD, ep.gamble_pick),
            'gamble_h06B': ('h06B', ep.GAMBLE_GOLD, ep.GAMBLE_WOOD, ep.gamble_pick),
            'gamble_h06C': ('h06C', ep.MID_GOLD, ep.MID_WOOD, ep.mid_gamble),
            'gamble_h06D': ('h06D', ep.HIGHU_GOLD, ep.HIGHU_WOOD, lambda rng: self._h06d_pick(rng)),  # YnF reads pv[GnF]
            'gamble_h069': ('h069', ep.ABSALOM_GOLD, ep.ABSALOM_WOOD, ep.absalom_gamble),
        }[action]

    def _executable(self, action):
        if not isinstance(action, str) or self.terminated:
            return False
        if action.startswith('fuse:') and action != 'fuse:':
            return action.split(':', 1)[1] in self.mask()['available_fuses']
        if action.startswith('research:'):
            return action.split(':', 1)[1] in self.mask()['available_research']
        return self.mask().get(action) == 'allowed'

    def step(self, action):
        if getattr(self, 'invalid', None) is not False and getattr(self, 'invalid', None) is not None:
            raise QS.InvalidSimulation('env instance invalid: ' + self.invalid)
        if not hasattr(self, 'yto_state'):
            raise QS.InvalidSimulation('env instance invalid: reset did not complete')
        try:
            eff = action if isinstance(action, str) else str(action)
            spec = None
            if getattr(self, 'cast_clock', False) and not self._landing:
                if eff.startswith(('move:', 'stop:')) and self.mask().get(eff) == 'allowed':
                    self._cancel_casts(int(eff.split(':')[1]))  # Casting Events Guide: a stop/move order cancels the cast
                spec = GC.cast_spec(eff, self)
            if spec is not None and self.mask().get(eff) == 'allowed':
                out = self._order_cast(eff, spec)
            else:
                out = self._step_impl(action)
            if self.profile == 'autonomous':
                self._stamp_commons()
            return out
        except QS.InvalidSimulation as ex:
            self.invalid = str(ex)  # dead instance: partial effects of this action may remain; nothing is a result
            raise

    # Oj[0]=Mh (:58193) = Rect(-4032.,3776.,-3488.,4032.) (:81193): BjF's creation point for player 0.
    OJ0_XY = (-3760.0, 3904.0)

    def _open_e017(self):
        """BjF :7150-:7166: ShowUnit+KillUnit the e017, PlaceRandomUnit(KE) at GetRectCenter(Oj[p]) (:7152/:7162), holdposition."""
        new = ep.make_attacker(self.rng.choice(ep.pool('KE')))
        new._spawn = (self.OJ0_XY, 'BjF :7162 PlaceRandomUnit at GetRectCenter(Oj[0]=Mh :58193/:81193)', 'holdposition')
        self.army.append(new)

    def _open_e019(self):
        """ikF :55269-:55295: Mto(1,$64)<=99 -> PlaceRandomUnit(HE) + A0YE (:55285-:55287), else PlaceRandomUnit(VE)."""
        if self._mto(1, 100) <= 99:
            new = ep.make_attacker(self.rng.choice(ep.pool('HE'))); new.abilities = frozenset({'A0YE'})
        else:
            new = ep.make_attacker(self.rng.choice(ep.pool('VE')))
        new._spawn = (self._start_xy(), 'ikF :55286/:55289 ' + WORLD.START_SOURCE, 'holdposition')
        self.army.append(new)

    def _open_e016(self):
        """dxF :49768-:49789: ShowUnit+KillUnit the e016, PlaceRandomUnit(oS) at the start location (:49784), holdposition."""
        new = ep.make_attacker(self.rng.choice(ep.pool('oS')))
        new._spawn = (self._start_xy(), 'dxF :49784 ' + WORLD.START_SOURCE, 'holdposition')
        self.army.append(new)

    # e01A handlers: ScF(mc,xAt=rOF) :83770, ScF(Gc,NAt=YOF) :83771, ScF(rc,WAt=yOF) :83772 (codes :80735-:80737)
    E01A_RECTS = {'mc': ('rOF :68475-:68496', ('h0BR',)), 'Gc': ('YOF :33570-:33591', ('h04S',)),
                  'rc': ('yOF :78137-:78161', ('h05X', 'h060'))}

    def _open_e01A(self, rect):
        """type guard $65303141 (:33578/:68483/:78145), ShowUnit+KillUnit, CreateUnit at the start location, holdposition."""
        fn, raws = self.E01A_RECTS[rect]
        for raw in raws:
            new = ep.make_attacker(raw)
            new._spawn = (self._start_xy(), fn + ' CreateUnit at ' + WORLD.START_SOURCE, 'holdposition')
            self.army.append(new)

    def _story_live(self):
        """(stage index, boss hp fraction) of the Oc story unit; (0, 0.0) when the story is not simulated."""
        if not getattr(self, 'story_enabled', False):
            return 0, 0.0
        live = self._rc if getattr(self, '_rc', None) is not None else self
        k = int(getattr(live, 'story_k', 0))
        if k >= len(ep.STORY):
            return k, 0.0
        hp = getattr(live, 'story_hp', None)
        if hp is None:
            return k, 1.0
        return k, max(0.0, float(hp) / ep.story_stats(k, self.difficulty)[0])

    def _stamp_commons(self):
        """Warehouse abilities on commons (step37). Every map site that creates a common (undead-class uv unit) adds
        A0TJ when Ao[p] else A07Y: CKt :8153-:8157 and the other e018 handlers (:14485, :50265, :52829, :53609, :60560,
        :69827, :70900, :74740), OCF :22453 (supply uv branch), Zyt :35014 (wisp, not h060), dnF :49550 (h06B uv branch),
        Xet :33256/:33266, the 버기 split :36080, and :63232 (alchemy, A07Y). Ao[p] is only flipped by Pho :24516 (a unit
        walking into the MW switch rect) and starts false, so with no toggle every common carries A07Y. A07Y (WNF :32072)
        and A0TJ (jNF :55750) move a common into / out of the warehouse (`warehouse:store` / `warehouse:take`).
        Stamped once per unit after each step. Units with A0TJ are skipped in lane combat (holdposition in warehouse)."""
        tag = 'A0TJ' if getattr(self, 'ao', False) else 'A07Y'
        for a in self.army:
            if a.raw in ep.UV and not (a.abilities and ({'A07Y', 'A0TJ'} & set(a.abilities))):
                a.abilities = frozenset(set(a.abilities or ()) | {tag})

    def _step_impl(self, action):
        self._step_ledger = []
        effective = action if isinstance(action, str) else str(action)
        if self.step_mode == 'event' and (self._rc is not None or effective == 'advance') and not getattr(self, '_voluntary_bypass', False):
            return self._event_step(action, effective)
        if not self._executable(effective):
            return self.observe(), 0, self.terminated, {
                'accepted': False,
                'action': action,
                'effective_action': effective,
                'ledger': [],
                'control_mode': self.control_mode,
            }
        was_terminal = self.terminated
        gold0, wood0 = self.res['gold'], self.res['wood']
        if effective == 'noop':
            pass
        elif effective == 'buy_supply':
            self._buy_supply()
            self._record('voluntary', 'buy_supply', self.res['gold'] - gold0, self.res['wood'] - wood0)
        elif effective in ('gamble', 'gamble_h06B', 'gamble_h06C', 'gamble_h06D', 'gamble_h069'):
            self._named_gamble(effective)
            self._record('voluntary', effective, self.res['gold'] - gold0, self.res['wood'] - wood0)
        elif effective == 'isekai_gamble':
            self._isekai_gamble()
            self._record('voluntary', effective, self.res['gold'] - gold0, self.res['wood'] - wood0)
        elif effective == 'fuse':
            self._fuse()
            self._record('voluntary', 'fuse', self.res['gold'] - gold0, self.res['wood'] - wood0)
        elif effective.startswith('fuse:'):
            self._fuse_recipe(effective.split(':', 1)[1])
            self._record('voluntary', effective, self.res['gold'] - gold0, self.res['wood'] - wood0)
        elif effective.startswith('research:'):
            self._research(effective.split(':', 1)[1])
            self._record('voluntary', effective, self.res['gold'] - gold0, self.res['wood'] - wood0)
        elif effective == 'select_wisp':
            self._select_wisp()
        elif effective == 'sell_ship':
            self._sell_ship()
            self._record('voluntary', 'sell_ship', self.res['gold'] - gold0, self.res['wood'] - wood0)
        elif effective.startswith('recycle:'):
            uid = int(effective.split(':', 1)[1])
            self._recycle(next(a for a in self.army if a.uid == uid))
            self._record('voluntary', 'recycle', self.res['gold'] - gold0, self.res['wood'] - wood0)
        elif effective == 'recycle':
            self._recycle()
            self._record('voluntary', 'recycle', self.res['gold'] - gold0, self.res['wood'] - wood0)
        elif effective.startswith('sell:'):
            _tag, _uid = effective.split(':', 2)[1], int(effective.split(':', 2)[2])
            wood_before = self.res['wood']
            self._sell(_tag, next(a for a in self.army if a.uid == _uid))
            self._record('voluntary', 'sell:' + _tag, 0, self.res['wood'] - wood_before)
        elif effective == 'buy_wood':
            self._buy_wood()
            self._record('voluntary', 'buy_wood', self.res['gold'] - gold0, self.res['wood'] - wood0)
        elif effective == 'buy_rare':
            self._buy_rare()
            self._record('voluntary', 'buy_rare', self.res['gold'] - gold0, self.res['wood'] - wood0)
        elif effective == 'buy_h0az':
            self._buy_h0az()
            self._record('voluntary', 'buy_h0az', self.res['gold'] - gold0, self.res['wood'] - wood0)
        elif effective == 'buy_h06f':
            self._buy_h06f()
            self._record('voluntary', 'buy_h06f', self.res['gold'] - gold0, self.res['wood'] - wood0)
        elif effective == 'buy_h0al':
            self.h0al_stock -= 1
            self.res['gold'] -= shop_h062.H0AL_COST
            self.traits += 1  # VMt: FOOD_USED +1 (trait point); trait spending actions are not modeled yet
            self._record('voluntary', 'buy_h0al', self.res['gold'] - gold0, self.res['wood'] - wood0)
        elif effective == 'buy_h0ax':
            self._buy_h0ax()
            self._record('voluntary', 'buy_h0ax', self.res['gold'] - gold0, self.res['wood'] - wood0)
        elif effective == 'buy_h0aw':
            if self.profile == 'autonomous':
                self._isekai_gamble()  # step36: wnF :75119-:75157 exactly (shared OI, pv==1 casino, pv==2 Bx hedge)
            else:
                self._buy_h0aw()  # compat legacy body, kept so the 20 fixtures do not move
            self._record('voluntary', 'buy_h0aw', self.res['gold'] - gold0, self.res['wood'] - wood0)
        elif effective == 'advance':
            self._advance()
        elif effective == 'search':
            self._search()
        elif effective == 'open_e017':
            self.held_e017 -= 1
            self._open_e017()
        elif effective == 'open_e019':
            self.held_e019 -= 1
            self._open_e019()
        elif effective == 'open_e016':
            self.held_e016 -= 1
            self._open_e016()
        elif effective.startswith('open_e01A:') and effective.split(':', 1)[1] in self.E01A_RECTS:
            self.held_e01A -= 1
            self._open_e01A(effective.split(':', 1)[1])
        elif effective == 'dig':
            self._dig()
        elif effective.startswith('trait:'):
            self._use_trait(effective)
        elif effective == 'navi:random':
            # ALo :5878-:5916 on the shared map OI (Mto :4111). DW/lW semantics: DW spent before dispatch.
            action, _draws = NAV.alo_roll(self._mto, int(getattr(self, 'top_tier', 0) or 0))
            return self._step_impl(action)  # reuse the direct handler; navigation/DW set there
        elif effective == 'navi:UPo:1':
            self.navigation = '일석이조'  # UPo SPo==1: Av=1 (:5691), pPo retro yEt(sum of 9 counters) (:5692 -> :5679)
            self._grant_e0ix(sum(self.fusion_counters.values()))
        elif effective == 'navi:UPo:3':
            self.navigation = '특성공학'  # UPo SPo==3 :5716-:5731
            self.player_disabled_abilities = set(getattr(self, 'player_disabled_abilities', set())) | {'A082'}  # :5721
            # A0VD on wW enables Pqt (trait_engineering); presence is the navigation==특성공학 gate
            self.res['chct'] = ep.charges(self.res) + 1  # Kp+=1 :5723
            self.ww_ability_levels = dict(getattr(self, 'ww_ability_levels', {}) or {})
            self.ww_ability_levels['A0K8'] = ep.charges(self.res) + 1  # :5724 SetUnitAbilityLevel(..., Kp+1)
            self.traits += 1  # FOOD_USED+1 :5725
        elif effective == 'navi:UPo:2':
            self.navigation = '긴급소집'  # UPo SPo==2: A09C level +3 (added at 3)
            self.wildcard_charges += 3
        elif effective == 'navi:PPo:1':
            self.navigation = '카지노'  # PPo JPo==1 (:5576-:5597)
            self.pv = 1
            self.rare_reroll_charges += 1
            self.locked_shops = tuple(self.locked_shops) + tuple(k for k in ('h06B', 'h06C') if k not in self.locked_shops)
            if self.isekai:
                # :5592-:5596 카지노 top-up of the isekai shop stock. Hx[p] is the stock of h0AW @$48304157 in
                # Vs[p]; :5594 `set Hx[hPo]=2*Hx[hPo]+iE[hPo]` (iE = attempts so far), capped by usma 16 at :5595.
                self.h0aw_tickets = min(ep.H0AW_CAP, 2 * self.h0aw_tickets + self.isekai_rolls)
        elif effective == 'navi:PPo:3':
            self.navigation = '환전소'  # PPo JPo==3 (:5615-:5645), dx(이세계) branch off
            self.pv = 3  # :5619; no Cv change (A0YE availability only, :5621)
            self.locked_shops = tuple(self.locked_shops) + (() if 'h06D' in self.locked_shops else ('h06D',))  # :5620
            self.exchange_unit = ('h0BU', 'PPo :5624 CreateUnit at GetUnitX(Vs)+220 (Avul, non-combat; not in army)')
            if self.kompu is None:
                self.kompu = 0  # :5626-:5633 Yp = I009, charges 0, given to h0BU; A0MA disabled :5625
        elif effective.startswith('navi:CPo:'):
            i = int(effective[-1])
            self.navigation = {1: '최대출력', 2: '연금술', 3: '역발상'}[i]
            self.kc = KCH.apply_cpo(self.kc, i)
            if i in (1, 2):
                self.techs.add('R037')  # :5516/:5536
            else:
                new = ep.make_attacker('h05X')  # :5559 CreateUnit at start location, no order issued
                new._spawn = (self._start_xy(), 'CPo :5559 ' + WORLD.START_SOURCE, 'none')
                self.army.append(new)
                self.unique_dig_stack = KCH.dao_unique(self.unique_dig_stack, 1)  # :5561 DAo(p,1,1)
        elif effective.startswith('navi:gPo:'):
            i = int(effective[-1])
            self.navigation = {1: '계엄령', 2: '바운티헌터', 3: '로얄로더'}[i]
            self.vv = i  # :5817/:5835/:5853 (DW set :5813...)
            if i == 3:  # GroupEnumUnitsOfPlayer(lPo) -> gCo :13110 on every own unit passing the ability test
                for a in self.army:
                    if FC.top_tier_abilities(a):
                        a.abilities = frozenset(a.abilities or ()) | frozenset(FC.ROYAL_ABILITIES)
            new = ep.make_attacker('h0C8')  # :5868 CreateUnit at start location, holdposition :5872
            if i == 1:
                new.ability_levels = {'A0II': 2}  # :5870 SetUnitAbilityLevel A0II 2 (effect not modelled)
            new._spawn = (self._start_xy(), 'gPo :5868 ' + WORLD.START_SOURCE, 'holdposition')
            self.army.append(new)
        elif effective.startswith('exchange:'):
            self._exchange(effective.split(':', 1)[1])
        elif effective.startswith('warehouse:'):
            self._warehouse(effective)
        elif effective.startswith('berry_shop:'):
            self._berry_shop(effective)
        elif effective == 'navi:PPo:2':
            self.navigation = '리스크헷지'  # PPo JPo==2 (:5599-:5613)
            self.pv = 2
            self.rare_reroll_charges += 2
        elif effective.startswith('move:') or effective.startswith('stop:'):
            self._spatial_step(effective)
        elif effective.startswith('reroll:'):
            src = next(a for a in self.army if a.uid == int(effective.split(':', 1)[1]))
            cost = 0 if self.pv == 2 else 2
            self.rare_reroll_charges -= 1
            self.res['wood'] -= cost
            self.army.remove(src)  # ShowUnit false + KillUnit; Zdt :34570 has no RF row-9 handler for any
                                   # A0YE carrier type (tests/test_step43_reroll_death.py), so nothing else runs
            new = ep.make_attacker(ep.rare_reroll_pick_mto(self.yto_state, src.raw) if self.profile == 'autonomous'
                                   else ep.rare_reroll_pick(self.rng, src.raw))
            new.abilities = frozenset({'A0YE'})  # :58551; fresh unit, no ability_levels/trait state inherited
            cp = self.world.position(src.uid)  # lCF: CreateUnit at caster TCF/KCF (:58518-:58519)
            new._spawn = ((cp['xy'] if cp['state'] != 'unknown' else None), 'lCF :58550 at caster position (' + cp['source'] + ')', 'holdposition')
            self.army.append(new)
            self._record('voluntary', 'reroll', 0, -cost)
        elif effective.startswith('wildcard:'):
            src = next(a for a in self.army if a.uid == int(effective.split(':', 1)[1]))
            clone = ep.make_attacker(src.raw)  # RcF: CreateUnit(same type): fresh unit, no state copied
            clone._spawn = (self._start_xy(), 'RcF :26727/:26732/:26749 ' + WORLD.START_SOURCE, 'holdposition')
            self.army.append(clone)
            self.wildcard_charges -= 1
        elif effective.startswith('wildcard_board:'):
            # RcF :26749: CreateUnit(Player(PcF), GetUnitTypeId(icF), LcF, mcF) at the player start, then
            # holdposition :26750; the target is a Player(7) board unit, never copied into the army.
            clone = ep.make_attacker(effective.split(':', 1)[1])
            clone._spawn = (self._start_xy(), 'RcF :26727/:26732/:26749 ' + WORLD.START_SOURCE, 'holdposition')
            self.army.append(clone)
            self.wildcard_charges -= 1
        elif effective == 'trait_engineering':
            self.held_wisps -= 2  # Pqt: two e0IX removed (tso)
            self.res['wood'] -= 1
            self.traits += 1
            self._record('voluntary', 'trait_engineering', 0, -1)
        elif effective.startswith('select_wisp:'):
            self.select_wisps -= 1
            new = ep.make_attacker(effective.split(':', 1)[1])
            self._apt_spawn(new, 'e018 CKt :8148/:8151 (and sibling e018 handlers, aPt(p,uv[k]))')
            self.army.append(new)
            self.selects_used += 1
            self._e018_used()
        elif effective == 'open_wisp':
            self.held_wisps -= 1
            new = ep.make_attacker(self._wisp_pick())
            self._apt_spawn(new, 'Zyt :35008/:35011 (open_wisp)')
            self.army.append(new)
        elif effective == 'open_evolution':
            self.evolution_wisps -= 1  # Rqt :22062 KillUnit(e0HP)
            raw = ep.evolution_pick_mto(self.yto_state) if self.profile == 'autonomous' else ep.EVOLUTION_TABLE[self.rng.randint(0, 12)]
            new = ep.make_attacker(raw)
            if self.profile == 'autonomous':  # Rqt :22069 CreateUnit(tO[..], GetRectCenterX/Y(Oj[p])), no order
                new._spawn = (self.OJ0_XY, 'Rqt :22069 CreateUnit at GetRectCenter(Oj[0]=Mh :58193/:81193)', 'none')
            self.army.append(new)
            self.evolution_exp = 0  # JQ[qdt]=0 (:22073)
            self.evolution_active = False  # CQ[qdt] stays false until 140 exp
            self._evolution_opened = True
            if self.profile == 'autonomous':
                from ordr import evolution as EV
                self.evolution_body = EV.draw_body(self.rng)
                self.evolution_body_xy = self._start_xy()
                self.evolution_activate_at = None
            else:
                self.evolution_body = None
        elif effective.startswith('quest:'):
            self._quest(effective.split(':', 1)[1])
        elif effective.startswith('quest_swap:'):
            self.quest_state.swap(int(effective.split(':', 1)[1]), self.r)
        elif effective.startswith('hidden:'):
            self._hidden(effective.split(':', 1)[1])
        else:
            return self.observe(), 0, self.terminated, {
                'accepted': False,
                'action': action,
                'effective_action': effective,
                'ledger': [],
                'control_mode': self.control_mode,
            }
        if not self.terminated:
            self._quest_tick()
            self._mission_tick()
        reward = 0
        if self.terminated and not was_terminal and not self._terminal_reward_emitted:
            reward = REWARD_DEFEAT if self.lost else REWARD_CLEAR
            self._terminal_reward_emitted = True
        return self.observe(), reward, self.terminated, {
            'accepted': True,
            'action': action,
            'effective_action': effective,
            'ledger': list(self._step_ledger),
            'control_mode': self.control_mode,
        }

    def _hidden(self, hid):
        track = self.config.hidden_track
        if track == 'off':
            return  # hidden_track off: no state/RNG change
        spec = ep.HIDDEN_TARGETS.get(hid)
        if not spec or hid in self.hidden_done or not ep.has_air_unit(self.army):
            return
        _unit, _hp, armor, reward, _deadline = spec
        if track == 'cited-air':
            # Map: 히든미션 targets reachable only by air. Ground stays on lane; air DPS the remote target.
            air = [a for a in self.army if ep.is_air_unit(a)]
            dmg = sum(ep.unit_dps(a.raw, self.levels) for a in air) * float(ep.round_seconds(self.r))
            self.hidden_hp[hid] = self.hidden_hp.get(hid, 0.0) - dmg * ep.armor_mult(armor)
            if self.hidden_hp[hid] <= 0:
                self.hidden_done.add(hid)
                self._hidden_reward(reward)
            self._hidden_air_raid = {id(a) for a in air}
            try:
                self._advance()
            finally:
                self._hidden_air_raid = set()
            return
        if track != 'legacy-full-army-absence':
            return
        dmg = sum(ep.unit_dps(a.raw, self.levels) for a in self.army) * float(ep.round_seconds(self.r))
        self.hidden_hp[hid] = self.hidden_hp.get(hid, 0.0) - dmg * ep.armor_mult(armor)
        if self.hidden_hp[hid] <= 0:
            self.hidden_done.add(hid)
            self._hidden_reward(reward)
        saved = self.army
        self.army = []
        try:
            self._advance()
        finally:
            self.army = saved

    def _hidden_reward(self, reward):
        if reward == 'creep1':
            self.res['gold'] += 1000
            self.res['wood'] += 1
            self._record('involuntary', 'hidden:creep1', 1000, 1)
        elif reward == 'creep2':
            if self.rng.randint(1, 2) == 1:
                self.army.append(ep.make_attacker('h060'))
                self.res['wood'] += 2
                self._record('involuntary', 'hidden:creep2', 0, 2)
            else:
                self.res['wood'] += 7
                self._record('involuntary', 'hidden:creep2', 0, 7)
        elif reward == 'creep3':
            self.res['gold'] += 5000
            self.res['wood'] += 1
            self.h0aw_tickets = min(ep.H0AW_CAP, self.h0aw_tickets + 1)
            self._record('involuntary', 'hidden:creep3', 5000, 1)
        elif reward == 'seaking':
            self.res['gold'] += 3000
            self.h0aw_tickets = min(ep.H0AW_CAP, self.h0aw_tickets + 1)
            self.select_wisps += 1
            self._record('involuntary', 'hidden:seaking', 3000, 0)
        elif reward == 'bell':
            self.res['gold'] += 3000
            self.select_wisps += 1
            self._record('involuntary', 'hidden:bell', 3000, 0)
        elif reward == 'door':
            self.res['gold'] += 20000
            self.select_wisps += 2
            self._record('involuntary', 'hidden:door', 20000, 0)
        elif reward == 'ghosts':
            self.res['gold'] += 3000
            self.res['wood'] += 1
            self._record('involuntary', 'hidden:ghosts', 3000, 1)
        elif reward == 'alabasta':
            self.select_wisps += 1
            self._record('involuntary', 'hidden:alabasta', 0, 0)
        elif reward == 'dressrosa':
            self.res['wood'] += 2
            self._record('involuntary', 'hidden:dressrosa', 0, 2)
        elif reward == 'admiral':
            self.res['wood'] += 1
            self.traits = getattr(self, 'traits', 0) + 1
            self._record('involuntary', 'hidden:admiral', 0, 1)

    def _quest(self, code):
        if code not in ep.QUEST_SPECS or code in self.quests:
            return
        if sum(1 for state in self.quests.values() if state == 'active') >= ep.QUEST_SLOTS:
            return
        self.quests[code] = 'active'

    def _quest_slot_done(self, code):
        if self.quest_state is None or not self.quest_state.complete(code):
            return False
        self.quest_log.append(code)
        self.quests_done += 1
        if code == 'Q004':
            # OLo :22513 mUt(Player,1) -> one e017 (:4753); e017's use handler BjF :7162 is PlaceRandomUnit(KE).
            # step36: was wrongly paid as a SELECT wisp (e018 is the uv[1..9] choice, CKt :8135); e017 is random.
            self.held_e017 += 1  # step37: a held e017; opened by the open_e017 policy action
        elif code == 'Q006':
            # vso :74372 gUt(Player,1) -> one e019 (:74356); e019's use handler :55277-:55291 rolls Mto(1,$64)<=99 ->
            # PlaceRandomUnit(HE) + A0YE (:55286-:55287), else PlaceRandomUnit(VE) (:55289). Step36: was a select wisp.
            self.held_e019 += 1  # step37: a held e019; opened by the open_e019 policy action
        elif code == 'Q005':
            # FXo :69773 raises the SAME A09C level that navi:UPo:2 raises (:5704-5708) and that :26732 reads.
            # The map has one charge pool, so both grants feed wildcard_charges.
            self.wildcard_charges += ep.WILDCARD_CHARGES_PER_LEVEL
        if QS.SOURCE_QUESTS[code][2] == 'gate_only':
            self.quest_unpaid.append(code)  # kept for contract reporting; no quest is gate_only any more
        return True

    def _quest_assigned_open(self, code):
        qs = self.quest_state
        s = qs.slot_of(code) if qs is not None else None
        return s is not None and not qs.done[(0, s)]

    def _quest_round_end(self):
        # Cdo :8656 (round-end trigger yk): Q016 리사이클 assigned & Wo>=9 -> XEt 2 (e018 x2); Wo game-cumulative (:57283)
        if self.quest_state is not None and self._quest_assigned_open('Q016') and self.recycled >= 9:
            if self._quest_slot_done('Q016'):
                self.select_wisps += 2

    def assign_wood_quest(self):
        self.quest_wood_open = True

    def assign_archaeologist_quest(self):
        self.quest_arch_open = True

    def assign_gambling_quest(self):
        self.quest_gamble_open = True

    def gambling_assigned(self):
        return self.quest_gamble_open

    def archaeologist_assigned(self):
        return self.quest_arch_open

    def grant_unique_for_test(self):
        self.unique_items += 1

    def _on_quest_assigned(self, code, player, slot):
        """Dgo :4888-:4895 TriggerExecute(HA, code) assign body.

        Every SOURCE quest body (ASSIGN_BODIES): slot_index[p]=aA, open[p]=true, UI*, then
        first-time once_flag -> TriggerAddCondition or JcF. UI skipped; listener = once-set.
        Legacy Q000/Q002/Q003 p0 booleans kept for existing completion paths.
        """
        row = QS.ASSIGN_BODIES.get(code)
        if row is None:
            return
        self.quest_dgo_open[(code, player)] = True
        self.quest_dgo_slot[(code, player)] = slot
        if code not in self.quest_dgo_listener:
            self.quest_dgo_listener.add(code)  # once_flag: DE/bE/px/… first TriggerAddCondition|JcF
        if player == 0:
            if code == 'Q002':
                self.quest_wood_open = True
            elif code == 'Q000':
                self.quest_arch_open = True
            elif code == 'Q003':
                self.quest_gamble_open = True

    def wood_quest_assigned(self):
        return self.quest_wood_open

    def wood_attempt(self):
        self.wood_attempts += 1
        if self.rng.randint(1, 100) > 33:
            self.res['wood'] += 1
        else:
            self.res['gold'] += 75 * max(1, self.r)

    def _quest_tick(self):
        if self.quest_wood_open and self.wood_attempts >= ep.Q002_ATTEMPTS:
            self.quest_wood_open = False
            self.res['wood'] += ep.Q002_LUMBER
            self._record('involuntary', 'quest:Q002', 0, ep.Q002_LUMBER)
        if self.quest_arch_open and self.unique_items >= ep.Q000_UNIQUES:
            self.quest_arch_open = False
            self.select_wisps += ep.Q000_WISPS
            self.pending_wisps += ep.Q000_E018
            self._record('involuntary', 'quest:Q000', 0, 0)
        if (self.quest_gamble_open and self.gambles.get('h06B', 0) >= ep.Q003_TIER
                and self.gambles.get('h06C', 0) >= ep.Q003_TIER
                and self.gambles.get('h06D', 0) >= ep.Q003_TIER):
            self.quest_gamble_open = False
            self.pending_wisps += ep.Q003_E018
            self._record('involuntary', 'quest:Q003', 0, 0)
        if self.quest_state is not None:
            if self._quest_assigned_open('Q014') and self.top_tier >= ep.Q014_TIER:
                self.quest_state.done[(0, self.quest_state.slot_of('Q014'))] = True
                self.quest_log.append('Q014'); self.quests_done += 1
                self.select_wisps += ep.Q014_ROYAL_LOADERS  # IVo :16053 로얄로더 2개
                self.top_tier_ability_level = ep.Q014_ABILITY_LEVEL  # oVo :16038 A0C0 level 2
                self._record('involuntary', 'quest:Q014', 0, 0)
            if self._quest_assigned_open('Q015') and self.top_tier >= ep.Q015_TIER:
                self.quest_state.done[(0, self.quest_state.slot_of('Q015'))] = True
                self.quest_log.append('Q015'); self.quests_done += 1
                self.traits += ep.Q015_TRAITS  # UjF :30411 특성포인트 1개
                self._record('involuntary', 'quest:Q015', 0, 0)
            if self._quest_assigned_open('Q007') and len(self.story_done) >= ep.Q007_TIER:
                self.quest_state.done[(0, self.quest_state.slot_of('Q007'))] = True
                self.quest_log.append('Q007'); self.quests_done += 1
                self.select_wisps += ep.Q007_E018  # SGo :27397 GetObjectName($65303138)='e018' 1개
                self._record('involuntary', 'quest:Q007', 0, 0)
            # assigned source combo quests (handlers cited in quest_source.SOURCE_QUESTS); legacy spec reused via key map
            for code, key in QS.COMBO_LEGACY_KEY.items():
                if self._quest_assigned_open(code) and ep.quest_met(key, self.army) and self._quest_slot_done(code):
                    _abils, _types, wisps, lumber, _hero = ep.QUEST_SPECS[key]
                    if lumber:
                        self.res['wood'] += lumber
                        self._record('involuntary', f'quest:{code}', 0, lumber)
                    self.select_wisps += wisps
            return
        for code, state in list(self.quests.items()):
            if state != 'active' or not ep.quest_met(code, self.army):
                continue
            self.quests[code] = 'done'
            _abils, _types, wisps, lumber, _hero = ep.QUEST_SPECS[code]
            if lumber:
                self.res['wood'] += lumber
                self._record('involuntary', f'quest:{code}', 0, lumber)
            for _ in range(wisps):
                self.select_wisps += 1
            self.quests_done = getattr(self, 'quests_done', 0) + 1

    def _mission_tick(self):
        # fjF :51988: 오늘만산다 is quest Q001 - autonomous requires it assigned (compat legacy unconditional)
        # autonomous: handled in _e018_used (source qt); the select_wisps-holding approximation is compat-only
        if self.quest_state is None and not self.today_only_done and self.r < ep.TODAY_ONLY_DEADLINE \
                and self.select_wisps >= ep.TODAY_ONLY_SELECT_WISPS:
            self.today_only_done = True
            self.missions_done += 1
            for _ in range(3):
                self.select_wisps += 1
        if self.fast_unique_done:
            return
        if self.r >= ep.FAST_UNIQUE_DEADLINE:
            self.fast_unique_done = True
            return
        if any(ep.FAST_UNIQUE_ABILITY in ep.unit_abilities(a.raw) for a in self.army):
            self.fast_unique_done = True
            self.missions_done += 1
            self.select_wisps += 1

    def _random_wisp(self):
        """Zyt (e0IX use): 24/10000 ship, else the balanced common pick (same routine as a select wisp)."""
        if self.config.wisp_track == 'held':
            self.held_wisps += 1
            return
        new = ep.make_attacker(self._wisp_pick())
        self._apt_spawn(new, 'Zyt :35008/:35011 (random wisp)')
        self.army.append(new)

    def _dig(self):
        """jyo: one 발굴 charge draws an item from the pools (90% normal / unique) and applies its Gvo effect."""
        if self.dig_stack <= 0:
            return
        self.dig_stack -= 1
        item = ep.dig_item(self.rng, self)
        self._record('involuntary', 'dig:' + (item or 'none'), 0, 0)

    def _search(self):
        if not self.search_unlocked:
            return
        if self.search_bonus > 0:
            self.search_bonus -= 1
        elif getattr(self, 'cast_clock', False):
            pass  # step38: A05D acdn runs on the game clock (env.cooldowns), started at SPELL_EFFECT
        else:
            import math as _math
            cd = getattr(self, 'search_cooldown', None) or ep.SEARCH_COOLDOWN
            self.search_ready_round = self.r + max(1, _math.ceil(cd / float(ep.round_seconds(self.r))))
        # xjF order: FjF=Mto(1,2) first (:22708-:22712), then the ES 35% roll (:22718-:22724), then US forces 2.
        # step36: every draw is Mto (:4111), so the autonomous profile reads the shared map OI via _mto; compat keeps
        # its python stream (_mto routes compat to self.rng.randint with the same arguments, so fixtures do not move).
        branch = self._mto(1, 2) if self.r < 50 else 1
        count = 1
        if any(a.raw == "h02P" for a in self.army) and self._mto(1, 100) > 35:
            count = 2
        us_flag = any(a.raw == "h0BG" for a in self.army)
        if us_flag:
            count = 2
        if branch == 1:
            if us_flag and self.r < 50:
                for _ in range(count):
                    self.select_wisps += 1
                self._record('involuntary', 'search:e018', 0, 0)
            else:
                for _ in range(count):
                    self._random_wisp()
                self._record('involuntary', 'search:e0IX', 0, 0)
        else:
            # mUt :4750 creates QjF e017; the e017 use handler BjF :7150-:7166 is PlaceRandomUnit(KE) (:7162)
            if self.profile == 'autonomous':
                self.held_e017 += count  # step37: mUt makes QjF held e017 units; the player opens them (open_e017)
            else:
                for _ in range(count):
                    self.army.append(ep.make_attacker(self.rng.choice(ep.pool("KE"))))
            self._record('involuntary', 'search:e017', 0, 0)
        # :22743-:22744 `if (not Pp)and Mto(1,$3e8)<=25 then set gE[fOF]=gE[fOF]+1`. Pp is only set by the game-end
        # paths (F0o :11065, :62306/:62322/:62339), so it is false whenever a search can run. Autonomous only: the
        # compat stream never had this draw and its fixtures stay byte-identical.
        if self.profile == 'autonomous' and self._mto(1, 1000) <= 25:
            self.berries = getattr(self, 'berries', 0) + 1

    def _h06d_pick(self, rng):
        raw, branch = ep.highunit_gamble_branch(rng, self.pv)
        self._last_grant = frozenset({'A0YE'}) if branch == 'CU' else frozenset()
        return raw

    def gain_evolution_exp(self):
        """ddt :49384 — one lane-0 line-unit death while the A9A1 tag is held; 140 activates and caps.

        Single-player model: only lane 0 exists, so the map's JQ/UQ/CQ[Vdt] collapse to one counter.
        Lanes 1-3 are NOT modelled (documented residual in action_audit).
        """
        if not self._evolution_opened or self.evolution_active:
            return
        self.evolution_exp += 1
        if self.evolution_exp >= ep.EVOLUTION_EXP_TARGET:
            self.evolution_exp = ep.EVOLUTION_EXP_TARGET
            self.evolution_active = True
            self.evolution_activate_at = self.game_now() + 2.0  # adt: 100 x 0.02 s

    def evolution_kill(self, tag_level=1):
        """Hook from the line-death block; ddt :49372 gates on A9A1 and derives Vdt=level-1."""
        from ordr import evolution as EV
        if not EV.counts_for_exp(tag_level, lane=0):
            return
        self.gain_evolution_exp()

    def _evolution_tick(self):
        """adt :35827: after the 2.0 s fade, create a unit of UQ type at UQ position and grant it."""
        if (self.evolution_activate_at is not None and self.evolution_body is not None
                and self.game_now() + 1e-9 >= self.evolution_activate_at):
            new = ep.make_attacker(self.evolution_body)
            new._spawn = (self.evolution_body_xy, 'adt :35827 CreateUnit(type of UQ) at UQ position', 'none')
            self.army.append(new)
            self.evolution_body = None
            self.evolution_activate_at = None

    @property
    def wildcard_level(self):
        """Alias for the single A09C charge pool; the only storage is wildcard_charges.

        The map keeps one pool: :5704-5708 (navi:UPo:2, +3), :69773-:69780 (FXo, +1), :26732 reads it and
        :26753/:26755 spend it. This name survives only because existing callers/tests seed the pool through it;
        it is not a second counter.
        """
        return self.wildcard_charges

    @wildcard_level.setter
    def wildcard_level(self, value):
        self.wildcard_charges = int(value)

    def spend_wildcard(self, target_raw=None):
        """Use one wildcard charge (:26728-:26760) from the same pool the mask and the wildcard: step use.

        The source returns early when the target is not one of the player's own units or not tagged
        'special' (:26736-:26738); otherwise it creates one unit of the target's type at the start
        location and spends a charge (:26753 level-1, or :26755 UnitRemoveAbility at the last one).
        """
        if self.wildcard_charges <= 0:
            return False
        if target_raw is not None and target_raw not in ep.WILDCARD_SPECIAL_UNITS and not WB.is_board_target(target_raw):
            return False
        if target_raw is not None:
            new = ep.make_attacker(target_raw)
            new._spawn = (self._start_xy(), 'RcF :26724 player start location', 'holdposition')
            self.army.append(new)
        self.wildcard_charges -= ep.WILDCARD_CHARGES_PER_LEVEL
        return True

    def _gamble_pick(self, kind, picker):
        """Route the Mto site of dnF/ICF/YnF/JnF to the shared OI; compat and fixtures keep the python path.

        Only the Mto draws move: PlaceRandomUnit has no Mto in source, so the choice pool stays on
        self.rng through `choice()`.
        """
        if self.profile != 'autonomous':
            return picker(self.rng)
        choice = lambda name=None: self.rng.choice(ep.pool(name or 'JU'))
        if kind == 'h06B':
            return ep.gamble_pick_mto(self.yto_state, lambda: self.rng.choice(ep.pool('UU')), special=ep.SHIP)
        if kind == 'h06C':
            return ep.mid_gamble_mto(self.yto_state, lambda: self.rng.choice(ep.pool('JU')), special=ep.SHIP)
        if kind == 'h06D':
            raw, br = ep.highunit_gamble_branch_mto(self.yto_state, lambda n: self.rng.choice(ep.pool(n)), pv=self.pv)
            self._last_grant = frozenset({'A0YE'}) if br == 'CU' else frozenset()
            return raw
        return picker(self.rng)

    def _isekai_gamble(self):
        """이세계 gamble = buying the H0AW ticket from the isekai shop stock (Hx[p], w3u ugol 3500 ulum 5).

        wnF :75119 is the sold-unit callback for H0AW (`Kdt(13,$48304157,sxt)` :83228): the bought unit is
        hidden and killed (:75130-:75131), stock is decremented (:75132) and reported (:75133), then the
        roll runs. Every draw is Mto on the shared map OI, so the whole action is reproducible.
        """
        self.h0aw_tickets -= 1                     # :75132 Hx[MnF]=Hx[MnF]-1
        self.res['gold'] -= ep.H0AW_GOLD           # w3u H0AW ugol 3500 (paid by the shop sale)
        self.res['wood'] -= ep.H0AW_WOOD           # w3u H0AW ulum 5
        self.isekai_rolls += 1                     # iE[MnF] (:75133)
        raw, branch, bx = ep.isekai_draw(self._isekai_mto, pv=self.pv, bx=self.isekai_bx)
        self.isekai_bx = bx
        if branch == 'unit':
            self.isekai_successes += 1             # cE[MnF] (:75152)
        new = ep.make_attacker(raw)
        new.abilities = frozenset({'A0YE'}) if branch == 'casino' else frozenset()  # :75140 A0YE on the casino pick
        new._spawn = (self._start_xy(), 'wnF :75139/:75143/:75154 ' + ('casino' if branch == 'casino' else 'start location'), 'holdposition')
        self.army.append(new)

    def _isekai_mto(self, lo, hi):
        """wnF's draws are Mto on the shared OI in both profiles; this site never uses the python rng.

        `_mto` routes compat to `self.rng` for legacy fixtures, but the isekai handler (:75128-:75157) has
        no PlaceRandomUnit and no engine draw, so leaving it on a python stream would invent a different
        sequence. `_shared_mto` clamps an out-of-range OI the same way the other Mto sites do.
        """
        return ep._shared_mto(self.yto_state, lo, hi)

    def _named_gamble(self, action):
        self._last_grant = frozenset()
        kind, gold_cost, wood_cost, picker = self._gamble_spec(action)
        self.res['gold'] -= gold_cost
        self.res['wood'] -= wood_cost
        self.gambles[kind] = self.gambles.get(kind, 0) + 1
        if kind == 'h06C' and self.pv == 3:
            self.kompu += 1  # ICF :15613-:15614: +1 콤푸 on every h06C train, before the Mto(1,100) fail roll
        unit = self._gamble_pick(kind, picker)
        if unit:
            new = ep.make_attacker(unit); new.abilities = self._last_grant
            if kind == 'h06D':  # YnF rnF/RnF = GetStartLocationX/Y(GetPlayerStartLocation(Player(GnF))) :33786/:33793
                new._spawn = (self._start_xy(), 'YnF :33786 ' + WORLD.START_SOURCE, 'holdposition')
            elif kind == 'h06B':
                self._shop_spawn(new, 'dnF :49533/:49548/:49560', True)
            elif kind == 'h06C':
                self._shop_spawn(new, 'ICF :15629/:15632', False)
            self.army.append(new)
        elif kind == 'h06D':
            self.high_gamble_fails += 1
            if self.pv == 2:
                # YnF fail & pv==2 (:33804-:33807): +1 lumber AND extra h06G (행운의 토큰) — no combat DPS
                self.res['wood'] += 1
                tok = ep.make_attacker('h06G')
                tok._spawn = (self._start_xy(), 'YnF :33805 extra h06G when pv==2 ' + WORLD.START_SOURCE, 'none')
                self.army.append(tok)
            if self.quest_state is not None:
                if self.high_gamble_fails >= 4 and self._quest_assigned_open('Q006'):
                    self._quest_slot_done('Q006')  # vso :74361 -> XEt 1 e019 희귀위습 (:74365)
            elif self.high_gamble_fails >= 4 and not self.high_fail_done:
                self.high_fail_done = True
                self.missions_done += 1
                self.army.append(ep.make_attacker(ep.rare_pick(self.rng)))
        elif kind == 'h06C':
            self.mid_gamble_fails += 1
            if self.quest_state is not None:
                if self.mid_gamble_fails >= 4 and self._quest_assigned_open('Q005'):
                    self._quest_slot_done('Q005')  # sXo :69784 rE-RE>=4 -> FXo A09C +1 level (:69795)
            elif self.mid_gamble_fails >= 4 and not self.mid_fail_done:
                self.mid_fail_done = True
                self.missions_done += 1
        elif kind == 'h06B':
            self.gamble_fails += 1
            if self.quest_state is not None:
                if self.gamble_fails >= 4 and self._quest_assigned_open('Q004'):
                    self._quest_slot_done('Q004')  # OLo :22502 LE>=4 -> XEt 1 e017 안흔함위습 (:22507)
            elif self.gamble_fails >= 4 and not self.gamble_fail_done:
                self.gamble_fail_done = True
                self.missions_done += 1
                self.army.append(ep.make_attacker(self.rng.choice(ep.pool("KE"))))

    def _fusion_caster_xy(self, ability):
        """v6t :72540-:72555: WI/AI = GetUnitX/Y(GetSpellAbilityUnit()) (or GetRectCenter(Oj[p]) for an undead caster that
        carries A0TJ, :72541-:72544), II=true; KNo :18304-:18313 then CreateUnit(Player, output, WI, AI) for each output.
        The caster is the unit carrying the recipe ability; returns (xy or None, source)."""
        carriers = [a for a in self.army if US.has_ability(a, ability)]
        if len(carriers) != 1:
            return None, f'v6t :72546 caster position: {len(carriers)} units carry {ability}, caster not identified'
        c = carriers[0]
        if 'undead' in str(ep._fields().get(c.raw, {}).get('utyp', '')):  # IsUnitType UNIT_TYPE_UNDEAD = w3u utyp
            if US.has_ability(c, 'A0TJ'):
                return self.OJ0_XY, 'v6t :72542-:72544 undead caster with A0TJ -> GetRectCenter(Oj[0]=Mh :58193/:81193)'
        pos = self.world.position(c.uid) if getattr(self, 'world', None) is not None and c.uid else None
        if not pos or pos['state'] == 'unknown':
            return None, 'v6t :72546 caster position unknown (' + (pos['source'] if pos else 'no world') + ')'
        return pos['xy'], 'v6t :72546-:72554 caster position (' + pos['source'] + ') -> KNo :18313 CreateUnit(WI,AI)'

    def _fuse_recipe(self, ability):
        self._sync_levels()
        self._ensure_ids()
        cxy, csrc = self._fusion_caster_xy(ability) if self.profile == 'autonomous' else (None, None)
        before_ids = {id(a) for a in self.army}
        reserved = {} if self.control_mode == 'policy' else self.reserved
        gated = self.control_mode == 'policy' and ability in ep.gated_recipes()
        if gated:
            from ordr import item_flags as IF
            row = ep.gated_recipes()[ability]
            _f = ep.fuse_one(self.army, self.res, ability, reserved, self._on_a11s_fusion, pool=[row[:5]])
            if _f and row[5]:
                self.traits -= row[5]  # SNo :27490 FOOD_USED -= wj (특성포인트 spent); RMAX kNo :56662 spends nothing
            if _f and row[7]:
                IF.spend(self, row[7])  # vNo :73840 -> bvo :73823 clears vN flag (Gvo effect stays)
            if _f and ability in IF.NV_AFTER:
                self.nv = IF.NV_AFTER[ability]  # Teo :28787 set Nv[p]=2
        else:
            _f = ep.fuse_one(self.army, self.res, ability, reserved, self._on_a11s_fusion)
        self.fusions += _f
        if _f:
            pool = [ep.gated_recipes()[ability][:5]] if gated else ep.recipes()
            first = next(out for ab, _u, _g, _w, out in pool if ab == ability)[0][0]
            new = next(a for a in reversed(self.army) if a.raw == first)  # fuse_one appends outputs in recipe order
            if self.profile == 'autonomous':
                for out in (a for a in self.army if id(a) not in before_ids):
                    out._spawn = (cxy, csrc, 'none')  # KNo issues no order
            self._on_fusion(first, new)
        self.fuses_this_round = getattr(self, 'fuses_this_round', 0) + _f

    def _on_a11s_fusion(self, ability, outputs):
        """Cited lp writes a completed fusion performs (:14691 IM04 +20, :22012 TR05 +10, :27577 TR29 -10,
        plus fNo :51648/:51659 +10 per created h041/h048). `self.a11s_level` is the per-player `lp`."""
        ep.add_a11s_recipe(self, ability, outputs)

    def _grant_search_berry(self, roll=None):
        """xjF :22743-:22745: if not Pp and Mto(1,1000)<=25 -> gE+1."""
        if getattr(self, 'berry_earn_disabled', False):
            return
        v = self._mto(1, 1000) if roll is None else roll
        if v <= 25:
            self.berries = getattr(self, 'berries', 0) + 1
            self._record('involuntary', 'berry:search', 0, 0)

    def _berry_shop(self, effective):
        """TDo :28427 베리 skin buy — payload unitType,skinId; spend Xto cost; Dlo unlock; MkF/QnF ability stamp."""
        # berry_shop:skin:<raw>:<id> / berry_shop:title:<id>
        parts = effective.split(':')
        if parts[1] == 'title':
            # aDo :35332: kind 1 rows spend dE[id][1] berries and register the title (no unit ability stamp).
            from ordr import berry as BR
            tid = int(parts[2])
            decision = BR.claim_title(tid, berries=self.berries)
            if not decision['allowed']:
                return
            self.berries = decision['berries_after']
            self.berry_titles = set(getattr(self, 'berry_titles', set())) | {tid}
            self._record('voluntary', effective, 0, 0)
            return
        if len(parts) != 4 or parts[1] != 'skin':
            return
        raw, sid_s = parts[2], parts[3]
        sid = int(sid_s)
        spec = ep.BERRY_SKINS.get(sid)
        if not spec:
            return
        if (raw, sid) in self.berry_unlocks:
            return
        cost = spec['cost']
        if self.berries < cost:
            return
        self.berries -= cost
        self.berry_unlocks.add((raw, sid))
        ab = spec['ability']
        for a in self.army:
            if a.raw == raw:
                abs_ = set(a.abilities or ())
                abs_.add(ab)
                a.abilities = frozenset(abs_)
        self._record('voluntary', effective, 0, 0)

    def _warehouse(self, effective):
        """A07Y 창고로 이동 (WNF :32072) / A0TJ 창고 나가기 (jNF :55750) / Pho 자동꺼내기 (:24516)."""
        parts = effective.split(':')
        kind = parts[1]
        if kind == 'ao_toggle':
            # Pho :24505: the selected h06J must lie inside MW[p] (:24511) before :24516 flips Ao[p].
            # The map creates that selector at the MW centre (:10665), so the gate accepts every reachable state.
            from ordr import warehouse as WH
            if not WH.pho_gate(0, WH.rect_center(WH.MW_SWITCH[0]))['allowed']:
                return
            self.ao = not self.ao
            self._record('voluntary', 'warehouse:ao_toggle', 0, 0)
            return
        uid = int(parts[2])
        unit = next((a for a in self.army if a.uid == uid), None)
        if unit is None or unit.raw not in ep.UV:
            return
        abs_ = set(unit.abilities or ())
        if kind == 'store':
            if 'A07Y' not in abs_:
                return
            # WNF undead branch :32077-:32083
            abs_.discard('A07Y')
            abs_.add('A0TJ')
            unit.abilities = frozenset(abs_)
            if getattr(self, 'spatial', None):
                self.world.set_known(uid, ep.WAREHOUSE_STORE_XY, 'WNF :32081 FtF warehouse Y-225', state='known', order='holdposition',
                                     in_story=False)
            unit._spawn = (ep.WAREHOUSE_STORE_XY, 'WNF :32081 FtF', 'holdposition')
            self._record('voluntary', f'warehouse:store:{uid}', 0, 0)
        elif kind == 'take':
            if 'A0TJ' not in abs_:
                return
            # jNF undead branch :55755-:55762
            abs_.discard('A0TJ')
            abs_.add('A07Y')
            unit.abilities = frozenset(abs_)
            if getattr(self, 'spatial', None):
                self.world.set_known(uid, ep.WAREHOUSE_TAKE_XY, 'jNF :55759 FtF uW centre', state='known', order='holdposition',
                                     in_story=False)
            unit._spawn = (ep.WAREHOUSE_TAKE_XY, 'jNF :55759 FtF', 'holdposition')
            self._record('voluntary', f'warehouse:take:{uid}', 0, 0)

    def _exchange(self, ab):
        """h0BU spell handlers: charge check (else 'stop', nothing spent), SetItemCharges(-cost) BEFORE any roll, then grant."""
        cost = EXCHANGE[ab][0]
        gold0, wood0 = self.res['gold'], self.res['wood']
        self.kompu -= cost
        if ab == 'A0CI':  # Vio :31533-:31551 Mto(1,10)
            v = self._mto(1, 10)
            if v >= 6:
                self.res['gold'] += 5000
            elif v >= 2:
                self._grant_e0ix(1)
            else:
                self.select_wisps += 1  # XEt -> e018
        elif ab == 'A0EZ':  # ico :55043-:55053 Z6F(Mto(1,2)) lumber
            self.res['wood'] += self._mto(1, 2)
        elif ab == 'A0DB':  # Eco :10472-:10486 Mto(1,100)<=35 -> 2 e018 else 1
            self.select_wisps += 2 if self._mto(1, 100) <= 35 else 1
        elif ab == 'A0IY':  # pco :64489-:64500 CreateUnit h060 at start location, no RNG
            new = ep.make_attacker('h060')
            new._spawn = (self._start_xy(), 'pco :64499 ' + WORLD.START_SOURCE, 'none')
            self.army.append(new)
        elif ab == 'A0JR':  # qio :66255-:66266 DAo(p,1,0) normal dig stack; then ability unavailable
            if self.dig_stack + 1 <= ep.DIG_STACK_MAX:  # DAo :5447 overflow -> error text, no stack, no refund
                self.dig_stack += 1
            self.exchange_used = self.exchange_used | {ab}
        elif ab == 'A0BV':  # kco :56989-:57006 유니크 아이템 발굴; DAo(p,1,1); one-time
            from ordr import helper_kc as KCH
            self.unique_dig_stack = KCH.dao_unique(self.unique_dig_stack, 1)  # :5462-:5475; overflow keeps stack
            self.exchange_used = self.exchange_used | {ab}  # :57002 SetPlayerAbilityAvailable false
        elif ab == 'A0MA':  # sco :69835-:69862 랜덤유닛; dx-only (mask)
            pool = ep.h0aw_pool()  # wv[0..13] :13678-:13691
            raw = pool[self._mto(0, 13)]  # :69851
            unit = ep.make_attacker(raw)
            unit.abilities = frozenset({'A0YZ'})  # :69854 리롤
            unit._spawn = (self._start_xy(), 'sco :69853 start location', 'holdposition')
            self.army.append(unit)
            token = ep.make_attacker('h06G')  # :69857 행운의 토큰
            token._spawn = (self._start_xy(), 'sco :69857 start location', 'none')
            self.army.append(token)
        self._record('voluntary', 'exchange:' + ab, self.res['gold'] - gold0, self.res['wood'] - wood0)  # step 26: was (0,0) -> dropped

    def _grant_e0ix(self, n):
        """yEt(p,n): n e0IX units (no RNG). held track keeps them in hand; otherwise they join the pending batch."""
        if n <= 0:
            return
        if self.config.wisp_track == 'held':
            self.held_wisps += n
        else:
            self.pending_wisps += n

    def _on_fusion(self, first_raw, unit=None):
        """QI after l0t: xWo counter (+1) then Pco follow-up, for FirstOfGroup(vI) = first recipe output."""
        from ordr import fusion_counters as FC
        f = ep._fields().get(first_raw, {})
        c = FC.classify_unit(unit) if unit is not None else FC.classify(first_raw, f.get('uabi', ''))
        if c:
            self.fusion_counters[c] += 1
        self._grant_e0ix(FC.pco_grant(FC.AV.get(self.navigation), int(f.get('upoi') or 0)))
        if unit is not None and FC.top_tier_abilities(unit):  # dco :49318 (after Pco)
            if FC.top_tier(unit):
                self.top_tier += 1
            if self.vv == 3:
                unit.abilities = frozenset(unit.abilities or ()) | frozenset(FC.ROYAL_ABILITIES)

    def _research(self, uid):
        level = self.levels.get(uid, 0)
        gold_cost, wood_cost = UP.next_cost(uid, level)
        self.res['gold'] -= gold_cost
        self.res['wood'] -= wood_cost
        UP.research(uid, self.levels)
        self.researched += 1
        self._sync_levels()

    def _sell_ship(self):
        ship = next(attacker for attacker in self.army if attacker.raw == ep.SHIP)
        self.army.remove(ship)
        self.res['wood'] += 1
        self.select_wisps += 1
        self.ships_sold += 1

    def _recycle_quest_active(self):
        """Cdo :8652-:8665 gate: `Wk[ndo]` set at :10502 when the 리사이클 quest is DEALT to the player.

        Edo :10499-:10507 is the deal handler (`set Nk[Sdo]=aA`, `set Wk[Sdo]=true`, then ido displays it), and
        :8658 clears Wk on completion, so Wk means "this player currently holds the recycle quest". opo($51303136,...)
        additionally requires the slot to still carry Q016 - `$51303136` decodes to the four characters `Q016`.
        The source has no profile or difficulty term, so neither does the env.
        """
        slot = getattr(self, 'recycle_quest_slot', None)
        if slot is not None and self.quest_state is not None:
            return getattr(self.quest_state, 'ba', {}).get((0, slot)) == 'Q016'
        return bool(getattr(self, 'recycle_quest_dealt', False))

    def _recycle(self, victim=None):
        """G5o (흔함 유닛 판매): each 3rd sold common pays a random wisp (yEt -> e0IX); 35% of those add 1 lumber.
        victim=None is the legacy compat path (env picks the first common); recycle:<uid> passes the caster."""
        if victim is None:
            victim = next((a for a in self.army if a.raw in ep.UV), None)
        if victim is None:
            return
        self.army.remove(victim)
        self.recycled += 1
        if self.recycled % 3 == 0:
            self._random_wisp()
            if self._mto(1, 100) <= 35:  # G5o :13263 Mto(1,$64)<=35
                self.res['wood'] += 1
        # Cdo :8652-:8665 runs on every sale, not only on the third: it reads `if Wo[ndo]>=9` behind
        # `Wk[ndo] and opo($51303136,...)`, i.e. the quest being active and unfinished. The source has no
        # profile condition, so neither does this check.
        if self.recycled >= 9 and not self.recycle_done and self._recycle_quest_active():
            self.recycle_done = True
            self.missions_done += 1
            self.select_wisps += 2  # GetObjectName($65303138) x2 (:8662)

    def _sell(self, tag, victim):
        """A9F :5312 / V5o :31016 / s9F :69309 / g5o :52399 - all four are ShowUnit(false)+KillUnit then
        yEt, i.e. the unit is consumed and the wisps are random (e0IX), not select wisps.

        Draw order follows each handler exactly, and every roll goes through _mto so the shared map OI is
        used in the autonomous profile:
          rare     yEt 2, then +1 lumber, no roll                     (:5319, :5321)
          special  yEt 1, then Mto(1,100)<=35 -> +1 lumber           (:31023, :31024)
          uncommon Mto(1,100)<=50 -> yEt 1, then Mto(1,100)<=20 -> lumber (:69315, :69321) - both rolls run
          loot     Mto(1,100)<=37 -> yEt 1 + Mto(1,100)<=40 -> lumber (:52405, :52408) - the lumber roll is
                   nested inside the wisp success, so a failed sale draws once only
        """
        wisps = ep.SELL_WISPS[tag]
        chance = ep.SELL_WISP_CHANCE[tag]
        lumber_chance = ep.SELL_LUMBER_CHANCE[tag]
        self.army.remove(victim)
        self.sold[tag] += 1
        if chance >= 100 or self._mto(1, 100) <= chance:
            for _ in range(wisps):
                self._random_wisp()
            if lumber_chance >= 100 or self._mto(1, 100) <= lumber_chance:
                self.res['wood'] += 1
                self.sold_lumber[tag] += 1
        elif tag == 'uncommon':
            # s9F :69321: the lumber roll is NOT inside the wisp branch - it runs after the if/else for both
            # outcomes, so a failed uncommon sale still rolls for lumber.
            if self._mto(1, 100) <= lumber_chance:
                self.res['wood'] += 1
                self.sold_lumber[tag] += 1

    def _buy_wood(self):
        self.wood_stock -= 1
        self.res['gold'] -= ep.WOOD_BUY_COST
        self.res['wood'] += 1

    def _buy_rare(self):
        self.res['gold'] -= ep.RARE_COST
        raw, branch = ep.rare_pick_branch(self.rng)  # JnF :17597 Mto - not moved (step 27 blocked)
        new = ep.make_attacker(raw)
        if branch == 'nU' and raw != 'h05X':
            new.abilities = frozenset({'A0YE'})  # JnF :17599-:17600
        self._shop_spawn(new, 'JnF :17598/:17603', False)
        self.army.append(new)

    def _buy_h0az(self):
        if self.high == ep.HIGH_STOCK:
            self.high_t = 0.0
        self.high -= 1
        self.res['gold'] -= ep.HIGH_COST
        won = ep.high_gamble(self.rng)
        self.res['gold'] += won
        self.high_won += won
        if self.high_won >= ep.HIGH_CAP:
            self.graduated = True

    def _buy_h06f(self):
        self.cheap = 0
        self.cheap_t = 0.0
        self.res['gold'] += ep.cheap_gamble(self.rng) - ep.CHEAP_COST

    def _buy_h0ax(self):
        self.h0ax_stock -= 1
        self.res['gold'] += shop_h062.H0AX_REFUND - shop_h062.H0AX_COST
        new = ep.make_attacker(shop_h062.roll_h0ax(self.rng, ep.SHIP, ep.UV))
        self._shop_spawn(new, 'OCF :22439/:22451/:22462 (h0AX)', True)
        self.army.append(new)

    def _buy_h0aw(self):
        self.h0aw_tickets -= 1
        self.res['gold'] -= ep.H0AW_GOLD
        self.res['wood'] -= ep.H0AW_WOOD
        pool = ep.h0aw_pool()
        unit = pool[self.rng.randint(0, len(pool) - 1)] if self.rng.randint(1, 100) <= ep.H0AW_CHANCE else ep.H0AW_CONSOLATION
        self.army.append(ep.make_attacker(unit))

    def _buy_supply(self):
        self.res['gold'] += ep.SUPPLY_REFUND - ep.SUPPLY_COST
        self.stock -= 1
        new = ep.make_attacker(ep.supply_pick(self.rng))
        self._shop_spawn(new, 'OCF :22439/:22451/:22462', True)
        self.army.append(new)

    def _gamble(self):
        self.res['gold'] -= ep.GAMBLE_GOLD
        self.res['wood'] -= ep.GAMBLE_WOOD
        self.gambles['h06B'] = self.gambles.get('h06B', 0) + 1
        unit = ep.gamble_pick(self.rng)
        if unit:
            new = ep.make_attacker(unit)
            self._shop_spawn(new, 'dnF :49533/:49548/:49560', True)
            self.army.append(new)

    def _fuse(self):
        self._sync_levels()
        plan_lv = ep.prospective_levels(self.have_r00h) if ep.PLAN else None
        _f = ep.fuse(self.army, self.res, plan_lv, self.reserved, self._on_a11s_fusion)
        self.fusions += _f
        self.fuses_this_round = getattr(self, 'fuses_this_round', 0) + _f

    def _select_wisp(self):
        self.select_wisps -= 1
        new = ep.make_attacker(ep.choose_common(self.army))
        self._apt_spawn(new, 'e018 CKt :8148/:8151 (aPt(p,uv[k]))')
        self.army.append(new)
        self.selects_used += 1
        self._e018_used()

    def _e018_used(self):
        # e018 use: qt+1 (CKt :8143 ...), then fjF (:51988, JcF(e018) :63270) checks Q001 assigned, Dk<15, qt>=11 -> e018 x3.
        # Source order (step 27): CKt does qt+1 BEFORE KillUnit(e018); fjF is a DEATH-event condition -> the 11th use counts.
        # Only the engine's death-dispatch timing is unverified (qt is already incremented either way).
        self.qt += 1
        if self.quest_state is not None and self._quest_assigned_open('Q001') and self.r < ep.TODAY_ONLY_DEADLINE \
                and self.qt >= ep.TODAY_ONLY_SELECT_WISPS and self._quest_slot_done('Q001'):
            self.select_wisps += 3

    def _src(self):
        # staged adapter (Mto -> shared OI, PlaceRandomUnit -> native stand-in); NOT wired in step 27 - see rng_contract
        return QS.SourceDraw(self.yto_state, self.rng) if self.profile == 'autonomous' else self.rng

    def _wisp_pick(self):
        # Zyt :34970 — all branches are Mto on the shared OI; compat keeps the legacy python Random path.
        if self.profile == 'autonomous':
            return ep.wisp_pick_mto(self.yto_state, self.counts, self.picks, special=ep.SHIP)
        return ep.wisp_pick(self.rng, self.counts, self.picks)

    def _mto(self, lo, hi):
        """Source Mto draw: autonomous -> shared map OI (self.yto_state); compat -> legacy python rng (fixtures)."""
        if self.profile == 'autonomous':
            return QS.mto(self.yto_state, lo, hi)
        return self.rng.randint(lo, hi)

    def _apply_income(self):
        # Two separate map functions hand out the round-start 2 wisps, with a hard 50/51 split between them:
        #   T0o :28052-28081 (`if Dk<=0 or Dk>50 then return` -> `if Dk>1 then ... yEt(Player(e0o),2)`) owns Dk 1..50;
        #   L0o :18879-18901 (`if Dk<=50 then return` -> `if Dk>1 then ... yEt(Player(P0o),2)`) owns Dk 51..66.
        # Both are registered on the same round-start trigger bk (:84044 `Avt`=L0o, :84046 `vvt`=T0o) and each returns
        # for the other's range, so exactly one pays per round. Modelled as two disjoint branches for that reason: a
        # single `1 < r` branch would pay twice at the boundary (measured: round 50 went from 2 to 4 wisp grants).
        if 1 < self.r <= 50:
            self.pending_wisps += ep.ROUND_WISPS     # T0o :28058-28065
        elif self.r > 50:
            self.pending_wisps += ep.ROUND_WISPS     # L0o :18885-18892 (post-50 rounds, Dk 51..66)
        if self.config.wisp_track == 'held':
            self.held_wisps += self.pending_wisps  # e0IX units stay in hand until opened
            self.pending_wisps = 0
        to_lumber = ep.WISPS_TO_LUMBER
        while self.pending_wisps:
            self.pending_wisps -= 1
            if self.r >= max(ep.LUMBER_FROM, ep.LUMBER_SCHEDULE_FROM) and to_lumber > 0:
                to_lumber -= 1
                self.wood_attempts += 1
                if self._mto(1, 100) > 33:   # lcF :58916 Mto(1,$64)>33 -> lumber+1 else gold 75*Dk
                    self.res['wood'] += 1
                else:
                    self.res['gold'] += 75 * self.r
            else:
                new = ep.make_attacker(self._wisp_pick())
                self._apt_spawn(new, 'Zyt :35008/:35011 (round wisp)')
                self.army.append(new)

    def _event_step(self, action, effective):
        """step_mode='event': 'advance' drives the round; the map itself allows most builds actions mid-round.

        The sell casts and the shop buys carry NO round, phase or combat guard in the source: G5o :13251,
        V5o :31016, A9F :5312 and s9F :69309 all open with GetTriggerPlayer/GetTriggerUnit and act
        immediately, and the same holds for the purchase handlers. Only the explicit per-handler gates the
        source does state (a missing stack, a locked shop, insufficient stock) apply. Anything the source
        guards is already enforced by the mask, so this path checks the mask instead of inventing a phase ban.
        """
        def reject(reason):
            return self.observe(), 0, self.terminated, {'accepted': False, 'action': action, 'effective_action': effective,
                                                         'ledger': [], 'control_mode': self.control_mode, 'reject_reason': reason}
        if self.terminated:
            return reject('terminated')
        was_terminal = self.terminated
        finished = False
        if effective == 'advance':
            finished = self._combat_start() if self._rc is None else self._combat_step()
        elif effective == 'wait':
            if self.mask().get('wait') != 'allowed':
                return reject('not_allowed')
            rc = self._rc
            local = self._next_clock_event() - self.game_t0
            import math as _m
            stop = (_m.floor(local / rc.dt + 1e-9) + 1) * rc.dt  # the tick at t >= local must run
            rc.advance_to(min(max(stop, rc.requested), rc.length))
            self._evolution_tick()
            if rc.loop_done:
                finished = self._combat_close()
        elif effective.startswith('research:'):
            uid = effective.split(':', 1)[1]
            if uid not in self.mask()['available_research']:
                return reject('not_allowed')
            gold0, wood0 = self.res['gold'], self.res['wood']
            level = self.levels.get(uid, 0)
            gold_cost, wood_cost = UP.next_cost(uid, level)
            self.res['gold'] -= gold_cost
            self.res['wood'] -= wood_cost
            UP.research(uid, self.levels)  # self.levels is the dict RoundCombat reads (shared, not a copy)
            self._rc.researched += 1  # RoundCombat owns the counter until finish() writes it back
            self._rc.ub.clear()  # per-raw upgrade-bonus cache rebuilt on the next attack
            self._sync_levels()
            self._record('voluntary', effective, self.res['gold'] - gold0, self.res['wood'] - wood0)
        elif effective.startswith('trait:'):
            if self.mask().get(effective) != 'allowed':
                return reject('not_allowed')
            self._use_trait(effective)
        elif effective.startswith(('move:', 'stop:')):
            self._ensure_ids()
            if self.mask().get(effective) != 'allowed':
                return reject('not_allowed')
            self._spatial_step(effective)  # zero-time order; displacement happens in later ticks
        elif self._executable(effective):
            # fuse:<ab> / research:<id> are legal via available_fuses / available_research (no per-key mask entry).
            # Map fusion l0t and research MSF have no round/combat phase gate, same as mid-round shop buys.
            # A map action with no phase guard runs through the ordinary dispatch. The mask already encodes each
            # handler's own preconditions (charges, stock, gold, carried ability), so no extra rule is needed.
            self._voluntary_bypass = True
            try:
                return self._step_impl(action)
            finally:
                self._voluntary_bypass = False
        else:
            return reject('not_supported_in_combat')
        if finished and not self.terminated:
            self._quest_tick()
            self._mission_tick()
        reward = 0
        if self.terminated and not was_terminal and not self._terminal_reward_emitted:
            reward = REWARD_DEFEAT if self.lost else REWARD_CLEAR
            self._terminal_reward_emitted = True
        return self.observe(), reward, self.terminated, {'accepted': True, 'action': action, 'effective_action': effective,
                                                         'ledger': list(self._step_ledger), 'control_mode': self.control_mode,
                                                         'round_finished': finished}

    def _use_trait(self, action):
        """trait:<spell>@<uid> (mask-checked): FOOD_USED-4, raise listed abilities / Nv traits, remove the cast ability."""
        from ordr import item_flags as IF
        spell, uid = action.split(':', 1)[1].split('@', 1)
        target = next(a for a in self.army if a.uid == int(uid))
        if spell in IF.NV_TRAITS:  # WxF :32674-:32678 / nmo :62058-:62062
            IF.apply_nv_trait(self, target, spell)
            return
        US.apply_trait(target, spell)
        self.traits -= US.TRAIT_COST_POINTS

    def _combat_start(self):
        self._advance_begin()
        self._rc = ep.RoundCombat(self)
        if self._rc.loop_done:
            return self._combat_close()
        return self._combat_step()

    def _combat_step(self):
        rc = self._rc
        rc.advance_to(min(rc.requested + ep.DECISION_INTERVAL, rc.length))
        self._evolution_tick()
        if rc.loop_done:
            return self._combat_close()
        return False

    def _combat_close(self):
        self._rc.finish()
        self._rc = None
        self._advance_end()
        return True

    def _advance_begin(self):
        self._sync_levels()
        self.combat_mandatory_gold_delta = 0
        self.combat_mandatory_wood_delta = 0
        self.combat_auto_gold_delta = 0
        self.combat_auto_wood_delta = 0

    def _advance(self):
        self._advance_begin()
        if getattr(self, 'spatial', None):
            self._ensure_ids()
            getattr(self, '_combat_runner', ep.simulate_round_combat)(self)
        else:
            getattr(self, '_combat_runner', ep.simulate_round_combat)(self)  # hook: RoundCombat partition tests
        self._advance_end()

    def _advance_end(self):
        if self.combat_mandatory_gold_delta or self.combat_mandatory_wood_delta:
            self._record('mandatory', 'combat_rewards', self.combat_mandatory_gold_delta, self.combat_mandatory_wood_delta)
        if self.combat_auto_gold_delta or self.combat_auto_wood_delta:
            self._record('legacy_auto', 'advance_auto_spend', self.combat_auto_gold_delta, self.combat_auto_wood_delta)
        if self.lost:
            return
        if getattr(self, 'cast_clock', False):
            self.game_t0 += float(ep.round_seconds(self.r))  # the round's whole length has elapsed on the game clock
            self._evolution_tick()
        self._quest_round_end()
        self.r += 1
        self.fuses_this_round = 0
        # o0o :62234-:62242 runs on yk (round end) with ffo=Dk = the round just finished:
        # `elseif ffo==24 then ... if (not Wv[t0o])and CO[t0o]then call mco(t0o)`.
        # mco :62213 sets Av=1 (일석이조), :62214 pays pPo (sum of the nine QI counters) and :62221 sets Wv.
        if self.r == FQ.MCO_ROUND + 1:
            mco = FQ.mco_timeout(self.navigation, FQ.MCO_ROUND, True, self.fusion_counters)
            if mco is not None:
                self.navigation = mco['navigation']
                self._grant_e0ix(mco['retro_units'])
        # The map snapshots at the END of round 65, after that round is played: the o0o body
        # (:62327 `if ffo==65 then` / :62332 `set qp[t0o]=iv[t0o]`) runs from trigger yk
        # (bound :80831 `set tvt=function o0o`, :84034 `TriggerAddCondition(yk,Condition(tvt))`),
        # which H0o evaluates on its round-end branch (:14334) with ffo=Dk = the round just finished.
        # Here self.r is the NEXT round to play, so round 65 is done once the increment lands on 66.
        if self.r == UCZ_SNAPSHOT_DK + 1:
            self.qp = len(self.line)
        if self.r < self.end_round:
            gold0, wood0 = self.res['gold'], self.res['wood']
            self._apply_income()
            self._record('mandatory', 'income', self.res['gold'] - gold0, self.res['wood'] - wood0)

    def apply_unexposed_before_select(self):
        """Heuristic-only spending that remains unexposed as discrete actions this slice."""
        if self.profile == 'autonomous':
            raise RuntimeError('legacy unexposed heuristic spending is refused in the autonomous profile (no mutation)')
        self._sync_levels()
        while self.graduated and self.wood_stock and self.res['gold'] >= ep.WOOD_BUY_COST + ep.MID_GOLD:
            self.wood_stock -= 1
            self.res['gold'] -= ep.WOOD_BUY_COST
            self.res['wood'] += 1
        while self.graduated and self.res['gold'] >= ep.RARE_COST:
            self.res['gold'] -= ep.RARE_COST
            self.army.append(ep.make_attacker(ep.rare_pick(self.rng)))
        if ep.USE_OTAMA:
            for attacker in self.army:
                if attacker.raw == ep.OTAMA and id(attacker) not in self.otama_used:
                    self.otama_used.add(id(attacker))
                    self.res['wood'] += 16
                    self.otama_wood += 16
        if ep.SELL_SHIPS:
            target = ep.pick_target(self.army, ep.prospective_levels(self.have_r00h)) if ep.PLAN else None
            keep = target[1].get(ep.SHIP, 0) if target else 0
            ships = [attacker for attacker in self.army if attacker.raw == ep.SHIP]
            for attacker in ships[keep:]:
                self.army.remove(attacker)
                self.res['wood'] += 1
                self.select_wisps += 1
                self.ships_sold += 1

    def apply_unexposed_after_select(self):
        """Heuristic-only spending after select_wisp, matching the original order."""
        if self.profile == 'autonomous':
            raise RuntimeError('legacy unexposed heuristic spending is refused in the autonomous profile (no mutation)')
        self._sync_levels()
        if ep.USE_DWT and self.graduated and not self.dwt_bought and self.res['gold'] >= ep.TRAIT_COST:
            need = False
            if ep.PLAN:
                target = ep.pick_target(self.army, ep.prospective_levels(self.have_r00h))
                if target:
                    have = {}
                    for attacker in self.army:
                        have[attacker.raw] = have.get(attacker.raw, 0) + 1
                    missing = sum(ep._miss(key, dict(have), ep.PLAN_DEPTH) for key, n in target[1].items() for _ in range(n))
                    need = missing == 1 and ep.high_miss(have) >= 1
            if need or (not any(attacker.raw == ep.OUT_CASTER for attacker in self.army) and self.res['gold'] >= ep.TRAIT_COST + 5000):
                self.res['gold'] -= ep.TRAIT_COST
                self.dwt_bought = 1
                self.select_wisps += 1
        if ep.USE_OUT and self.graduated and any(attacker.raw == ep.OUT_CASTER for attacker in self.army):
            if self.traits < 1 and self.res['gold'] >= ep.TRAIT_COST:
                self.res['gold'] -= ep.TRAIT_COST
                self.traits += 1
            if self.traits >= 1:
                best = max((unit for unit in ep.legends() if unit != ep.OUT_CASTER), key=ep.unit_dps)
                self.army.remove(next(attacker for attacker in self.army if attacker.raw == ep.OUT_CASTER))
                self.army.append(ep.make_attacker(best))
                self.traits -= 1
                self.outs += 1
        if ep.HANGBEOP == '긴급소집' and self.r >= ep.HANGBEOP_ROUND and self.wildcards == 0:
            specials = [attacker.raw for attacker in self.army if ep.is_special(attacker.raw)]
            if specials and (self.r >= ep.HANGBEOP_LATE or any(attacker.raw in ep.pool('oS') for attacker in self.army) or self.r == ep.HANGBEOP_ROUND and not ep.DELAY_WILDCARD):
                for _ in range(ep.WILDCARD_CHARGES):
                    specials = [attacker.raw for attacker in self.army if ep.is_special(attacker.raw)]
                    if not specials:
                        break
                    self.army.append(ep.make_attacker(max(specials, key=ep.unit_dps)))
                    self.wildcards += 1
        self.reserve = 0
        self.reserved = {}
        if ep.PLAN:
            plan_levels = ep.prospective_levels(self.have_r00h)
            for _ in range(6 if ep.PLAN_SECOND else 4):
                target = ep.pick_target(self.army, plan_levels)
                if not target:
                    break
                self.fusions += ep.advance_target(self.army, self.res, target, self.reserved, self._on_a11s_fusion)
                if all(sum(1 for attacker in self.army if attacker.raw == key) >= n for key, n in target[1].items()) and not any(item not in target[1] for item in self.reserved):
                    if ep.can_pay(self.res, [target]):
                        self.fusions += ep.apply_steps(self.army, self.res, [target], self._on_a11s_fusion)
                        self.high_made += 1
                        self.reserved = {}
                        continue
                    self.reserve = target[3]
                elif ep.TARGET_WOOD_RESERVE:
                    self.reserve = target[3]
                break
        order = ep.GAMBLE_ORDER
        if ep.PLAN:
            planned = ep.pick_target(self.army, ep.prospective_levels(self.have_r00h))
            if planned and any(item in ('h05X', 'h05Y') for item in planned[1]) and 'h06D' in ep.GAMBLE_ORDER:
                order = tuple(item for item in ('h06D',) + ep.GAMBLE_ORDER if item in set(ep.GAMBLE_ORDER))
                seen = set()
                order = tuple(item for item in order if not (item in seen or seen.add(item)))
        for kind in order:
            gold_cost, wood_cost, fn = {
                'h06D': (ep.HIGHU_GOLD, ep.HIGHU_WOOD, ep.highunit_gamble),
                'h069': (ep.ABSALOM_GOLD, ep.ABSALOM_WOOD, ep.absalom_gamble),
                'h06C': (ep.MID_GOLD, ep.MID_WOOD, ep.mid_gamble),
            }[kind]
            while self.res['gold'] >= gold_cost and self.res['wood'] - self.reserve >= wood_cost:
                self.res['gold'] -= gold_cost
                self.res['wood'] -= wood_cost
                self.gambles[kind] = self.gambles.get(kind, 0) + 1
                unit = fn(self.rng)
                if unit:
                    self.army.append(ep.make_attacker(unit))

    def result(self):
        win = (not self.lost) and self.r >= self.end_round
        # ucz_map is the map's literal check (uBt :71648 tests qp==0) and ucz_strict is
        # win and line count 0. qp is written only when round 65 is reached (:62327
        # `if ffo==65 then` / :62332 `set qp[t0o]=iv[t0o]`) and keeps its reset default 0
        # otherwise, so on difficulties whose clear round precedes 65 - easy ends entering 41
        # (:5004 "41라운드 진입시 클리어합니다.") and normal entering 51 (:5017 "50라운드 센고쿠
        # 처치시 클리어합니다.") - ucz_map is true for every winner and carries no information;
        # ucz_strict is the meaningful number there. Neither flag decides the win: `win` above
        # does, and the map's own unit-count-0 lines are a post-clear display and an extra berry
        # (:71649 congratulation, :56385 `if Lp==6 and qp[O9o]==0 then`).
        return ep.EpisodeResult(
            self.seed,
            win,
            self.r,
            len(self.line),
            self.deaths,
            win and unit_count_zero_map(self.qp),
            win and len(self.line) == 0,
            self.max_count,
            [attacker.raw for attacker in self.army],
            self.res['gold'],
            self.res['wood'],
            self.fusions,
            self.procs[0],
            self.researched,
            self.high_made,
            self.research_gold[0],
            {key: value for key, value in self.levels.items() if value != UP.start_levels().get(key, 0)},
            self.boss_timeout,
            self.difficulty.name,
            {
                'ships_sold': self.ships_sold,
                'selects_used': self.selects_used,
                'otama_wood': self.otama_wood,
                'outs': self.outs,
                'gambles': self.gambles,
                'boss_left': self.boss_left,
                'story_done': self.story_done,
                'story_damage': self.story_damage,
                'story_rewards': self.story_rewards,
                'fidelity': self.config.provenance(),
                'dwt': self.dwt_bought,
                'specials': self.specials_got,
                'uncommons': self.uncommons_got,
            },
        )


# h0BU 환전소 spells: ability -> (콤푸 cost, handler). Sources: Kdt(12,...) :83323-:83329.
EXCHANGE = {'A0CI': (1, 'Vio'), 'A0EZ': (3, 'ico'), 'A0DB': (3, 'Eco'), 'A0IY': (5, 'pco'), 'A0JR': (2, 'qio'),
           'A0BV': (6, 'kco'), 'A0MA': (20, 'sco')}  # A0BV 유니크 아이템 발굴; A0MA 랜덤유닛 (dx)
