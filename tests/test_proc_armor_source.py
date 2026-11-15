"""Proc damage types come from the map's own DAMAGE_TYPE_* argument, and armor applies only to physical hits.

Source (war3map-recovered.j):
  :4479-4483  aVo(eVo,TVo,KVo,bVo,yVo,wVo,DVo) -> UnitDamageTarget(eVo,TVo,lVo,true,false,wVo,DVo,...)
              The helper forwards the caller's attacktype/damagetype unchanged and does NO armor math itself.
  :5325-5329  IHo(VVo,HVo,BVo,dVo,qVo,fVo,tHo,oHo,FHo) -> UnitDamagePointLoc(VVo,HVo,BVo,dVo,QHo,oHo,FHo)
  :18251-18252 KLF deals the same TLF*3750000. twice, once ATTACK_TYPE_CHAOS,DAMAGE_TYPE_NORMAL and once
              ...,DAMAGE_TYPE_UNIVERSAL - the map uses the damagetype argument as the mitigation switch.
  :35392-35393 aLF, :71771-71772 uLF: the same NORMAL+UNIVERSAL twin shape.
  :15916-15939 xTo divides GetEventDamage() back out through the armor factor (1./(1.+ITo*.02) for
              ITo>=0), i.e. the script treats mitigation as engine-side and already applied.
  :25017-25019 QNF (the h012 handler's damage callback) is ATTACK_TYPE_NORMAL,DAMAGE_TYPE_UNIVERSAL.

WC3 reduces only physical damage by armor; UNIVERSAL/MAGIC bypass it. The simulator used to apply
armor_mult to every proc unless the non-default 'optimistic-e9' track bypassed a heuristic "spell" tag,
which under-modelled the majority of this map's damage (560 of 701 aVo calls are UNIVERSAL).

Remainder: procs whose damage type is not decoded from a literal call site keep the conservative
armor reduction and are listed in UNDECODED_PROCS, so the gap stays visible and countable.
"""
import unittest

from ordr import episode as E
from ordr import skills as S
from ordr.fidelity import FidelityConfig
from ordr.trait_use import _map_text

L = None


def src():
    global L
    if L is None:
        L = _map_text().split('\n')
    return L


def cfg(track='on'):
    return FidelityConfig(armor_track=track)


class MapCitations(unittest.TestCase):
    def test_aVo_forwards_the_callers_damage_types_without_armor_math(self):
        s = src()
        self.assertEqual(s[4478], 'function aVo takes unit eVo,unit TVo,real KVo,real bVo,real yVo,attacktype wVo,damagetype DVo returns nothing')
        self.assertEqual(s[4479], 'local real lVo=yto(bVo,yVo)')
        self.assertEqual(s[4480], 'set lVo=lVo*KVo')
        self.assertEqual(s[4481], 'call UnitDamageTarget(eVo,TVo,lVo,true,false,wVo,DVo,WEAPON_TYPE_WHOKNOWS)')
        # no armor arithmetic anywhere in the helper
        self.assertNotIn('Armor', '\n'.join(s[4478:4482]))

    def test_IHo_point_damage_forwards_its_types_too(self):
        s = src()
        self.assertEqual(s[5324], 'function IHo takes unit VVo,real HVo,real BVo,location dVo,real qVo,real fVo,real tHo,attacktype oHo,damagetype FHo returns nothing')
        self.assertEqual(s[5327], 'call UnitDamagePointLoc(VVo,HVo,BVo,dVo,QHo,oHo,FHo)')

    def test_the_map_fires_normal_and_universal_copies_of_one_amount(self):
        s = src()
        self.assertIn('ATTACK_TYPE_CHAOS,DAMAGE_TYPE_NORMAL)', s[18250])
        self.assertIn('ATTACK_TYPE_CHAOS,DAMAGE_TYPE_UNIVERSAL)', s[18251])
        self.assertIn('ATTACK_TYPE_CHAOS,DAMAGE_TYPE_NORMAL)', s[35391])
        self.assertIn('ATTACK_TYPE_CHAOS,DAMAGE_TYPE_UNIVERSAL)', s[35392])
        self.assertIn('ATTACK_TYPE_CHAOS,DAMAGE_TYPE_NORMAL)', s[71770])
        self.assertIn('ATTACK_TYPE_CHAOS,DAMAGE_TYPE_UNIVERSAL)', s[71771])

    def test_xTo_undoes_engine_armor_on_the_received_damage(self):
        s = src()
        self.assertEqual(s[15915], 'function xTo takes unit tTo,unit oTo,real FTo returns real')
        self.assertIn('BlzGetUnitArmor(tTo)', s[15917])
        self.assertIn('set sTo=1./(1.+ITo*.02)', s[15920])
        self.assertIn('set QTo=QTo/sTo', s[15935])

    def test_the_h012_proc_callback_is_universal(self):
        s = src()
        self.assertEqual(s[25016], 'function QNF takes nothing returns nothing')
        self.assertIn('ATTACK_TYPE_NORMAL,DAMAGE_TYPE_UNIVERSAL)', s[25017])


class ArmorOnlyAppliesToPhysical(unittest.TestCase):
    """The crisp numeric assertion: armor 48 must not move UNIVERSAL damage at all."""

    # game constant 0.06 (E1): 1 - (0.06*48)/(1+0.06*48) = 0.2577319588...
    NORMAL_AT_48 = 0.25773195876288657

    def test_the_armor_factor_is_the_cited_one(self):
        self.assertAlmostEqual(E.armor_mult(0.0), 1.0)
        self.assertAlmostEqual(E.armor_mult(48.0), self.NORMAL_AT_48)

    def test_universal_is_identical_at_armor_0_and_48(self):
        u = S.ProcSkill('x000', 0.16, 3000.0, 450.0, True, 3000.0, 1.0, 1.0,
                        damage_type='DAMAGE_TYPE_UNIVERSAL', secondary_type='DAMAGE_TYPE_UNIVERSAL')
        self.assertEqual(S.proc_combat_damage(u, 0.0, cfg()), S.proc_combat_damage(u, 48.0, cfg()))
        self.assertEqual(S.proc_combat_damage(u, 48.0, cfg()), 3000.0)
        self.assertEqual(S.proc_amount(3000.0, True, 48.0, cfg(), 'DAMAGE_TYPE_UNIVERSAL'), 3000.0)

    def test_normal_is_armor_reduced_at_48_and_not_at_0(self):
        n = S.ProcSkill('x001', 0.17, 1500000.0, 375.0, damage_type='DAMAGE_TYPE_NORMAL')
        self.assertAlmostEqual(S.proc_combat_damage(n, 0.0, cfg()), 1500000.0)
        self.assertAlmostEqual(S.proc_combat_damage(n, 48.0, cfg()), 1500000.0 * self.NORMAL_AT_48)

    def test_the_legacy_tag_no_longer_decides_mitigation(self):
        # same skill, same tag, different literal damagetype -> different mitigation
        spell_universal = S.ProcSkill('x002', 0.1, 1000.0, 0.0, spell=True, damage_type='DAMAGE_TYPE_UNIVERSAL')
        spell_normal = S.ProcSkill('x003', 0.1, 1000.0, 0.0, spell=True, damage_type='DAMAGE_TYPE_NORMAL')
        self.assertEqual(S.proc_combat_damage(spell_universal, 48.0, cfg()), 1000.0)
        self.assertAlmostEqual(S.proc_combat_damage(spell_normal, 48.0, cfg()), 1000.0 * self.NORMAL_AT_48)

    def test_undecoded_and_magic_stay_conservative(self):
        # None = not decoded from a literal call site: fail closed, keep the armor reduction
        undecoded = S.ProcSkill('x004', 0.1, 1000.0, 0.0)
        self.assertAlmostEqual(S.proc_combat_damage(undecoded, 48.0, cfg()), 1000.0 * self.NORMAL_AT_48)
        # MAGIC is not reduced by armor in WC3, and is not in the physical allowlist
        magic = S.ProcSkill('x005', 0.1, 1000.0, 0.0, damage_type='DAMAGE_TYPE_MAGIC')
        self.assertEqual(S.proc_combat_damage(magic, 48.0, cfg()), 1000.0)

    def test_the_legacy_escape_hatch_reproduces_the_old_model(self):
        u = S.ProcSkill('x006', 0.16, 3000.0, 450.0, True, 3000.0, damage_type='DAMAGE_TYPE_UNIVERSAL')
        self.assertAlmostEqual(S.proc_combat_damage(u, 48.0, cfg('legacy-all-procs')), 3000.0 * self.NORMAL_AT_48)
        self.assertEqual(S.proc_combat_damage(u, 48.0, cfg()), 3000.0)


# Procs whose damage type is not decoded from a literal call site: every one is a tooltip-derived
# trait_skills entry (ordr/trait_skills.py) rather than an allowlisted OcF handler. They keep the
# conservative armor reduction until each is traced to its map call site.
UNDECODED_PROCS = {'H090', 'H096', 'H09H', 'H0B4', 'h04A', 'h04G', 'h04Q', 'h0CJ'}


class ModelledSkillCensus(unittest.TestCase):
    def test_every_modelled_skill_carries_a_known_type_or_is_the_listed_remainder(self):
        table = S.skills()
        undecoded = {u for u, s in table.items() if s.damage_type is None}
        self.assertEqual(undecoded, UNDECODED_PROCS)
        for unit, skill in table.items():
            if skill.damage_type is not None:
                self.assertIn(skill.damage_type, S.ARMOR_REDUCED_TYPES + ('DAMAGE_TYPE_UNIVERSAL',
                                                                         'DAMAGE_TYPE_MAGIC'), unit)

    def test_the_census_matches_the_map_dominance(self):
        census = S.proc_type_census()
        self.assertEqual(sum(census.values()), len(S.skills()))
        self.assertEqual(census['undecoded'], len(UNDECODED_PROCS))
        # 560/701 aVo calls in the map are DAMAGE_TYPE_UNIVERSAL; universal must dominate here too
        self.assertGreater(census['universal'], census['normal'] + census['undecoded'])

    def test_h012_is_the_cited_universal_proc_and_h06X_the_normal_one(self):
        h012 = S.skills()['h012']  # QNF :25017-25019
        self.assertEqual((h012.damage, h012.damage_type), (3000.0, 'DAMAGE_TYPE_UNIVERSAL'))
        self.assertEqual(S.armor_reduces(h012.damage_type), False)
        h06X = S.skills()['h06X']
        self.assertEqual(h06X.damage_type, 'DAMAGE_TYPE_NORMAL')
        self.assertEqual(S.armor_reduces(h06X.damage_type), True)

    def test_h05C_primary_is_the_normal_IHo_hit(self):
        # xQo :76934 flat 250000 NORMAL/UNIVERSAL point hit + :76935 IHo 850000*yto(1,1.5) CHAOS/NORMAL;
        # the modelled primary is the IHo amount, so its damagetype is the IHo argument (:5325-5329).
        h05C = S.skills()['h05C']
        self.assertEqual(h05C.damage_type, 'DAMAGE_TYPE_NORMAL')
        self.assertAlmostEqual(S.proc_area_damage(h05C, [48.0], cfg())[0],
                               S.proc_amount(850000.0 * 1.25 + 250000.0, True, 48.0, cfg(), 'DAMAGE_TYPE_NORMAL'))


if __name__ == '__main__':
    unittest.main()
