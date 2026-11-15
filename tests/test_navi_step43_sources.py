"""Step43 lane C: independent source verification for the 항법 (navigation) families.

Every assertion here is a re-read of `war3map-recovered.j` / `war3map.w3u` / `war3map.w3a` / `war3map.w3q`
or of a pure rule implemented in `ordr/navigation.py`. The families are the CPo/UPo/gPo/PPo handlers at
:5508-:5877. Labels stay `partial` except where the catalog already earned `full`; this file pins the
narrowed residual of each partial family so a later edit cannot silently widen or drop it.
"""
import unittest

from ordr import episode as ep, navigation as nav
from ordr.data_skills import read_w3a
from ordr.objects import UNPACK, read_unit_fields
from ordr.trait_use import _map_text

L = _map_text().split('\n')
F = ep._fields()


def line(n):
    return L[n - 1]


def rawcode(hex_code):
    return int(hex_code, 16).to_bytes(4, 'big').decode('latin1')


class KcMana(unittest.TestCase):
    """CPo:1/2/3. The 도움소 helper h08A: 18 KC lines, mana is gain-only, R037 is its regen upgrade."""

    def test_all_kc_lines(self):
        got = [i + 1 for i, text in enumerate(L) if 'KC[' in text]
        self.assertEqual(got, [5519, 5520, 5521, 5522, 5523, 5524, 5525, 5538,
                               5550, 5551, 5552, 5553, 5554,
                               22165, 22166, 25510, 25511, 36423])

    def test_mana_writes_are_gains_only(self):
        self.assertIn('SetUnitState(KC[Iro],UNIT_STATE_MANA,(GetUnitState(KC[Iro],UNIT_STATE_MANA)+sro)*1.)',
                      line(22165))
        self.assertIn('+300.', line(25510))
        for ln in (22166, 25511):
            self.assertIn('DisplayTimedTextToPlayer', line(ln))
            self.assertNotIn('SetUnitState', line(ln))
        # no script line spends KC mana: the only two mana writes add, and nothing subtracts
        mana_lines = [i for i, text in enumerate(L, 1) if 'UNIT_STATE_MANA' in text and 'KC[' in text]
        self.assertEqual(mana_lines, [22165, 22166, 25510, 25511])
        for ln in (22165, 25510):
            self.assertNotIn('-(', line(ln))
            self.assertNotIn(' - ', line(ln))

    def test_gain_rule(self):
        self.assertEqual(nav.kc_mana_gain('e0ix', 20), 50.0)   # 20 + 1.5*20
        self.assertEqual(nav.kc_mana_gain('e0ix', 100), 100.0)  # cap :22162-:22163
        self.assertEqual(nav.kc_mana_gain('potion'), 300.0)
        self.assertIsNone(nav.kc_mana_gain('spend'))

    def test_r037_consumer_is_h08a(self):
        self.assertEqual(F['h08A']['upgr'], 'R037,R035,R03A')
        from ordr.upgrades import read_w3q
        base, fields = read_w3q()['R037']
        self.assertEqual(base, 'Rugf')               # scroll of ghoul frenzy base
        self.assertEqual(fields[('gef1', 0)], 'TRIGSTR_9705')  # wts: rmnr (mana regeneration)
        self.assertAlmostEqual(fields[('gba1', 0)], 0.7, 6)
        self.assertEqual(fields[('gba2', 0)], 250.0)
        self.assertNotIn('uman', F['h08A'])          # max mana/regen are base SLK, absent from the map
        self.assertEqual([i for i, text in enumerate(L, 1) if '52303337' in text], [5516, 5536])

    def test_helpshop_mana_matches_w3a(self):
        from ordr import helper_kc as KC
        for ab, cost in nav.HELPSHOP_MANA.items():
            self.assertEqual(KC.mana_cost(ab, 1), cost, ab)

    def test_cpo3_kept_set_is_the_150_rule(self):
        kept = {'A07W', 'A082', 'A07Z', 'A07V', 'A081'}   # static uabi minus the five removed ids
        removed = {'A0BZ', 'A0BY', 'A07X', 'A07T', 'A07U'}
        self.assertTrue(all(nav.HELPSHOP_MANA[a] <= 150 for a in kept))
        self.assertTrue(all(nav.HELPSHOP_MANA[a] > 150 for a in removed))
        self.assertIn('150', line(5549))


class Alchemy(unittest.TestCase):
    """CPo:2 A0J2 연금술: oit :63174-:63244 via Kdt(12,$41304a32,oit) :83278."""

    def test_registration_and_gates(self):
        self.assertIn('Kdt(12,$41304a32', line(83278))
        self.assertIn('GetOwningPlayer(GetSpellTargetUnit())!=Player(Tht)', line(63190))
        gate = line(63198)
        for code in ('$41304241', '$41304239', '$68303143', '$68303135'):
            self.assertIn(code, gate)
        self.assertEqual([rawcode(c) for c in ('41304241', '41304239', '68303143', '68303135')],
                         ['A0BA', 'A0B9', 'h01C', 'h015'])

    def test_body_consumes_and_spawns(self):
        self.assertIn('ShowUnit(wht,false)', line(63207))
        self.assertIn('KillUnit(wht)', line(63208))
        self.assertIn('CreateUnit(fht,Bht', line(63229))
        self.assertIn('holdposition', line(63230))
        self.assertIn('UNIT_TYPE_UNDEAD', line(63231))
        self.assertIn('$41303759', line(63232))          # A07Y for undead ingredients
        self.assertIn('LoadInteger(Kj,Kht,-1)', line(63178))
        self.assertIn('exitwhen bht>=yht', line(63211))

    def test_ingredient_decode(self):
        self.assertEqual(nav.ALCHEMY_TARGET_ABILITIES, ('A0BA', 'A0B9'))
        self.assertEqual(nav.ALCHEMY_TARGET_RAWS, ('h01C', 'h015'))
        # h01C/h015 are real 조합 outputs, so the reverse walk has a recipe to find
        self.assertEqual(nav.alchemy_ingredients('h01C'), (('h00A', 1), ('h009', 1), ('h005', 1)))
        self.assertEqual(nav.alchemy_ingredients('h015'), (('h005', 3),))
        self.assertEqual(nav.alchemy_ingredients('h0ZZ'), ())


class UniqueDig(unittest.TestCase):
    """CPo:3 unique-dig use: Uyo :30898-:30931 through Kdt(12,AG20..AG30) :83311-:83321."""

    def test_handler(self):
        self.assertIn('$41473230', line(30904))                  # AG20 = zero-stack error branch
        self.assertIn('Mto(0,Syo-1)', line(30915))
        self.assertIn('UnitRemoveAbility(wW[Cyo],LoadInteger(vN,1,Jv[Cyo]))', line(30918))
        self.assertIn('set Jv[Cyo]=Jv[Cyo]-1', line(30919))
        self.assertIn('UnitAddAbility(wW[Cyo],LoadInteger(vN,1,Jv[Cyo]))', line(30920))
        ids = [rawcode(f'{int(line(ln).split("$")[1].split(",")[0], 16):08x}')
               for ln in range(83311, 83322)]
        self.assertEqual(tuple(ids), nav.UNIQUE_DIG_USES)
        self.assertEqual(len(nav.UNIQUE_DIG_USES), 11)

    def test_h05x_attack_skill_is_fail_closed(self):
        self.assertIn('A0F8', F['h05X']['uabi'])
        base, fields = read_w3a()['A0F8']
        self.assertEqual(base, 'AHbh')
        self.assertEqual(fields[('Hbh3', 1)], 60000.0)
        self.assertNotIn(('Hbh1', 1), fields)            # chance absent -> data_skills returns None
        from ordr.data_skills import _hit
        self.assertIsNone(_hit('A0F8'))


class TimeoutDefault(unittest.TestCase):
    """UPo:1. mco :62207-:62222 is called from o0o :62234-:62242 at Dk==24."""

    def test_rule(self):
        self.assertEqual(nav.timeout_default(24, False), 'navi:UPo:1')
        self.assertIsNone(nav.timeout_default(24, True))     # Wv already set
        self.assertIsNone(nav.timeout_default(23, False))    # only round 24
        self.assertIsNone(nav.timeout_default(24, False, active=False))   # CO[p] false

    def test_source(self):
        self.assertIn('function mco takes integer Lco returns nothing', line(62207))
        self.assertIn('if DW[Lco]then', line(62208))
        self.assertIn('set Av[Lco]=1', line(62213))
        self.assertIn('call pPo(Lco)', line(62214))
        self.assertIn('elseif ffo==24 then', line(62234))
        self.assertIn('if (not Wv[t0o])and CO[t0o]then', line(62238))
        self.assertIn('call mco(t0o)', line(62239))


class H0c8(unittest.TestCase):
    """gPo:1/2/3. h0C8 = 패왕의길 unit (:5868), abilities A0OV/A0VI/A0II/A0QF."""

    def test_unit_and_abilities(self):
        self.assertEqual(F['h0C8']['uabi'], 'A0OV,A0VI,A0II,Avul,A0QF')
        self.assertEqual(read_w3a()['A0II'][1][('alev', 0)], 2)
        self.assertAlmostEqual(read_w3a()['A0II'][1][('Oae1', 1)], -0.1, 6)    # lv1 -10% move speed
        self.assertAlmostEqual(read_w3a()['A0II'][1][('Oae1', 2)], -0.2, 6)    # lv2 -20% (the "A0II lv2 effect")
        self.assertEqual(read_w3a()['A0II'][1][('aare', 2)], 850.0)

    def test_a0ii_rider(self):
        self.assertEqual(nav.a0ii_rider(0), None)
        self.assertEqual(nav.a0ii_rider(1), (550.0, 300000.0, 0))
        self.assertEqual([nav.a0ii_rider(2, k) for k in range(4)],
                         [(650.0, 500000.0, 1), (650.0, 500000.0, 2),
                          (650.0, 500000.0, 3), (650.0, 1200000.0, 0)])
        self.assertIn('$41304949)==1 then', line(21451))
        self.assertIn('300000.', line(21453))
        self.assertIn('500000.', line(21458))
        self.assertIn('1200000.', line(21463))

    def test_royal_stat_abilities(self):
        iw = read_w3a()['A0IW']
        self.assertEqual(iw[0], 'AIsx')
        self.assertEqual(iw[1][('Isx1', 1)], 0.25)       # +25% attack speed
        vq = read_w3a()['A0VQ']
        self.assertEqual(vq[0], 'AItn')
        self.assertEqual(vq[1][('Iatt', 1)], 25000.0)    # +25000 damage
        qf = read_w3a()['A0QF'][1]
        self.assertEqual(read_w3a()['A0QF'][0], 'Aimp')
        self.assertIn('초당 1', qf[('aub1', 1)])

    def test_royal_proc(self):
        self.assertEqual(nav.ROYAL_PROC_PCT, 8)
        self.assertIn('Mto(1,$64)<=8', line(69683))
        self.assertIn('$41304957', line(69683))
        self.assertIn('set hD=function sPo', line(79325))
        self.assertIn('OcF(GetUnitTypeId(RCo),hD)', line(13121))
        self.assertIn('HaveSavedInteger(nx,yW,GetUnitTypeId(RCo))', line(13117))
        base = nav.royal_proc_damage(1.0)
        slow = nav.royal_proc_damage(0.2)
        self.assertAlmostEqual(slow, 0.2 * (255000.0 / 0.38), 6)   # cap binds at low cooldown
        self.assertAlmostEqual(base, min(255000.0 + 671052.6 * 0.62, 1.0 * (255000.0 / 0.38)), 6)
        self.assertIsNone(nav.royal_proc_damage(None))


class Bounty(unittest.TestCase):
    """gPo:2 p0o :63841-:63865."""

    def test_roll(self):
        self.assertEqual(nav.bounty_roll(1, 0), (True, 0))
        self.assertEqual(nav.bounty_roll(2, 0), (False, 8))
        self.assertEqual(nav.bounty_roll(2, 1), (True, 0))     # 1+Zp = 2
        self.assertEqual(nav.bounty_roll(10000, 1249), (False, 1257))

    def test_source(self):
        self.assertIn('if vv[N0o]==2 and GetUnitAbilityLevel(x0o,$41393133)==0 then', line(63857))
        self.assertIn('Mto(1,$2710)<=1+Zp[N0o]', line(63858))
        self.assertIn('$68303735', line(63860))               # h075
        self.assertIn('$416d6f76', line(63861))               # Amov removed -> it stays put
        self.assertIn('set Zp[N0o]=Zp[N0o]+8', line(63863))
        self.assertEqual(rawcode('41393133'), 'A913')


class HeroProxy(unittest.TestCase):
    """The 'hero test ASSUMPTION': IsUnitType(UNIT_TYPE_HERO) proxied by w3u `upro`."""

    def test_predicates_in_script(self):
        self.assertIn('IsUnitType(Bco,UNIT_TYPE_HERO)', line(49318))
        self.assertIn('IsUnitType(RCo,UNIT_TYPE_HERO)', line(13112))
        self.assertIn('IsUnitType(oWo,UNIT_TYPE_HERO)', line(77021))
        # lPo's filter omits the hero conjunct, but it only calls gCo, which re-checks it (:13112)
        self.assertNotIn('IsUnitType', line(58705))
        self.assertIn('call gCo(GetFilterUnit())', line(58706))

    def test_proxy_agrees_on_every_a07o_carrier(self):
        from ordr.fusion_counters import is_hero
        carriers = [r for r, d in F.items() if 'A07O' in str(d.get('uabi', ''))]
        self.assertTrue(carriers)
        for raw in carriers:
            self.assertEqual(is_hero(raw), raw[0].isupper(), raw)

    def test_proxy_false_positive_cannot_reach_navi(self):
        from ordr.fusion_counters import is_hero, top_tier_abilities
        self.assertTrue(is_hero('h0BU'))                 # upro = 기록지침, yet lowercase non-hero dummy
        self.assertFalse(top_tier_abilities(ep.make_attacker('h0BU')))   # no A07O / A905-A909

    def test_base_slk_is_absent(self):
        self.assertEqual(list(UNPACK.glob('*.slk')), [])
        self.assertFalse(any('UnitData' in p.name for p in UNPACK.iterdir()))


class Catalog(unittest.TestCase):
    """The catalog must carry the narrowed residual, not the stale one."""

    def row(self, action):
        return next(c for c in nav.CHOICES if c[0] == action)

    def test_families_stay_honest(self):
        for action in ('navi:CPo:1', 'navi:CPo:2', 'navi:CPo:3', 'navi:UPo:1',
                       'navi:gPo:1', 'navi:gPo:2', 'navi:gPo:3', 'navi:PPo:3'):
            row = self.row(action)
            self.assertEqual(row[4], 'partial', action)
            self.assertIn('not modelled:', row[5], action)
            self.assertIn(':', row[6], action)

    def test_cpo1_residual_is_the_helpshop_subsystem(self):
        reason = self.row('navi:CPo:1')[5]
        self.assertIn('no mana SPEND site', reason)
        self.assertIn('R037 consumer found in map data', reason)
        self.assertIn('h08A.uman', reason)

    def test_cpo2_and_cpo3_name_the_handlers(self):
        self.assertIn(':63174-:63244', self.row('navi:CPo:2')[5])
        c3 = self.row('navi:CPo:3')[5]
        self.assertIn(':30898-:30931', c3)
        self.assertIn('A0F8', c3)

    def test_upo1_keeps_mco_and_compat_wording(self):
        reason = self.row('navi:UPo:1')[5]
        self.assertIn('mco', reason)
        self.assertIn('compat', reason)
        self.assertIn('timeout_default', reason)

    def test_gpo_reasons_cite_the_decoded_effects(self):
        self.assertIn(':21444-:21467', self.row('navi:gPo:1')[5])
        self.assertIn(':63841-:63865', self.row('navi:gPo:2')[5])
        self.assertIn(':69669-:69695', self.row('navi:gPo:3')[5])

    def test_ppo3_keeps_the_item_and_dx_statement(self):
        reason = self.row('navi:PPo:3')[5]
        modelled, _, residual = reason.partition('not modelled:')
        self.assertIn('A0BV', modelled)
        self.assertIn('A0MA', modelled)
        self.assertIn('UnitDropItem', modelled)      # the evidence that no script line drops it
        self.assertIn('engine inventory surface', residual)
        self.assertIn('dx', residual)


class ExchangeCosts(unittest.TestCase):
    """PPo:3 kompu: the seven charge spend sites and the one earn site, against env.EXCHANGE."""

    SITES = ((10473, 3), (31534, 1), (55044, 3), (56993, 6), (64490, 5), (66256, 2), (69842, 20))

    def test_script_costs(self):
        for ln, cost in self.SITES:
            self.assertIn(f'if GetItemCharges(Yp[', line(ln), ln)
            self.assertIn(f'<{cost} then', line(ln), ln)

    def test_env_table_matches(self):
        from ordr.env import EXCHANGE
        self.assertEqual(sorted(c for c, _h in EXCHANGE.values()), [1, 2, 3, 3, 5, 6, 20])
        self.assertEqual({EXCHANGE[a][0] for a in EXCHANGE}, {c for _l, c in self.SITES})

    def test_one_earn_site(self):
        self.assertIn('if pv[qnF]==3 then', line(15613))
        self.assertIn('SetItemCharges(Yp[qnF],GetItemCharges(Yp[qnF])+1)', line(15614))
        self.assertEqual([i for i, t in enumerate(L, 1) if 'SetItemCharges(Yp[' in t and '+1' in t], [15614])


if __name__ == '__main__':
    unittest.main()
