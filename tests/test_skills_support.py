"""Fail-closed OcF skill support: only verified simple shapes enter skills()/combat/score."""
from __future__ import annotations

import unittest

from ordr import episode as E
from ordr import skills as sk
from ordr import skills_extract as se


class SkillSupportClassification(unittest.TestCase):
    def test_h03a_fho_not_faithful_100pct_attack(self):
        """fHo is mana==115 gated; must not be accepted as chance=1.0 per attack."""
        info = se.classify_handler("fHo")
        self.assertFalse(info.supported, info.reason)
        self.assertIn("mana", info.reason.lower())
        # extract must not surface a faithful 100% proc for h03A
        rows = se.extract().get("h03A", [])
        self.assertTrue(rows)
        for row in rows:
            self.assertFalse(getattr(row, "supported", False) if hasattr(row, "supported") else True)
        # skills() table excludes it
        self.assertNotIn("h03A", sk.skills())

    def test_h012_fxf_mto_supported_016(self):
        """fxF: sole gate Mto(1,$64)<=16 -> supported chance 0.16."""
        info = se.classify_handler("fxF")
        self.assertTrue(info.supported, info.reason)
        self.assertAlmostEqual(info.chance, 0.16, places=5)
        self.assertIn("h012", sk.skills())
        self.assertAlmostEqual(sk.skills()["h012"].chance, 0.16, places=5)

    def test_mto_plus_mana_gate_not_supported(self):
        """Random roll alone is insufficient if unmodeled mana/conditional gate also present."""
        # Synthetic body shape: Mto present AND mana==115 gate (like a mixed handler).
        body = (
            "function mixed takes nothing returns nothing\n"
            "if Mto(1,$64)<=20 then\n"
            "if GetUnitState(GetAttacker(),UNIT_STATE_MANA)==115. then\n"
            "call aVo(GetAttacker(),GetTriggerUnit(),1000.,1.,1.,ATTACK_TYPE_NORMAL,DAMAGE_TYPE_UNIVERSAL)\n"
            "endif\n"
            "endif\n"
            "endfunction\n"
        )
        info = se.classify_handler_body(body, name="mixed")
        self.assertFalse(info.supported, info.reason)
        self.assertTrue("mana" in info.reason.lower() or "gate" in info.reason.lower() or "unmodeled" in info.reason.lower())


class SkillSupportIntegration(unittest.TestCase):
    def test_skills_lookup_excludes_h03a(self):
        self.assertIsNone(sk.skills().get("h03A"))

    def test_expected_proc_dps_zero_when_excluded(self):
        a = E.make_attacker("h03A")
        self.assertEqual(sk.expected_proc_dps("h03A", a.cd), 0.0)

    def test_unit_dps_excludes_fabricated_proc(self):
        """Planner score must not include 1.0*1.5M*3 AoE fabrication."""
        a = E.make_attacker("h03A")
        base = (a.dmg + a.dice * (a.sides + 1) / 2) / max(a.cd, 0.01)
        # with DATA_SKILLS mult may apply; proc term must be 0
        dps = E.unit_dps("h03A")
        self.assertLess(dps, 500_000, f"unit_dps still looks proc-inflated: {dps}")
        self.assertLess(abs(dps - base) / max(base, 1), 5.0)  # allow bash/crit mult, not millions of proc


    def test_combat_skills_get_skips_excluded(self):
        """Episode combat path uses skills().get; excluded handlers must not be executable."""
        # Mirror episode.py attack loop: sk = skills().get(a.raw); if sk and rng.random() < sk.chance
        self.assertIsNone(sk.skills().get("h03A"))
        a = E.make_attacker("h03A")
        # no ProcSkill => combat cannot roll a fabricated 100% mana-gated proc
        self.assertEqual(sk.expected_proc_dps(a.raw, a.cd), 0.0)
        # provenance retained on extract row
        row = se.extract()["h03A"][0]
        self.assertFalse(row.supported)
        self.assertTrue(row.damage)  # damage literals preserved for audit
        self.assertEqual(row.handler, "fHo")

    def test_unsupported_count_reported(self):
        n = se.unsupported_count()
        self.assertIsInstance(n, int)
        self.assertGreaterEqual(n, 1)  # at least h03A class


    def test_primary_and_secondary_proc_damage_are_separate(self):
        from ordr import skills
        h031 = skills.skills()["h031"]
        self.assertAlmostEqual(h031.damage, 481250.0)
        self.assertAlmostEqual(h031.secondary, 192500.0)
        self.assertAlmostEqual(h031.radius, 450.0)
        h02h = skills.skills()["h02H"]
        self.assertEqual(h02h.secondary, 0.0)


    def test_stored_random_primary_damage_is_extracted(self):
        from ordr import skills
        h01y = skills.skills()["h01Y"]
        self.assertAlmostEqual(h01y.damage, 52500.0)
        self.assertAlmostEqual(h01y.secondary, 7000.0)
        self.assertAlmostEqual(h01y.radius, 375.0)

if __name__ == "__main__":
    unittest.main()

class DecoderStaysDiagnostic(unittest.TestCase):
    def test_combat_modules_do_not_import_decoder(self):
        from pathlib import Path
        from ordr import episode, skills
        for mod in (episode, skills):
            path = mod.__file__
            if not path:
                raise AssertionError(mod.__name__)
            src = Path(path).read_text(encoding="utf-8")
            self.assertNotIn("skill_decode", src, mod.__name__)

    def test_decoder_extracts_cited_literal(self):
        from ordr import skill_decode
        self.assertIsNone(skill_decode.decode("NoSuchHandler"))
        dec = skill_decode.decode("OJF")
        assert dec is not None
        self.assertIn(8500.0, dec.unconditional)
        self.assertTrue(any(round(p.chance, 4) == round(1 / 22.0, 4) for p in dec.procs))

class ManaGateUnconditionalDamageTests(unittest.TestCase):
    def test_gate_wrapping_extra_effect_is_supported(self):
        body = (
            "function ok takes nothing returns nothing\n"
            "call SetUnitState(GetAttacker(),UNIT_STATE_MANA,(GetUnitState(GetAttacker(),UNIT_STATE_MANA)+1.)*1.)\n"
            "if GetUnitState(GetAttacker(),UNIT_STATE_MANA)==95. then\n"
            "call SetUnitState(GetAttacker(),UNIT_STATE_MANA,.0)\n"
            "call TriggerExecute(NJ)\n"
            "endif\n"
            "call UnitDamagePointLoc(GetAttacker(),.7,450.,l,8500.,ATTACK_TYPE_NORMAL,DAMAGE_TYPE_UNIVERSAL)\n"
            "endfunction\n"
        )
        info = se.classify_handler_body(body, name="ok")
        self.assertTrue(info.supported, info.reason)

    def test_damage_inside_mana_block_stays_unsupported(self):
        body = (
            "function bad takes nothing returns nothing\n"
            "if GetUnitState(GetAttacker(),UNIT_STATE_MANA)==115. then\n"
            "call aVo(GetAttacker(),GetTriggerUnit(),1000.,1.,1.,ATTACK_TYPE_NORMAL,DAMAGE_TYPE_UNIVERSAL)\n"
            "endif\n"
            "endfunction\n"
        )
        info = se.classify_handler_body(body, name="bad")
        self.assertFalse(info.supported, info.reason)

class UngatedDamageTests(unittest.TestCase):
    def test_unconditional_damage_always_fires(self):
        body = (
            "function alt takes nothing returns nothing\n"
            "local unit a=GetAttacker()\n"
            "call UnitDamagePointLoc(a,.42,400.,l,1500.,ATTACK_TYPE_NORMAL,DAMAGE_TYPE_UNIVERSAL)\n"
            "endfunction\n"
        )
        info = se.classify_handler_body(body, name="alt")
        self.assertTrue(info.supported, info.reason)
        self.assertAlmostEqual(info.chance, 1.0, places=6)

    def test_gated_damage_without_mto_stays_unsupported(self):
        body = (
            "function gated takes nothing returns nothing\n"
            "if GetUnitAbilityLevel(GetAttacker(),$41393035)>0 then\n"
            "call aVo(GetAttacker(),GetTriggerUnit(),1000.,1.,1.,ATTACK_TYPE_NORMAL,DAMAGE_TYPE_UNIVERSAL)\n"
            "endif\n"
            "endfunction\n"
        )
        info = se.classify_handler_body(body, name="gated")
        self.assertFalse(info.supported, info.reason)
