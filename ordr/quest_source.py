"""Step 25: source quest assignment model (pure). Written test-first (tests/test_quest_source.py RED before this body).

Source (ORDR_S2_2.331[R].w3x recovered J, sha d79290d3...):
- pool es[]: A5t :4936.. pushes Q000..Q017 (18 codes, ascending) into es[0..17], Ts=18.
- x5t :4898: Q=Ts-1; I=Mto(0,Q); code=es[I]; es[I]=es[Q]; Ts-- (swap-remove, no duplicates); Dgo(code, player, slot).
- t5t :4906: slots 0,1,2 in order; A5t :5193 calls t5t for Player(0..3) in order (all 4, unconditional).
- Dgo :4888: BA[p*3+slot]=code, dA[..]=false (not done), executes registration trigger (HA, code).
- B1t :6636 (sync 'QUST_INDX' :83982, payload = slot 0..2): rejected if Dk>=10 or qA[p] (one use per PLAYER total)
  or dA[slot] (completed) or BA[slot]==0. Draws V=Mto(0,Ts-1) from the pool FIRST, swap-removes it, THEN pushes the
  old code back (es[Ts]=old; Ts++), sets qA[p]=true, Dgo(new). No cost. Old quest flags are not cleared, but every
  completion handler checks opo(code,p,slot) = BA[p*3+slot]==code, so the replaced quest can no longer complete.
- Counters (Wo, LE, rE-RE, UE, qt) are game-cumulative (reset only at init, e.g. Wo :57284); not reset on assignment.
- Mto :4111 / yto :4470 share ONE map LCG state OI (global :267, seeded once by native GetRandomInt(1,1000000) when 0;
  OI=ModuloInteger(69069*OI+1, 2^31-1)). Step 26: QuestState draws from an INJECTED shared state (the env's yto_state
  RollState, also used by combat yto rolls), not its own domain. The Step 25 separate quest RNG was a quality defect.
  Not claimed: whole-engine call-order reproduction (other env draws still use python random; see step26 source RNG map).
  Mto real arithmetic uses python double (JASS real precision not emulated - assumption, same as combat.rolled_factor).
"""
POOL = tuple('Q%03d' % i for i in range(18))

# Dgo :4888 TriggerExecute(HA, code) -> assign body per quest (HA :83362-:83449).
# Each body: slot_index[p]=aA; open[p]=true; UI*; first-time once_flag -> TriggerAddCondition|JcF.
# UI frame updates are cosmetic (skipped in env). Listener attach is modelled as a once-set.
ASSIGN_BODIES = {
    # code: fn, 0-based function line, once_flag global, listener=(kind, target, cond_or_cb)
    'Q000': {'fn': 'OkF', 'line': 23438, 'once_flag': 'DE', 'listener': ('TriggerAddCondition', 'sQ', 'Gd'), 'name': '고고학자'},
    'Q001': {'fn': 'okF', 'line': 63262, 'once_flag': 'bE', 'listener': ('JcF', '$65303138', 'md'), 'name': '오늘만산다'},  # e018
    'Q002': {'fn': 'sIo', 'line': 69537, 'once_flag': 'px', 'listener': ('TriggerAddCondition', 'yk', 'Lw'), 'name': '목재수집'},
    'Q003': {'fn': 'Oro', 'line': 23695, 'once_flag': 'jA', 'listener': ('TriggerAddCondition', 'pQ', 'ml'), 'name': '도박중독'},
    'Q004': {'fn': 'kLo', 'line': 56651, 'once_flag': 'aW', 'listener': ('TriggerAddCondition', 'pQ', 'Al'), 'name': '도박실패(하급)'},
    'Q005': {'fn': 'NXo', 'line': 21537, 'once_flag': 'rA', 'listener': ('TriggerAddCondition', 'pQ', 'el'), 'name': '도박실패(중급)'},
    'Q006': {'fn': 'jso', 'line': 56089, 'once_flag': 'cx', 'listener': ('TriggerAddCondition', 'pQ', 'rw'), 'name': '도박실패(고급)'},
    'Q007': {'fn': 'UGo', 'line': 29615, 'once_flag': 'pA', 'listener': ('TriggerAddCondition', 'qF', 'cl'), 'name': 'MVP 선정'},
    'Q008': {'fn': 'RWF', 'line': 26503, 'once_flag': 'hS', 'listener': ('TriggerAddCondition', 'QI', 'aB'), 'name': '유닛조합(초월)'},
    'Q009': {'fn': 'jAo', 'line': 55682, 'once_flag': 'lx', 'listener': ('TriggerAddCondition', 'QI', 'lw'), 'name': '유닛조합(불멸)'},
    'Q010': {'fn': 'pHt', 'line': 64110, 'once_flag': 'WF', 'listener': ('TriggerAddCondition', 'QI', 'jb'), 'name': '유닛조합(영원)'},
    'Q011': {'fn': 'DUo', 'line': 9467, 'once_flag': 'OW', 'listener': ('TriggerAddCondition', 'QI', 'bD'), 'name': '유닛조합(제한)'},
    'Q012': {'fn': 'IAo', 'line': 15589, 'once_flag': 'Kx', 'listener': ('TriggerAddCondition', 'QI', 'Dw'), 'name': '유닛조합(왜곡)'},
    'Q013': {'fn': 'ypo', 'line': 78572, 'once_flag': 'IN', 'listener': ('TriggerAddCondition', 'QI', 'Vw'), 'name': '유닛조합(아이템)'},
    'Q014': {'fn': 'xVo', 'line': 77003, 'once_flag': 'Gj', 'listener': ('TriggerAddCondition', 'OQ', 'DV'), 'name': '콰트로'},
    'Q015': {'fn': 'hjF', 'line': 54101, 'once_flag': 'OE', 'listener': ('TriggerAddCondition', 'OQ', 'Ud'), 'name': '트리플'},
    'Q016': {'fn': 'Edo', 'line': 10498, 'once_flag': 'xk', 'listener': ('TriggerAddCondition', 'yk', 'oH'), 'name': '리사이클'},
    'Q017': {'fn': 'Opo', 'line': 23571, 'once_flag': 'fx', 'listener': ('TriggerAddCondition', 'QI', 'aw'), 'name': '유닛조합(신비)'},
}
from typing import Callable, Optional

from ordr.combat import ROLL_MODULUS as LCG_MOD, RollState


class InvalidSimulation(RuntimeError):
    """Simulator-contract failure (step 28): a shared-OI draw left the range the map formula assumes. NOT a game
    rejection, truncation, policy loss or defeat; the env instance is dead afterwards."""


class GuardedRollState(RollState):
    """Shared OI advanced by the map's own expression, with the engine arithmetic pinned.

    ModuloInteger is Blizzard.j's `dividend - (dividend/divisor)*divisor` followed by
    `if (modulus < 0) then set modulus = modulus + divisor`, with JASS integer division truncating
    toward zero. For the map's positive divisor $7fffffff that guard makes the remainder
    non-negative, so :4117 can never leave OI outside [0, 2^31-1) and :4111 can never return a value
    below its requested range. (A brief recorded "negative OI, Mto(1,100)=-46"; that was a simulator
    defect - float division in combat.modulo_integer - now corrected, not map behaviour.)

    The guard therefore stays a contract check on the arithmetic: a value outside [0, 2^31-1) means
    modulo_integer or jass_int is wrong, never that the game produced it.
    """
    def step(self):
        v = super().step()
        if not (0 <= v < LCG_MOD):
            raise InvalidSimulation(f'shared OI outside [0, 2^31-1): {v}')
        return v
# code -> (name, completion handler line, env model)
SOURCE_QUESTS = {
    'Q000': ('고고학자', 64634, 'modelled'),  # pkF :64637 hv>=2 -> NkF :64627 e018 x2 + wisp x1, one-shot
    'Q001': ('오늘만산다', 51989, 'modelled'),        # fjF: qt>=11 and Dk<15 -> e018 x3
    'Q002': ('목재수집', 24937, 'modelled'),  # QIo :24937 EJ>=9 -> Z6F lumber 3, one-shot; assignment t5t :4906 / Dgo :4889
    'Q003': ('도박중독', 64963, 'modelled'),  # pro :64964 PE/rE/EE >=4 each -> XEt(2) e018 x2, one-shot
    'Q004': ('도박실패(하급)', 22502, 'modelled'),   # LE>=4 -> XEt 1 e017 안흔함위습 (:22507)
    'Q005': ('도박실패(중급)', 69784, 'modelled'),   # rE-RE>=4 -> FXo A09C +1 level (:69795)
    'Q006': ('도박실패(고급)', 74361, 'modelled'),   # UE>=4 -> XEt 1 e019 희귀위습 (:74365)
    'Q007': ('MVP 선정', 27392, 'modelled'),  # SGo :27392 Xv[p]>=4 (story clears) -> e018 x1 (:27397)
    'Q008': ('유닛조합(초월)', 13879, 'modelled'),
    'Q009': ('유닛조합(불멸)', 73538, 'modelled'),
    'Q010': ('유닛조합(영원)', 32013, 'modelled'),
    'Q011': ('유닛조합(제한)', 78235, 'modelled'),
    'Q012': ('유닛조합(왜곡)', 11741, 'modelled'),
    'Q013': ('유닛조합(아이템)', 18742, 'modelled'),
    'Q014': ('콰트로', 16045, 'modelled'),   # IVo :16048 Ev>=4 -> 로얄로더 2 + A0C0 level 2 (:16038)
    'Q015': ('트리플', 30403, 'modelled'),   # UjF :30406 Ev>=3 -> 특성포인트 1 (:30411)
    'Q016': ('리사이클', 8656, 'modelled'),           # Cdo at round end: Wo>=9 -> e018 x2
    'Q017': ('유닛조합(신비)', 64849, 'modelled'),
}
# source code -> legacy env QUEST_SPECS key (legacy keys Q001/Q002/Q003 are known-wrong labels for Q011/Q012/Q013)
COMBO_LEGACY_KEY = {'Q011': 'Q001', 'Q012': 'Q002', 'Q013': 'Q003', 'Q017': 'Q017', 'Q008': 'Q008', 'Q009': 'Q009', 'Q010': 'Q010'}
SWAP_DEADLINE = 10  # B1t: Dk>=10 rejected


def mto_value(oi, lo, hi):
    """Mto :4111 result for an already-advanced OI: R2I(OI/(2^31-1)*(|hi-lo|+1)) + min(lo,hi).

    R2I(OI/$7fffffff) is genuine real division and stays float. With ModuloInteger fixed to the
    engine's guarded remainder, oi is in [0, $7fffffff), so the product is inside [0, |hi-lo|+1) and
    the truncation lands in [min(lo,hi), max(lo,hi)].
    """
    return int(oi / LCG_MOD * (abs(hi - lo) + 1)) + min(lo, hi)


def mto(roll, lo, hi):
    """Mto(:4111) for the already-advanced shared OI: one step, then the cited real expression."""
    oi = roll.step()
    return mto_value(oi, lo, hi)


class SourceDraw:
    """Autonomous draw adapter: randint = source Mto on the shared OI; choice = PlaceRandomUnit (engine native unit-pool
    RNG, weights not in the J) stood in by the env python rng. Only for handlers whose Mto/PlaceRandomUnit split is cited."""
    def __init__(self, roll, native):
        self.roll, self.native = roll, native

    def randint(self, lo, hi):
        return mto(self.roll, lo, hi)

    def choice(self, seq):
        return self.native.choice(seq)


class QuestState:
    def __init__(self, roll, players=4, on_assign: Optional[Callable[[str, int, int], None]] = None):
        self.roll = roll  # shared OI state (injected); no own RNG
        self.es = list(POOL)
        self.ba = {}
        self.done = {}
        self.swap_used = {p: False for p in range(players)}
        self.on_assign = on_assign  # Dgo :4889 side effects; must be set BEFORE deal (t5t/x5t call Dgo)
        for p in range(players):          # A5t :5193 order
            for s in range(3):            # t5t :4906 order
                self._dgo(self._draw(), p, s)

    def _draw(self):
        """x5t :4900 — Mto(0, Ts-1) then es[I5t] with swap-remove.

        Mto lands inside [0, Ts-1] once ModuloInteger is the engine's guarded remainder, so the index
        is always a live pool slot. The out-of-range branch is kept as a contract check for fixtures
        that inject a raw roll: it resolves the draw to no quest code instead of raising.
        """
        q = len(self.es) - 1
        i = mto(self.roll, 0, q)
        code = self.es[i] if 0 <= i <= q else None
        if 0 <= i <= q:
            self.es[i] = self.es[q]
            self.es.pop()
        return code

    def _dgo(self, code, p, s):
        self.ba[(p, s)] = code
        self.done[(p, s)] = code is None
        if code is not None and self.on_assign is not None:
            self.on_assign(code, p, s)

    def slots(self, p=0):
        return [self.ba[(p, s)] for s in range(3)]

    def can_swap(self, slot, rnd, p=0):
        return (isinstance(slot, int) and 0 <= slot < 3 and rnd < SWAP_DEADLINE and not self.swap_used[p]
                and not self.done[(p, slot)] and bool(self.ba.get((p, slot))))

    def swap(self, slot, rnd, p=0):
        if not self.can_swap(slot, rnd, p):
            return False
        old = self.ba[(p, slot)]
        new = self._draw()
        self.es.append(old)
        self.swap_used[p] = True
        self._dgo(new, p, slot)
        return True

    def slot_of(self, code, p=0):
        return next((s for s in range(3) if self.ba[(p, s)] == code), None)

    def complete(self, code, p=0):
        s = self.slot_of(code, p)
        if s is None or self.done[(p, s)]:
            return False
        self.done[(p, s)] = True
        return True
