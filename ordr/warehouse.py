"""창고 (warehouse) rules: the Pho 자동꺼내기 toggle gate and the A07Y/A0TJ branches.

Citations are `waves/ordr-2331-rules/unpack/war3map-recovered.j` lines.

Pho (:24505-:24527) -- the 자동꺼내기 toggle.  It is registered as a unit-type callback for h06J:
`call Kdt(10,$6530464a,bpt)` :83997 with `set bpt=function Pho` :80819, and mode 10 is dispatched by `Xdt`
(:33229-:33236) from a trigger on `EVENT_PLAYER_UNIT_SELECTED` (:85444-:85449).  The map creates the h06J
selector at the centre of `MW[player]` (:10665).  Pho's own gate is a rectangle test:
`local rect hho=MW[Uho]` and `if GetRectMinX(hho)>iho or iho>GetRectMaxX(hho) or GetRectMinY(hho)>cho or
cho>GetRectMaxY(hho) then return` (:24508-:24515) -- i.e. the selected unit must be inside the player's MW
switch rect.  `MW[]` is assigned in `yio` (:85927-:85930) from Ri/Xi/gi/Zi (:81235-:81238).  On success it
flips `Ao[player]` (:24516), plays death/stand on the unit, and prints 자동꺼내기 OFF/ON (:24518-:24524).
`Ao[p]` starts false; every common-creating site stamps A0TJ when Ao is true, else A07Y (e.g. :8153-:8157,
:22453-:22456).

A07Y/A0TJ (:83552-:83553 register mode 12 = unit casts ability):
  - `Kdt(12,$41303759,ZWt)` with `ZWt=function WNF` (:80710) -> A07Y cast = WNF (:32072-:32091).
    `if IsUnitType(GetTriggerUnit(),UNIT_TYPE_UNDEAD) then aPt(p,type); FtF(unit, uW[p].x, uW[p].y-225);
    UnitAddAbility(A0TJ); UnitRemoveAbility(GetSpellAbilityId())` (:32077-:32083); `else
    FtF(unit, GetRectCenterX(eW[p]), GetRectCenterY(eW[p]))` (:32084-:32086).  Both branches then issue
    "holdposition" and deselect (:32087-:32090).  Only the undead branch swaps abilities.
  - `Kdt(12,$4130544a,uWt)` with `uWt=function jNF` (:80711) -> A0TJ cast = jNF (:55750-:55767), and it acts
    ONLY on undead: store at `(ko, GetRectCenterY(uW[p]))` (no -225), add A07Y, remove the cast ability,
    holdposition, deselect.
`uW[]` (gh/Zh/uh/Yh :81197-:81200) is the storage pen; `eW[]` (Wc/Ac/pc/vc :81284, :81313-:81315) is the
non-undead exterior drop rect.  Both are per player slot.
"""
from __future__ import annotations

WH_SELECT_UNIT = 'h06J'       # Kdt(10,$6530464a,bpt) :83997
AUTO_TAKE_ABILITY = 'A07Y'    # $41303759 : add when Ao[p] is false
STORE_ABILITY = 'A0TJ'        # $4130544a : add when Ao[p] is true
STORE_DY = -225.0             # WNF undead sink :32080 `GetRectCenterY(uW[INF])-225.`
HOLD_ORDER = 'holdposition'   # :32087 / :55762

MW_SWITCH = {  # Ri :81235, Xi :81236, gi :81237, Zi :81238
    0: (-5216.0, 2848.0, -4960.0, 3136.0),
    1: (800.0, 2848.0, 1056.0, 3136.0),
    2: (-5216.0, -2272.0, -4960.0, -1984.0),
    3: (800.0, -2272.0, 1056.0, -1984.0),
}
WH_PEN = {  # uW[0..3] = gh :81197, Zh :81198, uh :81199, Yh :81200
    0: (-4832.0, 3168.0, -4704.0, 3296.0),
    1: (1184.0, 3168.0, 1312.0, 3296.0),
    2: (-4832.0, -1952.0, -4704.0, -1824.0),
    3: (1184.0, -1952.0, 1312.0, -1824.0),
}
EW_EXTERIOR = {  # eW[0]=Wc :81284, eW[1]=Ac :81313, eW[2]=pc :81314, eW[3]=vc :81315
    0: (5632.0, 3200.0, 6656.0, 4224.0),
    1: (6912.0, 3200.0, 7936.0, 4224.0),
    2: (5632.0, 1920.0, 6656.0, 2944.0),
    3: (6912.0, 1920.0, 7936.0, 2944.0),
}

CITATIONS = {
    'pho': 'function Pho takes nothing returns nothing',
    'pho_registration': 'call Kdt(10,$6530464a,bpt)',
    'pho_gate': 'if GetRectMinX(hho)>iho or iho>GetRectMaxX(hho) or GetRectMinY(hho)>cho or cho>GetRectMaxY(hho) then',
    'pho_toggle': 'set Ao[Uho]=not Ao[Uho]',
    'mw_assign': 'set MW[0]=Ri',
    'a07y_registration': 'call Kdt(12,$41303759,ZWt)',
    'a0tj_registration': 'call Kdt(12,$4130544a,uWt)',
    'wnf_undead': 'if IsUnitType(GetTriggerUnit(),UNIT_TYPE_UNDEAD) then',
    'wnf_else': 'call FtF(GetTriggerUnit(),GetRectCenterX(eW[INF]),GetRectCenterY(eW[INF]))',
    'wnf_add_a0tj': 'call UnitAddAbility(GetTriggerUnit(),$4130544a)',
    'jnf_guard': 'if IsUnitType(GetTriggerUnit(),UNIT_TYPE_UNDEAD) then',
    'jnf_add_a07y': 'call UnitAddAbility(GetTriggerUnit(),$41303759)',
}


def rect_center(rect) -> tuple:
    return ((rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0)


def pho_gate(player_id: int, xy, selected_raw: str = WH_SELECT_UNIT) -> dict:
    """Admission for Pho :24505: the selected unit is h06J and lies inside MW[player] (:24511)."""
    rect = MW_SWITCH.get(int(player_id))
    if rect is None:
        return {'allowed': False, 'reason': 'unknown_player'}
    if selected_raw != WH_SELECT_UNIT:
        return {'allowed': False, 'reason': 'not_switch_unit'}
    x, y = float(xy[0]), float(xy[1])
    inside = rect[0] <= x <= rect[2] and rect[1] <= y <= rect[3]
    return {'allowed': bool(inside), 'reason': 'in_mw_rect' if inside else 'outside_mw_rect'}


def pho_toggle(ao: bool, player_id: int = 0, xy=None, selected_raw: str = WH_SELECT_UNIT) -> dict:
    """Full Pho decision + the Ao flip.  `ao_after` is the new Ao[p] when accepted."""
    gate = pho_gate(player_id, xy, selected_raw) if xy is not None else {
        'allowed': selected_raw == WH_SELECT_UNIT,
        'reason': 'toggled' if selected_raw == WH_SELECT_UNIT else 'not_switch_unit'}
    if not gate['allowed']:
        return {'allowed': False, 'reason': gate['reason'], 'ao_before': bool(ao), 'ao_after': bool(ao)}
    new = not bool(ao)
    return {'allowed': True, 'reason': 'toggled', 'ao_before': bool(ao), 'ao_after': new,
            'message': '자동꺼내기 OFF' if new else '자동꺼내기 ON',
            'animation': 'death' if new else 'stand', 'line': 'Pho :24516-:24524'}


def wnf_branch(player_id: int, undead: bool) -> dict:
    """A07Y cast = WNF :32072-:32091.  Undead -> pen + A0TJ swap; non-undead -> eW exterior centre."""
    pid = int(player_id)
    if undead:
        x, y = rect_center(WH_PEN[pid])
        return {'branch': 'undead_store', 'destination': (x, y + STORE_DY),
                'add_ability': STORE_ABILITY, 'remove_cast_ability': True, 'order': HOLD_ORDER,
                'deselect': True, 'line': 'WNF :32077-:32083'}
    x, y = rect_center(EW_EXTERIOR[pid])
    return {'branch': 'non_undead_exterior', 'destination': (x, y),
            'add_ability': None, 'remove_cast_ability': False, 'order': HOLD_ORDER,
            'deselect': True, 'line': 'WNF :32084-:32086'}


def jnf_branch(player_id: int, undead: bool) -> dict:
    """A0TJ cast = jNF :55750-:55767.  Does nothing for a non-undead unit."""
    pid = int(player_id)
    if not undead:
        return {'branch': 'no_effect', 'destination': None, 'add_ability': None,
                'remove_cast_ability': False, 'order': None, 'deselect': False,
                'line': 'jNF :55755 (undead guard)'}
    x, y = rect_center(WH_PEN[pid])
    return {'branch': 'undead_take', 'destination': (x, y),
            'add_ability': AUTO_TAKE_ABILITY, 'remove_cast_ability': True, 'order': HOLD_ORDER,
            'deselect': True, 'line': 'jNF :55755-:55764'}


def is_undead_raw(raw: str) -> bool:
    """IsUnitType(UNIT_TYPE_UNDEAD) as the env tests it: w3u `utyp` carries the undead string."""
    from ordr.episode import _fields
    return 'undead' in str((_fields().get(raw) or {}).get('utyp', ''))
