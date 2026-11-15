# -*- coding: utf-8 -*-
"""Warcraft III unit orders, the map's own order inventory, and the map's round clock.

Truth split:
  * numeric order IDs and their event class  -> engine-external, jassdoc common.j (Step42)
  * every ``Issue*Order`` call in the map    -> ``war3map-recovered.j`` (parsed here, Step43)
  * per-unit ``umvs`` / ``ua1r`` / ``uacq``  -> ``war3map.w3u`` (map object data)
  * round tick values and cadence            -> ``war3map-recovered.j`` (``ROUND_CLOCK``)

Nothing here models combat or decides a player action: it is provenance for the env's
existing order surface and for the audit's residuals.
"""
from __future__ import annotations

import functools
import pathlib
import re
from collections import Counter

# jassdoc common.j EVENT_UNIT_ISSUED_* notes (fetched 2026-11-10 KST):
# https://github.com/lep/jassdoc/blob/master/common.j
ORDER_IDS = {
    'smart': 851971,          # right-click; POINT or TARGET
    'stop': 851972,           # EVENT_UNIT_ISSUED_ORDER — cancels current action
    'attack': 851983,         # EVENT_UNIT_ISSUED_TARGET_ORDER
    'move': 851986,           # EVENT_UNIT_ISSUED_POINT_ORDER
    'patrol': 851990,         # POINT or TARGET
    'holdposition': 851993,   # EVENT_UNIT_ISSUED_ORDER
}

ORDER_EVIDENCE = {
    'url': 'https://github.com/lep/jassdoc/blob/master/common.j',
    'engine_version': 'version not stated (jassdoc; comments cite patches through 3.0.0.24268)',
    'quotes': {
        'stop': 'Hold aka "holdposition", 851993 / Stop current action aka "stop", 851972',
        'move': 'Move somewhere on the map aka "move", 851986 / Right click to move somewhre aka "smart", 851971 / Patrol aka "patrol", 851990',
        'attack': 'Attack aka "attack", 851983',
    },
}

# jassdoc common.j, verbatim (fetched 2026-11-10 KST; registered in
# docs/engine-external-evidence.md Step43). These are runtime semantics, NOT map rules;
# they are recorded as the residual's engine half and are not used to relabel a family.
ACQUIRE_RANGE_EVIDENCE = {
    'url': 'https://github.com/lep/jassdoc/blob/master/common.j',
    'engine_version': 'version not stated (jassdoc; native is @patch 1.00)',
    'quote': ("Sets a unit's acquire range. This is the value that a unit uses to choose targets to "
              "engage with. Note that this is not the attack range. When acquisition range is greater "
              "than attack range, the unit will attempt to move towards acquired targets, and then attack."),
}
PROP_WINDOW_EVIDENCE = {
    'url': 'https://github.com/lep/jassdoc/blob/master/common.j',
    'engine_version': 'version not stated (jassdoc; native is @patch 1.00)',
    'quote': ("The propulsion window determines at which facing angle difference to the target command's "
              "location (move, attack, patrol, smart) a unit will begin to move if movement is required to "
              "fulfil the command, or if it will turn without movement."),
}

# Map object-data fields (not engine-external)
MAP_MOTION_FIELDS = ('umvs', 'umvt', 'umvr', 'ucol')  # world.motion_fields / war3map.w3u
MAP_ATTACK_RANGE_FIELD = 'ua1r'  # episode combat range from war3map.w3u
MAP_ACQUIRE_RANGE_FIELD = 'uacq'  # engine acquisition range stored in war3map.w3u (unused by env)

# Orders a real player can issue to an owned unit (the engine's unit-command surface).
PLAYER_ISSUABLE_ORDERS = ('move', 'stop', 'attack', 'patrol', 'smart', 'holdposition')

UNPACK = pathlib.Path(__file__).resolve().parent.parent / 'waves' / 'ordr-2331-rules' / 'unpack'
SCRIPT_NAME = 'war3map-recovered.j'


# ---------------------------------------------------------------------------
# Map-issued order inventory (war3map-recovered.j)
# ---------------------------------------------------------------------------
_CALL = re.compile(r'(Issue[A-Za-z]*Order[A-Za-z]*)\s*\(')
_FUNC = re.compile(r'^\s*function\s+(\w+)\s+takes')
_ORDER_ID_ARG = re.compile(r'OrderId\("([^"]+)"')


def _split_args(text):
    out, depth, quote, cur = [], 0, None, ''
    for ch in text:
        if quote:
            cur += ch
            if ch == quote:
                quote = None
            continue
        if ch == '"':
            quote = '"'
            cur += ch
        elif ch == '(':
            depth += 1
            cur += ch
        elif ch == ')':
            depth -= 1
            cur += ch
        elif ch == ',' and depth == 0:
            out.append(cur.strip())
            cur = ''
        else:
            cur += ch
    out.append(cur.strip())
    return out


def _normalise_order(arg):
    m = _ORDER_ID_ARG.search(arg)
    if m:
        return m.group(1)
    return arg.strip().strip('"')


@functools.lru_cache(maxsize=1)
def script_lines():
    """``war3map-recovered.j`` as a tuple of lines (1-based ``line`` = index + 1)."""
    return tuple((UNPACK / SCRIPT_NAME).read_text(encoding='utf-8', errors='replace').splitlines())


def parse_issue_order_calls(lines):
    """Every ``Issue*Order*`` call in ``lines`` with its 1-based line and enclosing function.

    ``IssuedOrderId`` is a getter, not an issue call, and is excluded. The second argument is
    normalised so both ``"move"`` and ``OrderId("move")`` become ``'move'``.
    """
    calls = []
    function = None
    for number, raw in enumerate(lines, 1):
        mf = _FUNC.match(raw)
        if mf:
            function = mf.group(1)
        for m in _CALL.finditer(raw):
            native = m.group(1)
            if native == 'IssuedOrderId':
                continue
            start, depth, quote, k = m.end(), 1, None, m.end()
            while k < len(raw) and depth:
                ch = raw[k]
                if quote:
                    if ch == quote:
                        quote = None
                elif ch == '"':
                    quote = '"'
                elif ch == '(':
                    depth += 1
                elif ch == ')':
                    depth -= 1
                k += 1
            args = _split_args(raw[start:k - 1])
            calls.append({
                'line': number,
                'function': function,
                'native': native,
                'order': _normalise_order(args[1]) if len(args) > 1 else '?',
                'text': raw.strip(),
            })
    return calls


_INVENTORY = None


def inventory():
    """Cached tuple of map-issued order calls (Step43: 571 sites, 35 distinct order names)."""
    global _INVENTORY
    if _INVENTORY is None:
        _INVENTORY = tuple(parse_issue_order_calls(script_lines()))
    return _INVENTORY


@functools.lru_cache(maxsize=1)
def summary():
    rows = inventory()
    by_name = Counter(r['order'] for r in rows)
    by_native = Counter(r['native'] for r in rows)
    control = {name: by_name.get(name, 0) for name in
               ('move', 'stop', 'attack', 'attackonce', 'patrol', 'smart', 'holdposition')}
    return {
        'total': len(rows),
        'distinct': len(by_name),
        'by_name': dict(by_name),
        'by_native': dict(by_native),
        'control': control,
        # the map itself never issues these: a player does (or the engine acquires on its own)
        'never_issued_by_map': tuple(n for n in ('patrol', 'smart') if not by_name.get(n)),
    }


def call_lines(order):
    """Sorted line numbers where the map issues ``order``."""
    return sorted(r['line'] for r in inventory() if r['order'] == order)


# ---------------------------------------------------------------------------
# The map's own clock (all cites resolve against war3map-recovered.j)
# ---------------------------------------------------------------------------
ROUND_TICK_SECONDS = 0.5          # TimerStart(Kk,.5,true,SH) :28071/:28079, Yk :18900
EARLY_TICK_ROUNDS = (1, 50)       # T0o returns outside this range (:28054)
DEFAULT_ROUND_TICKS = 35          # set Tk=35 :28078 / set uk=35 :18899
BOSS_ROUND_TICKS = 1              # set Tk=1 :28070 (rounds Dk%10==0 spawn one boss)

ROUND_CLOCK = {
    # rounds 1-50: T0o sets the tick budget and starts Kk; l0o spends it.
    'early_round_start': (
        ('T0o body', 28052, 'function T0o takes nothing returns nothing'),
        ('range guard', 28054, 'if Dk<=0 or Dk>50 then'),
        ('boss budget', 28070, 'set Tk=1'),
        ('wave budget', 28078, 'set Tk=35'),
        ('tick timer', 28079, 'call TimerStart(Kk,.5,true,SH)'),
        ('callback binding', 79525, 'set SH=function l0o'),
    ),
    'early_round_tick': (
        ('l0o body', 58273, 'function l0o takes nothing returns nothing'),
        ('last tick', 58279, 'if Tk==0 then'),
        ('pause timer', 58280, 'call PauseTimer(Kk)'),
        ('round end trigger', 58282, 'call TriggerEvaluate(nQ)'),
        ('spend a tick', 58286, 'set Tk=Tk-1'),
        ('boss spawn', 58295, 'CreateUnit(Player(6),hp[Dk],b0o,y0o,bj_UNIT_FACING)'),
        ('wave spawn', 58316, 'CreateUnit(Player(6),mv[Dk],b0o,y0o,bj_UNIT_FACING)'),
        ('early wave pathing off', 58317, 'call SetUnitPathing(w0o,false)'),
        ('tick end', 58329, 'call TriggerEvaluate(WQ)'),
    ),
    # rounds 51-65: L0o/uk/nH is a second, independent tick system.
    'late_round_start': (
        ('L0o body', 18879, 'function L0o takes nothing returns nothing'),
        ('range guard', 18881, 'if Dk<=50 then'),
        ('late boss flag', 18896, 'if ModuloInteger(Dk,5)==0 and Dk>50 then'),
        ('late budget', 18899, 'set uk=35'),
        ('late tick timer', 18900, 'call TimerStart(Yk,.5,true,nH)'),
        ('callback binding', 79523, 'set nH=function g0o'),
    ),
    'late_round_tick': (
        ('g0o body', 52212, 'function g0o takes nothing returns nothing'),
        ('last tick', 52218, 'if uk==0 then'),
        ('round end trigger', 52221, 'call TriggerEvaluate(nQ)'),
        ('spend a tick', 52229, 'set uk=uk-1'),
        ('enrage wave', 52274, 'if Xk==15 and gk<=4 then'),
        ('enrage order', 52287, 'call IssueImmediateOrder(r0o,"berserk")'),
        ('tick end', 52306, 'call TriggerEvaluate(WQ)'),
    ),
    # the only script-level round scheduler: e9o .5s -> H0o, which starts a round when lk==0.
    'round_scheduler': (
        ('scheduler body', 14324, 'function H0o takes nothing returns nothing'),
        ('busy guard', 14325, 'if lk>0 then'),
        ('next round number', 14329, 'set Dk=wk'),
        ('start conditions', 14331, 'call TriggerEvaluate(bk)'),
        ('timer action', 36587, 'call TriggerAddAction(e9o,tw)'),
        ('timer event', 36588, 'call TriggerRegisterTimerEvent(e9o,.5,true)'),
        ('action binding', 79253, 'set tw=function H0o'),
    ),
    # round-start bonus body n0o, run from three places.
    'round_start_bonus': (
        ('n0o body', 29287, 'function n0o takes nothing returns nothing'),
        ('direct call', 29348, 'call n0o()'),
        ('disable one-shot', 29349, 'call DisableTrigger(Rk)'),
        ('Rk action', 16551, 'call TriggerAddAction(Rk,jH)'),
        ('Rk timer', 16553, 'call TriggerRegisterTimerEvent(Rk,.5,true)'),
        ('jH binding', 79521, 'set jH=function n0o'),
        ('WQ condition', 84039, 'call TriggerAddCondition(WQ,Condition(jH))'),
        ('nQ enables Rk', 80835, 'set Ivt=function s0o'),
        ('s0o enables Rk', 69246, 'call EnableTrigger(Rk)'),
    ),
    # player input is an engine event, not a script tick: casts dispatch at SPELL_EFFECT.
    'player_input_timing': (
        ('spell event registration', 85466, 'call TriggerRegisterAnyUnitEventBJ(mdt,EVENT_PLAYER_UNIT_SPELL_EFFECT)'),
        ('cast dispatcher', 53120, 'function gdt takes nothing returns boolean'),
        ('ability table', 53121, 'call TriggerEvaluate(LoadTriggerHandle(RF,12,GetSpellAbilityId()))'),
        ('stop read', 6050, 'if GetIssuedOrderId()==OrderId("stop") then'),
        ('smart read', 6053, 'if GetIssuedOrderId()==OrderId("smart") then'),
        ('issued-order listener', 7869, 'EVENT_UNIT_ISSUED_ORDER,Condition(ed),5'),
    ),
}


def clock_citation_failures(lines=None):
    """Every ROUND_CLOCK cite whose expected text is missing from the cited line."""
    lines = script_lines() if lines is None else lines
    failures = []
    for group, cites in ROUND_CLOCK.items():
        for label, number, expected in cites:
            actual = lines[number - 1] if 0 < number <= len(lines) else ''
            if expected not in actual:
                failures.append({'group': group, 'label': label, 'line': number,
                                 'expected': expected, 'actual': actual})
    return failures


def round_ticks(round_number):
    """Spawn ticks the map spends on ``round_number``.

    Rounds 1-50 use Tk/Kk: 35 ticks, or 1 on a boss round (Dk%10==0) so exactly one boss spawns.
    Rounds 51+ use uk/Yk: 35 ticks (a late boss is one extra spawn inside the first tick). Past the
    mv/hp tables the tick budget is unchanged; only the spawned unit type id has no entry.
    """
    if round_number <= 0:
        raise ValueError('round_number must be > 0')
    if round_number <= EARLY_TICK_ROUNDS[1]:
        return BOSS_ROUND_TICKS if round_number % 10 == 0 else DEFAULT_ROUND_TICKS
    return DEFAULT_ROUND_TICKS


def round_spawn_seconds(round_number):
    """Script-visible spawn phase length: ticks * 0.5 s (the next round waits for lk to drop)."""
    return round_ticks(round_number) * ROUND_TICK_SECONDS


# ---------------------------------------------------------------------------
# Movement / pathing facts the map itself states
# ---------------------------------------------------------------------------
MAP_PATHING = {
    'early_wave_pathing_off': (58317, 'call SetUnitPathing(w0o,false)'),
    'late_wave_pathing': 'not disabled: g0o creates units at :52265/:52277 with no SetUnitPathing',
    'lane_move_orders': 'IssuePointOrder(GetTriggerUnit(),"move",...) per loop rect, e.g. LGt :19088',
    'every_move_site': 33,
    'engine_pathing': 'SetUnitPathing has no documented semantics in jassdoc common.j (signature only); '
                      'no Reforged navmesh/collision source is registered, so engine pathing stays uncited.',
}
