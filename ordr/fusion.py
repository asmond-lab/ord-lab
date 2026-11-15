"""조합 (combination recipes; NOT item-fusion) parsed from war3map-recovered.j (dTt-style init blocks).

Map tip for the craft ability family is 조합(Z). ITEM req = 조합 아이템 held-flag, not fusing items.

Map semantics (cited in ordr.rules FUSION_*):
- recipe key = ability id Hj that an ingredient unit carries (w3u uabi); result Ik/Qk, requirements qj/sk/fj.
- requirement types with a check handler tk[1]: UNIT GOLD WOOD KING UBAN PICK SKPT ITEM CHCT IFCT RMAX.
- CHCT (변화가능 횟수) is a player-held counter, not a stock of units or resources: `Kp[p]` is
  initialised to 2 (`set Kp[Aoo]=2`, :57273) and its check is `if Kp[nxo]>=jxo then` in Cxo
  (:8798-:8805, triggered through tk,1,$43484354 at :82981-:82985), which sets yj=1 (reject) when
  the player holds fewer than the recipe's fj count. The matching consume handler is oNo
  (:62874-:62879, tk,2 at :82986-:82990): `set Kp[tNo]=Kp[tNo]-fxo`. Both are ordinary
  player-satisfiable checks, so CHCT recipes belong in the modeled set.
- 'UPUN' has no tk[1]/tk[2] handler -> never checked or consumed (Ewt only displays it at rect FI).
- the casting unit itself counts toward its own type (axo: +1 when GetSpellTargetUnit type matches).
"""
from __future__ import annotations

import re

from ordr.objects import UNPACK

_PAT = re.compile(r"call SaveBoolean\(ok,\$(\w{8}),1,true\)\nset Hj=\$\w{8}\n(.*?)(?=call SaveBoolean\(ok,|\nendfunction)", re.S)
_RES = re.compile(r"SaveInteger\(Ik,Hj,Bj,\$(\w{8})\)\ncall SaveInteger\(Qk,Hj,Bj,(\d+)\)")
# `fj` is a JASS integer literal: decimal in 1549 rows, `$`-prefixed hex in 25 rows (all GOLD: $1388=5000,
# $2710=10000, $7530=30000). The old `(\d+)` made the whole triple fail on those rows, silently dropping the
# requirement (15 craftable recipes were free). JASS literals: `$` prefix = hex, bare digits = decimal.
_REQ = re.compile(r"SaveInteger\(qj,Hj,dj,\$(\w{8})\)\ncall SaveInteger\(sk,Hj,dj,\$?(\w+)\)\ncall SaveInteger\(fj,Hj,dj,(\$?[0-9a-fA-F]+)\)")

def _jass_int(literal: str) -> int:
    """JASS integer literal: `$1234` is hex, bare `1234` is decimal (e.g. :84696 `50` vs :84699 `$64`)."""
    return int(literal[1:], 16) if literal.startswith("$") else int(literal)
MODELED = {"UNIT", "GOLD", "WOOD", "CHCT", "IFCT"}
DISPLAY_ONLY = {"UPUN"}
# check-only types with no tk[2] consume handler; pass when no 항법 / ban mode is active (A17):
# KING (vxo :74416-:74428) fails when vv[p]>0 (패왕의길): vv==1 always, vv 2/3 once Ev[p]>=1 (ordr.fusion_counters.king_blocked).
# UBAN (Wxo :32690-:32698) fails when frF :32687 marks the sk unit type banned; the ban table `l` is written only by
# pit :64593 under 변질모드 (aF :5168-:5172, off when Lp<4), so it is empty on EASY..HARD. Model: ordr.fusion_quest.
# RMAX (Txo :29163-:29172) is a ROUND deadline (`if Dk>Mxo then`). Passing it here would be wrong: `usable()` sees
# no round number, so an expired recipe would look craftable. It stays OUT of PASS_CHECKS and out of MODELED, which
# keeps its single recipe excluded until a round-aware check exists.
# PICK ($5049434b) is also a pass-check in practice: tk[1]=vst=Zxo (:80536, :82951-:82955) rejects unless the spell
# TARGET carries `sk` (A800 for all six PICK rows), and tk[2]=Ost=jNo (:80537, :82956-:82960) kills that target. Every
# PICK recipe also lists its A800-bearing isekai carrier as a UNIT ingredient (h06U/h06X/h073/h09K/h071/h06T -- the 14
# A800 carriers are exactly episode.ISEKAI_UNITS), so the player can always pick that ingredient: it passes Zxo and jNo
# then kills a unit the recipe's UNIT row consumes anyway. No extra unit is lost on that branch.
PASS_CHECKS = {"KING", "UBAN", "PICK"}
# Step35: SKPT and RMAX are player-state checks the env can now evaluate, so their recipes are usable, but only through
# the round/trait-aware gate in ordr.episode.gated_recipes() (never through usable(), which has no player state):
# - SKPT tk[1]=jst=yxo (:80538, bound :82961-:82965) :78725-:78732 rejects when wj > FOOD_USED (특성포인트);
#   tk[2]=kst=SNo (:80539, :82966-:82970) :27487-:27491 spends FOOD_USED -= wj.
# - RMAX tk[1]=hst=Txo (:80546, :83001-:83005) :29163-:29171 rejects when Dk > wj (the round number);
#   tk[2]=ist=kNo (:80547, :83006-:83010) :56662 is empty (nothing is spent).
# Step38 item 3: ITEM / 조합 아이템 (per-player vN flag) is a player-state check: tk[1] rxo :69224 rejects unless
# ulo :69218 holds; tk[2] vNo/Blo/bvo clears it (ordr.item_flags). A011/ET02/ET07 조합 carriers go through gated_recipes.
GATED = {"SKPT", "RMAX", "ITEM"}
# Step35: SPEC (9) and GREN (4) have NO tk[1]/tk[2] handler (no SaveTriggerHandle(tk,..,$53504543/$4752454e) exists)
# and their recipe keys SP01-SP09 / SPH1-SPH4 are carried by no unit (no w3u uabi) and are never assigned to pI, so
# l0t/OBo can never run them. They only feed the recipe board: Kj rows (e.g. :59802) and the display branches :63699
# (SPEC: GetAbilityEffectById(A801) text) and :63702 (GREN: "신모드 이상에서 입수 가능"). TEST (ITEM x2) likewise has
# no carrier and no pI assignment. These 14 are therefore not player-craftable and are correctly absent.
# RDUN (14 recipes, e.g. IS01) is a third board-only kind and NOT a gap: it has no tk[1]/tk[2] handler (a missing
# handler leaves yj=0, i.e. a pass-through, so the requirement never blocks), the key IS01..IS14 is not an ability in
# war3map.w3a, it is carried by no w3u uabi, and it is never assigned to pI, so OBo can never be reached for it. `set rp[1]` 변질모드 bans 14 unit types via pit :64593 and UBAN
# then fails for those types only; see ordr.fusion_quest.
BOARD_ONLY = {"SPEC", "GREN"}


def _h(x: str) -> str:
    return bytes.fromhex(x).decode("latin1")


def parse_recipes(text: str | None = None) -> dict[str, dict]:
    if text is None:
        text = (UNPACK / "war3map-recovered.j").read_bytes().decode("utf-8", "replace")
    out = {}
    for m in _PAT.finditer(text):
        body = m.group(2)
        results = [(_h(a), int(c)) for a, c in _RES.findall(body)]
        req = []
        for t, v, n in _REQ.findall(body):
            t = _h(t)
            val = _h(v) if t in ("UNIT", "UPUN") and len(v) == 8 else v
            req.append((t, val, _jass_int(n)))
        out[_h(m.group(1))] = {"results": results, "req": req}
    return out


def usable(recipe: dict) -> bool:
    """UNIT/GOLD/WOOD/CHCT/IFCT (+display-only UPUN, + pass-checks KING/UBAN/PICK) recipes are modeled.

    CHCT is accepted because the map initialises two charges at game start (`set Kp[Aoo]=2`,
    :57273) and Cxo (:8798) passes whenever `Kp >= wj`; oNo (:62874) then spends them. The
    per-player charge balance is checked where player state exists (`needs` cannot see it):
    charge_need() below reports the cost, and episode/env gate + consume against `res['chct']`.
    """
    return all(t in MODELED or t in DISPLAY_ONLY or t in PASS_CHECKS for t, _, _ in recipe["req"]) and recipe["results"]


def usable_gated(recipe: dict) -> bool:
    """Recipes whose only non-modelled requirement kinds are SKPT/RMAX (player-state checks, see GATED)."""
    kinds = {t for t, _, _ in recipe["req"]}
    ok = MODELED | DISPLAY_ONLY | PASS_CHECKS | GATED
    return bool(recipe["results"]) and kinds <= ok and bool(kinds & GATED)


def skpt_need(recipe: dict) -> int:
    """특성포인트 (FOOD_USED) one application needs and spends (yxo :78728 / SNo :27490)."""
    return sum(n for t, _, n in recipe["req"] if t == "SKPT")


def rmax_round(recipe: dict):
    """Last round (Dk) at which the recipe may run (Txo :29168 `if Dk>Mxo`), or None."""
    rounds = [n for t, _, n in recipe["req"] if t == "RMAX"]
    return min(rounds) if rounds else None


def charge_need(recipe: dict) -> int:
    """CHCT charges one application spends (fj count, checked by Cxo :8798, spent by oNo :62878)."""
    return sum(n for t, _, n in recipe["req"] if t == "CHCT")


def needs(recipe: dict, lumber_inflation: int = 0) -> tuple[dict, int, int]:
    """(units, gold, wood) one application consumes.

    IFCT is a LUMBER requirement with a per-player inflation counter, and it has NO gold component.
    Handler binding (:82991-:83000): tk[1] IFCT = Ust = cxo (:80544), tk[2] IFCT = Jst = WNo (:80545).
    - check cxo :38611-:38619: `hxo = wj + Lv[p] - LUMBER; if hxo>0 then ... 목재 부족! ... yj=1`.
    - spend WNo :32092-:32097: `LUMBER -= (wj + Lv[p])` then `Lv[p] = Lv[p] + Pv[p]`.
    Lv is never assigned anywhere else (integer array default 0) and Pv[p] is 5 (:57282), so the n-th IFCT
    application by a player costs `wj + 5*(n-1)` lumber; the UI shows the same total (:63557, :63685).
    (Step33 correction: the earlier body also charged `gold += n` claiming "Uxo is also its tk[1] handler";
    Uxo :30888 is the GOLD check sst :80530 bound at :82925 only, so that gold charge had no source.)
    `lumber_inflation` is the current Lv[p]; per-player tracking lives in ordr.episode (res['ifct_lv']).
    """
    units: dict = {}; gold = wood = 0
    for t, v, n in recipe["req"]:
        if t == "UNIT":
            units[v] = units.get(v, 0) + n
        elif t == "GOLD":
            gold += n  # GOLD handler Uxo/INo use wj = fj count
        elif t == "WOOD":
            wood += n  # WOOD handler dxo/RNo use wj = fj count
        elif t == "IFCT":
            wood += n + lumber_inflation  # cxo :38615 checks / WNo :32096 spends wj + Lv[p]
    return units, gold, wood


IFCT_LV_STEP = 5  # Pv[p] (:57282); WNo :32097 `Lv[p] = Lv[p] + Pv[p]` after every IFCT application


def ifct_rows(recipe: dict) -> int:
    """Number of IFCT requirement rows; each one runs cxo/WNo once per application."""
    return sum(1 for t, _, _ in recipe["req"] if t == "IFCT")

