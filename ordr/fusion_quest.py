"""Post-조합 (fusion) quest grants, the mco 항법 timeout and the UBAN 변질모드 ban table.

All citations are lines of `waves/ordr-2331-rules/unpack/war3map-recovered.j`.

QI -- the trigger `set QI=CreateTrigger()` (:78809) gets exactly two conditions:
  - `call TriggerAddCondition(QI,Condition(Lst))` :83017 with `Lst=xWo` (:80550, :77014-:77068),
  - `call TriggerAddCondition(QI,Condition(Zxt))` :83322 with `Zxt=Pco` (:80608, :24486-:24500).
`l0t` (:4332-:4352) creates the recipe outputs into group `vI` via `iBo` (`kdo` tk,3 at :4299-:4321) and then
calls `TriggerEvaluate(QI)` at :4351.  xWo reads `FirstOfGroup(vI)` -- one unit per fusion -- and increments
exactly one per-player counter out of Uv/dp/Dp/tv/sv/Bp/fp/Hp/bp (:77021-:77065; the nine are declared
:600-:631 and never reset or decremented).  Pco then pays e0IX (`yEt`) units: return unless
`Av[p]` is 1 or 3 and `GetUnitPointValue(out) > 100` (:24488-:24493); one unit, and a second one only when
`Av[p]==1` (:24494-:24498).  The counters are also the input of the one-time retro grant `pPo`
(:5679-:5685): `yEt(p, Uv+dp+Dp+tv+sv+Bp+fp+Hp+bp)`.

mco -- the 항법 timeout (:62207-:62221).  `o0o` (:62226) runs at `Dk==24`:
`if (not Wv[t0o]) and CO[t0o] then call mco(t0o)` (:62238-:62240).  mco sets `Av[p]=1` (일석이조),
calls `pPo(p)` (the retro counter grant), writes the selection UI and sets `Wv[p]=true`.  Wv is set only by
`UPo`/`PPo`/... selections, and CO is the connected-player flag, so a player who has not picked a 항법 by the
end of round 24 (the `ffo==24` round-end branch, i.e. `env.r == 25`) is defaulted to 일석이조.

UBAN -- FK `UBAN` (`$5542414e`) check handler is `Qst` = `Wxo` (:80528, :82911-:82915):
`if frF(Player(lj),aj) then ... set yj=2` (:32690-:32698), i.e. a UBAN requirement fails for the recipe's
`sk` unit type when that unit is banned.  `frF` (:32687-:32689) is `(not RLt(p,id)) and mLt(p,id)`; `RLt`/
`mLt` read the allow table `a` and the ban table `l` with key `-1` (global) or the player id (:32681-:32686).
The script writes `a` nowhere, so the allow half is always false (never allow-listed); the only writer of `l`
is `pit` (:64593-:64597): `SaveBoolean(l,-1,GetUnitTypeId(GetEnumUnit()),true)`, plus a black tint and
A908.  `pit` is the ForGroup code `QT` (:79052) used by `cit` (:38141-:38211, bound `DNt` :80669 and
`TriggerAddCondition(aF,Condition(DNt))` :83502).  `aF` is evaluated only under 변질모드:
`if rp[1] then ... call TriggerEvaluate(aF)` (:5168-:5172), and `rp[*]` is forced false when `Lp<4`
(:5161-:5167), so the ban mode cannot be active on EASY..HARD.  `cit` draws its ban list from four unit
arrays: 8 from CS, 3 from Dx, 1 from NF, 2 from vW (:38153-:38203) = 14 unit types, each drawn with the
map's shared `Mto`.  The ban table is global (key -1), so it blocks the unit type for every player.

Not modelled here: the identity of the 14 drawn types (their pools are filled by other map systems and the
draw is on the shared RNG stream); what is modelled is the ban *table* contract -- 14 global unit types,
and UBAN fails for a banned `sk` type.
"""
from __future__ import annotations

from ordr.fusion_counters import AV, COUNTERS, pco_grant

MCO_ROUND = 24          # o0o :62226 `if ffo==24 then`
MCO_NAVIGATION = '일석이조'  # mco :62213 `set Av[Lco]=1`, :62219 `set Fv[Lco]="일석이조"`
MCO_AV = 1
BAN_DRAW = (('CS', 8), ('Dx', 3), ('NF', 1), ('vW', 2))  # cit :38143-:38146, loops :38153-:38203
BAN_UNIT_TYPES = sum(n for _pool, n in BAN_DRAW)        # 14
BAN_MIN_DIFFICULTY = 4   # :5163 `if Lp<4 then` clears rp[*]
BAN_TINT_RGBA = (15, 15, 15, 35)  # pit :64595 SetUnitVertexColorBJ(...,15.,15.,15.,35.)
BAN_ABILITY = 'A908'             # pit :64596 $41393038

CITATIONS = {
    'QI_conditions': ('call TriggerAddCondition(QI,Condition(Lst))',
                      'call TriggerAddCondition(QI,Condition(Zxt))'),
    'QI_fire': 'call TriggerEvaluate(QI)',
    'xWo_first_of_group': 'local unit oWo=FirstOfGroup(vI)',
    'Pco_gate': 'if GetUnitPointValue(FirstOfGroup(vI))<=$64 then',
    'Pco_second': 'if Av[cco]==1 then',
    'pPo_retro': 'local integer APo=Uv[WPo]+dp[WPo]+Dp[WPo]+tv[WPo]+sv[WPo]+Bp[WPo]+fp[WPo]+Hp[WPo]+bp[WPo]',
    'mco_round': 'elseif ffo==24 then',
    'mco_guard': 'if (not Wv[t0o])and CO[t0o]then',
    'mco_sets_av': 'set Av[Lco]=1',
    'mco_pPo': 'call pPo(Lco)',
    'UBAN_handler': 'function Wxo takes nothing returns nothing',
    'UBAN_fail': 'if frF(xxo,Nxo) then',
    'frF': 'return (not RLt(drF,qrF))and mLt(drF,qrF)',
    'ban_writer': 'call SaveBoolean(l,-1,GetUnitTypeId(GetEnumUnit()),true)',
    'ban_draw': 'call ForGroup(cO[ift],Lft)',
    'ban_mode_eval': 'call TriggerEvaluate(aF)',
    'ban_mode_lp_gate': 'if Lp<4 then',
}


def counter_total(counters) -> int:
    """pPo :5680 APo: the sum of the nine QI counters."""
    if isinstance(counters, dict):
        return sum(int(counters.get(name, 0)) for name in COUNTERS)
    return int(counters)


def pco_units(av, point_value) -> int:
    """Pco :24488-:24499: e0IX units paid for one fusion result."""
    return pco_grant(av, point_value)


def qi_grant(navigation, point_value, counters=None) -> dict:
    """The QI chain's unit grant for one fusion result (xWo then Pco).

    `navigation` is the map's Fv/Av selection name (or None before any 항법 is chosen); `point_value` is
    the result unit's `upoi`.  xWo's counter write is not a unit grant; it only matters for `pPo` and for
    the Pco `Av` branch.  Returns the number of e0IX units the map would create.
    """
    av = AV.get(navigation) if isinstance(navigation, str) else navigation
    return {'units': pco_units(av, point_value), 'av': av,
            'counter_total': counter_total(counters or 0),
            'line': 'QI :83017/:83322 -> xWo :77014 / Pco :24486'}


def mco_fires(navigation, round_no, connected=True) -> bool:
    """True when o0o would apply the mco default at this round boundary."""
    return bool(connected) and round_no >= MCO_ROUND and navigation is None


def mco_timeout(navigation, round_no, connected=True, counters=None) -> dict | None:
    """o0o Dk==24 -> mco: default Av=1 and pay pPo once.  None when the branch does not run."""
    if not mco_fires(navigation, round_no, connected):
        return None
    return {'navigation': MCO_NAVIGATION, 'av': MCO_AV, 'retro_units': counter_total(counters or 0),
            'chosen': True, 'round': MCO_ROUND,
            'line': 'o0o :62238 -> mco :62207-:62221 -> pPo :5679'}


def ban_mode_active(difficulty_lp, variant_mode) -> bool:
    """rp[1] 변질모드 can only be on when Lp>=4 (:5161-:5165) and the mode was selected."""
    return bool(variant_mode) and int(difficulty_lp) >= BAN_MIN_DIFFICULTY


def _unit_raw(value):
    """parse_recipes keeps non-UNIT requirement values as the map's 8-digit hex ($474f4c44-style); decode them."""
    if isinstance(value, str) and len(value) == 8:
        try:
            return bytes.fromhex(value).decode('latin1')
        except ValueError:
            return value
    return value


def ban_rows(recipe) -> list:
    """UBAN rows `(unit_type, count)` of a parsed recipe, decoded to a w3u rawcode."""
    return [(_unit_raw(v), n) for t, v, n in recipe['req'] if t == 'UBAN']


def uban_blocked(recipe, ban_types) -> bool:
    """True when any UBAN requirement names a globally banned unit type.

    Wxo :32693 fails the whole check (`yj=2`) on the first banned row; the recipe's other rows are irrelevant.
    `ban_types` is the global `l` table's key -1 set as produced by `pit`.
    """
    banned = set(ban_types or ())
    return any(v in banned for v, _n in ban_rows(recipe))


def recipe_available(recipe, ban_types=None) -> bool:
    """UBAN gate over an otherwise usable recipe (pass-through when no ban mode is active)."""
    return not uban_blocked(recipe, ban_types)
