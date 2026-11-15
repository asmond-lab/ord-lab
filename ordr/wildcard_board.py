"""Player(7) wildcard board targets (RcF :26733 / :26741).

`USF` :29747-:30089 (kvt :80845, condition on tQ :84049, reached by the 2.0 s one-shot timer
:85369-:85371 -> Aw=feo :79262 -> feo :51947-:51949) creates 15 Player(7) unit boards. It has no dx
or pv gate, so the boards exist in every mode, not only in 이세계.

Only the Hv board (:29774 WSF=33, :29790 CreateUnit(sSF,Hv[pSF],...)) holds wildcard-legal targets:
30 of its 33 raws carry A0BA, and h015/h01C are legal by the raw exception at :26741. h010 (Hv[17])
has neither. RcF :26749 clones the target's type at the caster's player start location.

The ISF board (:15993/:16014, wv[0..13]) is the dx-only one and has no A0BA; the other 14 USF boards
(tO, oO, Dv, Mv, ev, Zv, Bv, lv, Tv, Vv, dv, qv, fv, Yv) contain no legal target either.
"""
BOARD = (
    'h01K', 'h00Q', 'h00B', 'h00P', 'h00S', 'h00R', 'h00W', 'h00T', 'h00U', 'h017', 'h016',
    'h015', 'h014', 'h013', 'h01F', 'h012', 'h011',                    # Hv[0..16]
    'h00Z', 'h00Y', 'h00X', 'h018', 'h019', 'h01C', 'h00V', 'h01A',    # Hv[18..25], h010 skipped
    'h01B', 'h01D', 'h01E', 'h01H', 'h01G', 'h01J', 'h01I',            # Hv[26..32]
)
BOARD_INDEX = {raw: i for i, raw in enumerate(BOARD)}
CITES = {'board': 'USF :29747-:30089; Hv :29774/:29790; timer :85369-:85371; kvt :80845; tQ :84049',
         'legality': 'RcF :26741 (A0BA>0 or raw h01C/h015)',
         'clone': 'RcF :26727/:26732/:26749 (player start location, same type)'}


def is_board_target(raw) -> bool:
    return raw in BOARD_INDEX
