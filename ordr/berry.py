"""베리 (berry) currency: earn and spend rules, cited from war3map-recovered.j.

Currency is `gE[p]` (integer array). It is never initialised in the script (default 0) and is written by:
  - search         :22743-:22745  `if (not Pp)and Mto(1,$3e8)<=25 then set gE[fOF]=gE[fOF]+1`
  - 포네그리프 해독 :6070-:6077   `if not Pp then ... loop ... set gE[Nao]=gE[Nao]+1` for every CO player
  - 원피스          :62562-:62566  when `up[p]` (남은 보물지도) reaches 0: `set gE[H5o]=gE[H5o]+10`
  - clear/save     :56384         `set gE[O9o]=gE[O9o]+cv[O9o]` in k9o; plus :56386 +1 when Lp==6 and qp[p]==0,
                                   plus :56390 +1 when all three personal missions dA[p*3..p*3+2] are done
  - save-code load :51359         `set gE[w5t]=S2I(V1o(w5t,4))` (code slot 4), and POINT reward boxes
                                   :51269/:51307 `set gE[...]=gE[...]+S2I(vS[1])`
`cv[p]` is 1 (`set cv[Aoo]=1` :57266) and is incremented only in the Lp==6 nightmare branch
(:5134-:5137), so a normal clear pays 1 berry and a nightmare clear pays 2, before the two bonuses.

Spend surfaces are both player choices (Blz sync / frame confirm), never automatic:
  - skins  TDo :28427-:28450: payload `vS[0]=unitIndex,vS[1]=dE id`; cost `Xto(id)=dE[id][1]` (:28417-:28418);
           rejects when `gE[p]<cost` (:28438-:28440), otherwise spends and calls `Dlo` (:28392-:28396).
  - titles aDo :35332-:35382: `bDo=S2I(BlzGetTriggerSyncData())`; `yDo=dE[bDo][3]` selects the branch:
           yDo==0 -> `Qao` free claim; the clear-count requirement is enforced by the title UI before the sync
           (:15809-:15821 `if eE[Hwo]<tDo then 클리어 횟수가 부족합니다`), and dE[id][1] is the required clear
           COUNT for these rows, not a berry price;
           yDo==1 -> berry purchase: `if gE[p] < dE[id][1] then 베리가 부족합니다` else `gE -= cost` (:35361-:35369);
           yDo==2 -> no branch, and the UI refuses (:15832-:15833 `구매하실 수 없습니다`).
Catalog (dE) rows:
  20..26 skins 50/50/50/100/100/100/150 (:84696-:84702)
  27..38 clear titles costs 5..400 clears (:84747-:84758), kind 0
  39,40,42 berry titles 30/100/500, kind 1 (:84791-:84794, :84787-:84790)
  41 kind 2 cost 0; 43..49 kind 2 cost 0 (event/tournament, account-gated for equipping)
Account gate cet :8280-:8293: only ids 47/49/41/46/48 consult `oIo(p,tier)` (:8263-:8278), which matches the
player's account name in the registration table at that tier; every other id returns true.
"""
from __future__ import annotations

import re

from ordr.objects import UNPACK

SKIN_IDS = tuple(range(20, 27))
# ids that require a registered account (cet) and the tier each asks for (oIo)
REGISTERED_TIER = {47: 1, 49: 2, 41: 4, 46: 3, 48: 5}
CLEAR_TITLE_IDS = tuple(range(27, 39))
BERRY_TITLE_IDS = (39, 40, 42)
NOT_PURCHASABLE = (41, 43, 44, 45, 46, 47, 48, 49)
CV_NORMAL = 1          # :57266 `set cv[Aoo]=1`
CV_NIGHTMARE = 2       # :5134-:5137 +1 in the Lp==6 branch
NIGHTMARE_LP = 6       # Lp==6 is 악몽 (the only mode whose clear adds a berry for unit count 0)
ONE_PIECE_BERRIES = 10  # :62565
PONEGLYPH_BERRIES = 1   # :6074

POLICY_ONLY = True  # both spend surfaces are player sync inputs; never an automatic env action

_DECL = re.compile(r'SaveInteger\(dE,(\d+),1,(\$?[0-9a-fA-F]+)\)')
_KIND = re.compile(r'SaveInteger\(dE,(\d+),3,(\d+)\)')
_NAME = re.compile(r'SaveStr\(dE,(\d+),2,"([^"]*)"\)')


def _int(tok: str) -> int:
    return int(tok[1:], 16) if tok.startswith('$') else int(tok)


def catalog(text: str | None = None) -> dict:
    """dE rows: id -> {'cost', 'kind', 'name'}. kind defaults to 0 (dE has no row 3 then)."""
    if text is None:
        text = (UNPACK / 'war3map-recovered.j').read_text(encoding='utf8', errors='replace')
    out = {}
    for tid, cost in _DECL.findall(text):
        out.setdefault(int(tid), {'cost': 0, 'kind': 0, 'name': ''})['cost'] = _int(cost)
    for tid, kind in _KIND.findall(text):
        out.setdefault(int(tid), {'cost': 0, 'kind': 0, 'name': ''})['kind'] = int(kind)
    for tid, name in _NAME.findall(text):
        out.setdefault(int(tid), {'cost': 0, 'kind': 0, 'name': ''})['name'] = name
    return dict(sorted(out.items()))


def title_rows() -> dict:
    return {k: v for k, v in catalog().items() if k >= 27}


def registered_ok(tid: int, tier: int = 0) -> bool:
    """cet :8280: only five event titles are account-gated; tier is the `oIo` match level."""
    need = REGISTERED_TIER.get(int(tid))
    return need is None or int(tier) >= need


def claim_title(tid: int, *, clears: int = 0, berries: int = 0, tier: int = 0) -> dict:
    """aDo :35332 (plus the UI pre-checks it relies on). Returns the decision, not a mutation.

    kind 0: free, requires `clears >= dE[id][1]` (UI gate :15811-:15814).
    kind 1: costs `dE[id][1]` berries, requires `berries >= cost` (:35361-:35364).
    kind 2: never purchasable (:15832-:15833).
    Account gate (cet) is needed to equip/own the five event titles; it is surfaced separately.
    """
    row = catalog().get(int(tid))
    if row is None:
        return {'allowed': False, 'reason': 'unknown_title', 'cost': 0, 'kind': None, 'berries_after': berries}
    kind = row['kind']
    if kind == 0:
        ok = int(clears) >= row['cost']
        return {'allowed': bool(ok), 'reason': 'clear_count' if not ok else 'claimed_free',
                'cost': 0, 'clears_needed': row['cost'], 'kind': kind, 'berries_after': berries,
                'registered': registered_ok(tid, tier)}
    if kind == 1:
        ok = int(berries) >= row['cost']
        return {'allowed': bool(ok), 'reason': 'not_enough_berries' if not ok else 'bought',
                'cost': row['cost'], 'kind': kind, 'berries_after': int(berries) - (row['cost'] if ok else 0),
                'registered': registered_ok(tid, tier)}
    return {'allowed': False, 'reason': 'not_purchasable', 'cost': 0, 'kind': kind,
            'berries_after': berries, 'registered': registered_ok(tid, tier)}


def buy_skin(tid: int, *, berries: int = 0, owned: bool = False) -> dict:
    """TDo :28427-:28450 (Xto cost; Dlo unlock)."""
    if int(tid) not in SKIN_IDS:
        return {'allowed': False, 'reason': 'not_a_skin', 'cost': 0, 'berries_after': berries}
    row = catalog()[int(tid)]
    if owned:
        return {'allowed': False, 'reason': 'already_owned', 'cost': row['cost'], 'berries_after': berries}
    ok = int(berries) >= row['cost']
    return {'allowed': bool(ok), 'reason': 'not_enough_berries' if not ok else 'bought',
            'cost': row['cost'], 'berries_after': int(berries) - (row['cost'] if ok else 0)}


def ponegryph_gain(connected: bool, defeated: bool) -> int:
    """Aao :6069-:6077: +1 berry for every CO player, only when the game is not lost (`Pp` false)."""
    return PONEGLYPH_BERRIES if (connected and not defeated) else 0


def one_piece_gain(maps_left_after: int) -> int:
    """B5o treasure branch :62562-:62566: the 10 berries pay only when `up[p]` becomes 0."""
    return ONE_PIECE_BERRIES if int(maps_left_after) == 0 else 0


def clear_gain(lp: int, *, unit_count_zero: bool = False, all_personal_missions: bool = False,
               clears_so_far: int = 0) -> dict:
    """k9o :56384-:56391. `cv[p]` is 1, or 2 on Lp==6 (nightmare); plus the two +1 bonuses."""
    base = CV_NIGHTMARE if int(lp) == NIGHTMARE_LP else CV_NORMAL
    bonus_count = 1 if (int(lp) == NIGHTMARE_LP and unit_count_zero) else 0
    bonus_missions = 1 if all_personal_missions else 0
    return {'base': base, 'unit_count_zero_bonus': bonus_count, 'mission_bonus': bonus_missions,
            'total': base + bonus_count + bonus_missions,
            'clears_after': int(clears_so_far) + 1,
            'line': 'k9o :56382-:56391, cv :57266/:5134'}


def save_code_berries(slot4: int) -> int:
    """f5t :51359 restores gE from save-code slot index 4."""
    return int(slot4)


def point_box_berries(amount: int) -> int:
    """J5t/k5t :51269/:51307 `<POINT,amount>` reward box adds berries."""
    return int(amount)
