import unittest

from ordr import traits


class TraitTableTests(unittest.TestCase):
    def test_table_shape(self):
        rows = traits.TRAIT_UPGRADES
        self.assertEqual(len(rows), 41)
        pairs = {(u, a) for u, a, _l, _c in rows}
        self.assertEqual(len(pairs), 41)

    def test_known_strengthening(self):
        row = next(r for r in traits.TRAIT_UPGRADES if r[0] == 'h07I' and r[1] == 'A0RM')
        changes = [tuple(c) for c in row[3]]
        self.assertIn(('6.25', '8'), changes)
        self.assertIn(('20', '100'), changes)

    def test_by_unit(self):
        self.assertEqual(len(traits.by_unit('h07I')), 2)
        self.assertEqual(traits.by_unit('nope'), [])

class TraitSkillTests(unittest.TestCase):
    def test_a0ro_radius_is_not_damage(self):
        from ordr import trait_skills
        spec = trait_skills.TRAIT_SKILLS[("h07I", "A0RO")]
        self.assertEqual(spec["radius"][1], 415.0)
        self.assertEqual(spec["radius"][2], 475.0)
        self.assertEqual(spec["flat_damage"], 100000)
        self.assertEqual(spec["damage_pct_of_base"], 0.75)

    def test_tooltip_states_the_numbers(self):
        from ordr.objects import UNPACK
        wts = (UNPACK / "war3map.wts").read_text(encoding="utf-8", errors="replace")
        self.assertIn("415 범위", wts)
        self.assertIn("475 범위", wts)
        self.assertIn("기본 공격 피해량의 75% + 10만 물리데미지", wts)

class MoreTraitSkillTests(unittest.TestCase):
    def test_values(self):
        from ordr import trait_skills as ts
        self.assertEqual(ts.TRAIT_SKILLS[("h04F", "A0IN")]["self_damage_pct"], {1: 0.25, 2: 0.50})
        self.assertEqual(ts.TRAIT_SKILLS[("H097", "A0FR")]["slow_pct"], {1: 0.70, 2: 0.80})
        self.assertEqual(ts.TRAIT_SKILLS[("H09H", "A04S")]["stun_chance"], {1: 0.20, 2: 0.225})
        self.assertEqual(ts.TRAIT_SKILLS[("h057", "A0LE")]["levels"], 10)
        self.assertEqual(ts.TRAIT_SKILLS[("h057", "A0LE")]["crit_mult"], 5.0)

    def test_tooltips_state_the_numbers(self):
        from ordr.objects import UNPACK
        wts = (UNPACK / "war3map.wts").read_text(encoding="utf-8", errors="replace")
        for needle in ("공격력 50% 증가", "이동속도 80% 감소", "공격시 22.5% 확률", "5배 크리티컬"):
            self.assertIn(needle, wts)

class TraitSkillBatch3Tests(unittest.TestCase):
    def test_values(self):
        from ordr import trait_skills as ts
        self.assertEqual(ts.TRAIT_SKILLS[("h05C", "A0NR")]["armor_reduction"], {1: 35, 2: 40})
        self.assertEqual(ts.TRAIT_SKILLS[("h05C", "A0NR")]["petrify_chance"], {1: 0.075, 2: 0.10})
        self.assertEqual(ts.TRAIT_SKILLS[("H090", "A0HS")]["chance"], {1: 0.175, 2: 0.225})
        self.assertEqual(ts.TRAIT_SKILLS[("H090", "A0HS")]["all_damage_amp"], {1: 0.10, 2: 0.25})
        self.assertEqual(ts.TRAIT_SKILLS[("h04D", "A0KF")]["radius"], {1: 475.0, 2: 500.0})
        self.assertEqual(ts.TRAIT_SKILLS[("H0B4", "A10E")]["blast_damage"], {1: 300000, 2: 450000})

    def test_tooltips_state_the_numbers(self):
        import re
        from ordr.objects import UNPACK
        wts = (UNPACK / "war3map.wts").read_text(encoding="utf-8", errors="replace")
        clean = re.sub(r"\|cff[0-9a-f]{6}|\|r", "", wts)
        for needle in ("850범위 적 방어력 40 감소", "공격시 22.5% 확률", "범위 : 500", "폭발 450범위"):
            self.assertIn(needle, clean)

class TraitSkillBatch4Tests(unittest.TestCase):
    def test_values(self):
        from ordr import trait_skills as ts
        self.assertEqual(ts.TRAIT_SKILLS[("h04Q", "A0RY")]["slow_pct"], {1: 0.70, 2: 0.40})
        self.assertEqual(ts.TRAIT_SKILLS[("h04Q", "A0RY")]["slow_radius"], 888.0)
        self.assertEqual(ts.TRAIT_SKILLS[("h04G", "A0QS")]["magic_damage"], {1: 400000, 2: 90000})
        self.assertEqual(ts.TRAIT_SKILLS[("H05N", "A0C8")]["str_scale"], {1: 2500, 2: 3500})
        self.assertEqual(ts.TRAIT_SKILLS[("H05N", "A0C8")]["hits"], {1: 1, 2: 2})
        self.assertEqual(ts.TRAIT_SKILLS[("H08V", "A0I4")]["radius"], {1: 400.0, 2: 300.0})

    def test_tooltips_state_the_numbers(self):
        import re
        from ordr.objects import UNPACK
        wts = (UNPACK / "war3map.wts").read_text(encoding="utf-8", errors="replace")
        clean = re.sub(r"\|cff[0-9a-f]{6}|\|r", "", wts)
        for needle in ("888범위 적 이동속도 70% 감소", "전체체력 0.09%", "힘 x 3500", "300"):
            self.assertIn(needle, clean)

class TraitSkillBatch5Tests(unittest.TestCase):
    def test_values(self):
        from ordr import trait_skills as ts
        self.assertEqual(ts.TRAIT_SKILLS[("h04C", "A0SN")]["max_hp_pct"], {1: 0.05, 2: 0.12})
        self.assertEqual(ts.TRAIT_SKILLS[("H096", "A0IZ")]["radius"], 825.0)
        self.assertEqual(ts.TRAIT_SKILLS[("H09H", "A04U")]["chance"], {1: 0.05, 2: 0.055})
        self.assertEqual(ts.TRAIT_SKILLS[("h04A", "A0SD")]["physical_damage"], {1: 1850000, 2: 2220000})

    def test_tooltips_state_the_numbers(self):
        import re
        from ordr.objects import UNPACK
        wts = (UNPACK / "war3map.wts").read_text(encoding="utf-8", errors="replace")
        clean = re.sub(r"\|cff[0-9a-f]{6}|\|r", "", wts)
        for needle in ("전체체력 12% 물리데미지", "공격시 5.5% 확률", "자기 중심 825범위"):
            self.assertIn(needle, clean)

class TraitSkillBatch6Tests(unittest.TestCase):
    def test_values(self):
        from ordr import trait_skills as ts
        self.assertEqual(ts.TRAIT_SKILLS[("H09H", "A04T")]["chance"], {1: 0.15, 2: 0.16})
        self.assertEqual(ts.TRAIT_SKILLS[("h057", "A0L9")]["hits"], {1: 3, 2: 4})
        self.assertEqual(ts.TRAIT_SKILLS[("H0BX", "A0V8")]["nami_punch_damage"], 3000000)
        self.assertEqual(ts.TRAIT_SKILLS[("h059", "A0HT")]["dot"]["불기둥"]["damage"], {1: 200000, 2: 1600000})

    def test_tooltips_state_the_numbers(self):
        import re
        from ordr.objects import UNPACK
        wts = (UNPACK / "war3map.wts").read_text(encoding="utf-8", errors="replace")
        clean = re.sub(r"\|cff[0-9a-f]{6}|\|r", "", wts)
        for needle in ("공격시 16% 확률", "타격횟수 : 4회", "900범위 적 이동속도 45% 감소"):
            self.assertIn(needle, clean)

class TraitSkillBatch7Tests(unittest.TestCase):
    def test_values(self):
        from ordr import trait_skills as ts
        self.assertEqual(ts.TRAIT_SKILLS[("h05C", "A0NS")]["chance"], 0.075)
        self.assertEqual(ts.TRAIT_SKILLS[("h08O", "A174")]["regen_every_seconds"], {2: 20.0})
        self.assertEqual(ts.TRAIT_SKILLS[("h0CJ", "A1BH")]["monster_missing_hp_pct"], {1: 0.09, 2: 0.12})
        self.assertEqual(ts.TRAIT_SKILLS[("h05E", "A19Q")]["bolt_100m"]["damage"], {2: 2000000})

    def test_tooltips_state_the_numbers(self):
        import re
        from ordr.objects import UNPACK
        wts = (UNPACK / "war3map.wts").read_text(encoding="utf-8", errors="replace")
        clean = re.sub(r"\|cff[0-9a-f]{6}|\|r", "", wts)
        for needle in ("450범위 라인 몬스터 대상 전체체력 0.1%", "잃은체력 12%", "2000만 볼트방전"):
            self.assertIn(needle, clean)

class TraitSkillBatch8Tests(unittest.TestCase):
    def test_values(self):
        from ordr import trait_skills as ts
        self.assertEqual(ts.TRAIT_SKILLS[("H090", "A0D0")]["strong_chance"], {1: 0.17, 2: 0.33})
        self.assertEqual(ts.TRAIT_SKILLS[("H095", "A0HG")]["meteors"], {1: 7, 2: 8})
        self.assertEqual(ts.TRAIT_SKILLS[("h057", "A0LC")]["single_max_hp_pct"], {2: 0.25})
        self.assertEqual(ts.TRAIT_SKILLS[("h084", "A0UA")]["multi_clone_damage"], {2: 70000})
        self.assertEqual(ts.TRAIT_SKILLS[("H0B4", "A10F")]["radius"], {1: 500.0, 2: 650.0})

    def test_tooltips_state_the_numbers(self):
        import re
        from ordr.objects import UNPACK
        wts = (UNPACK / "war3map.wts").read_text(encoding="utf-8", errors="replace")
        clean = re.sub(r"\|cff[0-9a-f]{6}|\|r", "", wts)
        for needle in ("흔들흔들 열매 발동시 33% 확률", "유성개수 : 8개", "전체체력 25% 고정데미지"):
            self.assertIn(needle, clean)

class TraitSkillCompletionTests(unittest.TestCase):
    def test_coverage(self):
        from ordr import trait_skills as ts
        self.assertEqual(len(ts.TRAIT_SKILLS), 40)
        self.assertEqual(len(ts.UNRESOLVED), 1)
        self.assertIn(("h04F", "A0IH"), ts.UNRESOLVED)

    def test_late_values(self):
        from ordr import trait_skills as ts
        self.assertEqual(ts.TRAIT_SKILLS[("H05N", "A0JG")]["hits"], {1: 14, 2: 16})
        self.assertEqual(ts.TRAIT_SKILLS[("h04E", "A0LZ")]["ally_damage_pct"], 0.11)
        self.assertEqual(ts.TRAIT_SKILLS[("h04Q", "A0RZ")]["single_fixed_damage"], 4500000)
        self.assertEqual(ts.TRAIT_SKILLS[("H0CO", "A1CV")]["magic_damage"], 3550000)

    def test_tooltips_state_the_numbers(self):
        import re
        from ordr.objects import UNPACK
        wts = (UNPACK / "war3map.wts").read_text(encoding="utf-8", errors="replace")
        clean = re.sub(r"\|cff[0-9a-f]{6}|\|r", "", wts)
        for needle in ("아군 유닛 공격력 11% 증가", "355만 마법데미지", "즉사"):
            self.assertIn(needle, clean)

class TraitProcWiringTests(unittest.TestCase):
    def test_procs_from_cited_specs(self):
        from ordr import trait_skills as ts
        procs = ts.trait_procs(1)
        self.assertGreaterEqual(len(procs), 8)
        self.assertAlmostEqual(procs["h04A"].chance, 0.05)
        self.assertAlmostEqual(procs["h04A"].damage, 1850000.0)
        self.assertAlmostEqual(procs["h04A"].radius, 625.0)
        self.assertTrue(procs["h04A"].spell)

    def test_skills_include_trait_carriers_without_overriding(self):
        from ordr import skills
        table = skills.skills()
        self.assertIn("h04A", table)
        self.assertIn("H09H", table)
        self.assertGreaterEqual(len(table), 57)
        for unit in ("h00P", "h031"):
            if unit in table:
                self.assertGreater(table[unit].chance, 0)

class TraitRank2Tests(unittest.TestCase):
    def test_clean_uplifts(self):
        from ordr import trait_skills as ts
        r1, r2 = ts.trait_procs(1), ts.trait_procs(2)
        self.assertAlmostEqual(r1["h04A"].damage, 1850000.0)
        self.assertAlmostEqual(r2["h04A"].damage, 2220000.0)
        self.assertAlmostEqual(r1["H09H"].chance, 0.15)
        self.assertAlmostEqual(r2["H09H"].chance, 0.16)
        self.assertAlmostEqual(r2["H0B4"].damage, 600000.0)

    def test_mechanic_rank2_stays_rank1(self):
        from ordr import trait_skills as ts
        r1, r2 = ts.trait_procs(1), ts.trait_procs(2)
        self.assertAlmostEqual(r2["h04G"].damage, r1["h04G"].damage)
        self.assertIn(("h04G", "A0QS"), ts.RANK2_UNRESOLVED)

class Rank2ResolutionTests(unittest.TestCase):
    def test_identical_rank2_is_not_unresolved(self):
        from ordr import trait_skills as ts
        self.assertIn(("H096", "A0KD"), ts.RANK2_IDENTICAL)
        self.assertNotIn(("H096", "A0KD"), ts.RANK2_UNRESOLVED)
        r1, r2 = ts.trait_procs(1), ts.trait_procs(2)
        self.assertAlmostEqual(r1["H096"].damage, r2["H096"].damage)

    def test_buff_rank2_keeps_rank1_with_reason(self):
        from ordr import trait_skills as ts
        reason = ts.RANK2_UNRESOLVED[("h04G", "A0QS")]
        self.assertIn("0.9s buff", reason)
        self.assertIn("90k", reason)
