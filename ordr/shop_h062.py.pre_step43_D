"""h062 per-player shop: h0AX (물품 지원) purchase, cited from the 2.331 map only.

w3u h0AX: ugol 100, usma 2, usrg 3600 (seconds). h062 useu 'h06F,h0AX,H0AZ'.
recovered.j: Kdt(13,$68304158,Wxt) registers the sold-unit callback; Wxt=function OCF.
OCF: hide+kill sold dummy; gold +30; Mto(1,1000)<=10 -> h060 at start location, return;
     else Mto(1,100)<=50 -> uv[Mto(1,9)] (+ ability A0TJ or A07Y by Ao[player]) ; else tO[Mto(0,12)].
"""
from __future__ import annotations

from dataclasses import dataclass
from functools import lru_cache

from ordr.objects import UNPACK

H0AX = 'h0AX'
H0AX_COST = 100
H0AX_REFUND = 30
H0AX_STOCK_MAX = 2
H0AX_RESTOCK_S = 3600
SHIP_ROLL = (1, 1000, 10)
UV_ROLL = (1, 100, 50)
TO_UNITS = ['h00M', 'h00A', 'h00O', 'h00C', 'h00D', 'h00I', 'h00N', 'h00E', 'h00G', 'h00J', 'h00K', 'h00L', 'h00F']


@dataclass(frozen=True)
class Cite:
    snippet: str
    note: str

    def verify(self) -> bool:
        return self.snippet.encode('utf8') in _script()


@lru_cache(maxsize=1)
def _script() -> bytes:
    return (UNPACK / 'war3map-recovered.j').read_bytes()


CITATIONS = (
    Cite('call Kdt(13,$68304158,Wxt)', 'h0AX sold callback registration'),
    Cite('set Wxt=function OCF', 'callback is OCF'),
    Cite('call SetPlayerState(sCF,PLAYER_STATE_RESOURCE_GOLD,GetPlayerState(sCF,PLAYER_STATE_RESOURCE_GOLD)+30)', '+30 gold'),
    Cite('if Mto(1,$3e8)<=10 then', '1% ship branch'),
    Cite('set pCF=CreateUnit(sCF,$68303630,NCF,WCF,bj_UNIT_FACING)', 'ship h060'),
    Cite('if Mto(1,$64)<=50 then', '50% uv branch'),
    Cite('set ACF=uv[Mto(1,9)]', 'uv pick'),
    Cite('set ACF=tO[Mto(0,12)]', 'tO pick'),
    Cite('set Vs[r9o]=CreateUnit(Player(r9o),$68303632,', 'h062 is created per player'),
) + tuple(Cite(f'set tO[{i}]=$' + raw.encode('latin1').hex(), f'tO[{i}]={raw}') for i, raw in enumerate(TO_UNITS))


@lru_cache(maxsize=1)
def _units():
    from ordr.action_inventory import parse_objects
    return parse_objects((UNPACK / 'war3map.w3u').read_bytes(), leveled=False)


H0AL = 'h0AL'
H0AL_COST = 15000
H0AL_STOCK_MAX = 1

CITATIONS_GRADUATION = (
    Cite('if Vp[Uoo]>=$88b8 then', 'graduation at 35000 accumulated'),
    Cite('call tso(hoo)', 'old shop removed'),
    Cite('function tso takes unit fIo returns nothing\ncall ShowUnit(fIo,false)\ncall KillUnit(fIo)', 'tso hides+kills'),
    Cite('set Vs[Uoo]=CreateUnit(Player(Uoo),$68303843,ioo,coo,bj_UNIT_FACING)', 'h08C created'),
)
CITATIONS_H0AL = (
    Cite('call Kdt(13,$6830414c,fst)', 'h0AL sold callback'),
    Cite('set fst=function VMt', 'callback VMt'),
    Cite('call SetPlayerState(lMt,PLAYER_STATE_RESOURCE_FOOD_USED,GetPlayerState(lMt,PLAYER_STATE_RESOURCE_FOOD_USED)+1)', 'trait point +1'),
)


def h0ax_fields():
    return _units()[H0AX]['fields']


def h062_sells():
    return [x.strip() for x in _units()['h062']['fields'].get('useu', '').split(',') if x.strip()]


def roll_h0ax(rng, ship, uv):
    """Return the unit granted, consuming RNG draws in the same order as OCF."""
    if rng.randint(SHIP_ROLL[0], SHIP_ROLL[1]) <= SHIP_ROLL[2]:
        return ship
    if rng.randint(UV_ROLL[0], UV_ROLL[1]) <= UV_ROLL[2]:
        return uv[rng.randint(1, 9) - 1]
    return TO_UNITS[rng.randint(0, 12)]


def provenance():
    # shop lifetime is now cited: Loo kills h062 (tso) and creates h08C at graduation (CITATIONS_GRADUATION)
    return {
        'action': 'buy_h0ax', 'shop': 'h062', 'status': 'partial',
        'assumptions': {
            'initial_stock': 'usma=2 at reset; stock-start delay (usst) inherited from base hfoo SLK is unavailable',
            'rng': 'map Mto modeled by env rng.randint in OCF draw order (not native RNG stream)',
            'restock': 'usrg 3600 s exceeds the modeled episode; no restock modeled',
        },
        'unmodeled': ['unit_ability_A0TJ_A07Y_effect', 'spawn_position_start_location_or_Oj_rect',
                      'holdposition_order_on_spawn'],
        'citations': [c.snippet for c in CITATIONS],
    }
