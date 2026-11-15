"""Byte-checked evidence only: does not establish WC3 native damage semantics."""
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / 'waves/ordr-2331-rules/unpack/war3map-recovered.j'

# Fixed source lines, checked against original bytes (not normalized text).
CITES = {
    81295: 'set Oc=Rect(-6880.,-5184.,-6656.,-4960.)',
    34048: 'local unit R7F=CreateUnit(Player(5),$6e303030,GetRectCenterX(Oc),GetRectCenterY(Oc),bj_UNIT_FACING)',
    34055: 'call TriggerRegisterUnitEvent(g7F,R7F,EVENT_UNIT_DAMAGED)',
    4479: '''function aVo takes unit eVo,unit TVo,real KVo,real bVo,real yVo,attacktype wVo,damagetype DVo returns nothing
local real lVo=yto(bVo,yVo)
set lVo=lVo*KVo
call UnitDamageTarget(eVo,TVo,lVo,true,false,wVo,DVo,WEAPON_TYPE_WHOKNOWS)
endfunction''',
    4470: '''function yto takes real eto,real Tto returns real
local real Kto=hRo(eto,Tto)
local real bto=nRo(Tto-eto)
if OI==0 then
set OI=GetRandomInt(1,$f4240)
endif
set OI=ModuloInteger($10dcd*OI+1,$7fffffff)
return Kto+bto*(I2R(OI)/I2R($7fffffff))
endfunction''',
    4456: '''function hRo takes real URo,real JRo returns real
if URo<JRo then
return URo
else
return JRo
endif
endfunction''',
    4463: '''function nRo takes real kRo returns real
if kRo<0. then
return -kRo
else
return kRo
endif
endfunction''',
    25018: 'call aVo(LoadUnitHandle(KR,0,as*$1f4),GetEnumUnit(),3000.,1.,1.,ATTACK_TYPE_NORMAL,DAMAGE_TYPE_UNIVERSAL)',
    36286: 'set lY=lY+GetEventDamage()',
}

class FidelityCitations(unittest.TestCase):
    def test_exact_source_bytes_and_line_numbers(self):
        raw = SCRIPT.read_bytes()
        lines = raw.decode('utf-8-sig').splitlines()
        for line, snippet in CITES.items():
            with self.subTest(line=line):
                self.assertIn(snippet.encode('utf8'),raw)
                self.assertEqual(lines[line-1:line-1+len(snippet.splitlines())],snippet.splitlines())

if __name__ == '__main__': unittest.main()
