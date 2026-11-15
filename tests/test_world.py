"""Step 10: map geometry provenance + per-unit position state + known-only individual portal transitions."""
import struct, unittest
from ordr import world as W, portals as P, episode as ep
from test_wildcard_autonomy import auto_env


class Inputs(unittest.TestCase):
    def test_manifest_exact_files(self):
        m = W.input_manifest()
        for f in ('war3map.w3e', 'war3map.wpm', 'war3map.w3i', 'war3map.doo', 'war3map-recovered.j'):
            self.assertTrue(m[f]['exists'], f); self.assertEqual(len(m[f]['sha256']), 64)
        for f in ('war3map.w3r', 'war3mapUnits.doo'):
            self.assertFalse(m[f]['exists'], f)

    def test_w3e_header(self):
        h = W.parse_w3e_header(W.read_unpack('war3map.w3e'))
        self.assertEqual((h['version'], h['tileset'], h['width'], h['height']), (11, 'A', 193, 193))
        self.assertEqual(h['axes'], 'x east, y north; world = offset + 128*corner_index')

    def test_wpm_header(self):
        h = W.parse_wpm(W.read_unpack('war3map.wpm'))
        self.assertEqual((h['version'], h['width'], h['height'], h['cells']), (0, 768, 768, 768 * 768))
        self.assertFalse(h['truncated']); self.assertEqual(h['cell_size'], 32)
        self.assertEqual(h['pathfinding_supported'], False)

    def test_malformed(self):
        for bad in (b'', b'MP3W', b'XXXX' + bytes(12), b'MP3W' + struct.pack('<iii', 0, 768, 768) + b'\x00' * 10,
                    b'MP3W' + struct.pack('<iii', 0, -1, 5), b'MP3W' + struct.pack('<iii', 0, 1 << 20, 1 << 20)):
            with self.assertRaises(W.MapFormatError):
                W.parse_wpm(bad)
        for bad in (b'', b'W3E!' + b'\x00' * 3, b'W3E!' + struct.pack('<i', 11) + b'A' + struct.pack('<ii', 1, 99999)):
            with self.assertRaises(W.MapFormatError):
                W.parse_w3e_header(bad)


class Geometry(unittest.TestCase):
    def test_rects_with_line(self):
        r = W.rects()
        self.assertEqual(len(r), 143)
        self.assertEqual(r['Sc']['rect'], P.ENTRY_REGIONS[0]); self.assertEqual(r['Sc']['line'], 81290)
        self.assertEqual(r['jc']['rect'], P.STORY_PADS[0]); self.assertEqual(r['Oc']['rect'], P.OC_RECT)
        self.assertEqual(r['hc']['rect'], P.EXIT_REGION)

    def test_start_locations(self):
        s = W.start_locations()
        self.assertEqual(s[0], {'xy': (-3776.0, 4480.0), 'line': 84095})
        self.assertEqual(len(s), 9)

    def test_rect_bounds_inclusive(self):
        self.assertTrue(P.rect_contains(P.ENTRY_REGIONS[0], -3392.0, 5120.0))
        self.assertFalse(P.rect_contains(P.ENTRY_REGIONS[0], -3392.01, 5000.0))

    def test_motion_fields_unknown_not_defaulted(self):
        f = W.motion_fields('h05C')
        for k in ('umvs', 'umvt', 'umvr', 'ucol'):
            self.assertIn(k, f)
            self.assertTrue(f[k] is None or isinstance(f[k], str))
        self.assertEqual(f['source'], 'war3map.w3u modified fields only (no base SLK inheritance)')


class Positions(unittest.TestCase):
    def test_creation_sites(self):
        e = auto_env(); e.res['gold'] = 10 ** 6; e.res['wood'] = 50
        st = e.rng.getstate(); e2 = auto_env(); e2.res['gold'] = 10 ** 6; e2.res['wood'] = 50
        e.step('gamble_h06D'); e2.step('gamble_h06D')
        self.assertEqual(e.rng.getstate(), e2.rng.getstate())  # no extra draws
        o = e.observe()
        for u in o['units']:
            p = u['position']
            self.assertIn(p['state'], ('known_created', 'unknown'))
        if len(e.army) > 0 and e.army[-1].raw:
            p = e.world.position(e.army[-1].uid)
            if p['state'] == 'known_created':
                self.assertEqual(p['xy'], (-3776.0, 4480.0)); self.assertIn(':33786', p['source'])

    def test_initial_units_unknown(self):
        # step38 item 2: the starting wisps are Zyt picks created at aPt :8119-:8134 (traced), so they are known_created
        o = auto_env().observe()
        self.assertTrue(all(u['position']['state'] == 'known_created' for u in o['units']))
        self.assertTrue(all('aPt' in u['position']['source'] for u in o['units']))

    def test_round_resolution_invalidates(self):
        e = auto_env(); e.res['gold'] = 10 ** 6; e.res['wood'] = 50; e.step('gamble_h06D'); e.observe()
        e.step('advance'); e.observe()
        self.assertTrue(all(e.world.position(a.uid)['state'] == 'unknown' for a in e.army))


class PortalTransition(unittest.TestCase):
    def fixture_world(self):
        w = W.World()
        w.set_known(1, P.rect_center(P.ENTRY_REGIONS[0]), 'TEST FIXTURE: placed in Sc')
        w.set_known(2, P.rect_center(P.ENTRY_REGIONS[0]), 'TEST FIXTURE: placed in Sc')
        w.set_known(3, (0.0, 0.0), 'TEST FIXTURE')
        return w

    def test_single_unit_entry(self):
        w = self.fixture_world()
        r = W.portal_enter(w, 1, player_id=0, ct=0, la=0)
        self.assertTrue(r['accepted'])
        self.assertEqual(w.position(1)['xy'], P.rect_center(P.STORY_PADS[0]))
        self.assertEqual(w.position(1)['order'], 'stop'); self.assertEqual(w.position(1)['zone'], 'story_pad_p0')
        self.assertEqual(w.position(2)['xy'], P.rect_center(P.ENTRY_REGIONS[0]))  # the other unit stays
        self.assertFalse(r['attack_blocked_permanently'])

    def test_blocked_no_change(self):
        w = self.fixture_world(); before = w.snapshot()
        for kw in ({'uid': 3, 'ct': 0, 'la': 0}, {'uid': 1, 'ct': 1, 'la': 0}, {'uid': 1, 'ct': 0, 'la': None}, {'uid': 9, 'ct': 0, 'la': 0}):
            uid = kw.pop('uid')
            self.assertFalse(W.portal_enter(w, uid, player_id=0, **kw)['accepted'])
            self.assertEqual(w.snapshot(), before)

    def test_unknown_position_rejected(self):
        w = W.World(); w.set_unknown(5, 'env lane-station assumption')
        r = W.portal_enter(w, 5, player_id=0, ct=0, la=0)
        self.assertEqual((r['accepted'], r['reason']), (False, 'position_unknown'))

    def test_return(self):
        w = W.World(); w.set_known(4, P.rect_center(P.EXIT_REGION), 'TEST FIXTURE: in hc')
        r = W.portal_return(w, 4, player_id=0)
        self.assertTrue(r['accepted']); self.assertEqual(w.position(4)['xy'], (-3776.0, 4480.0))


class EnvMask(unittest.TestCase):
    def test_production_portal_actions_zero(self):
        e = auto_env(); e.res['gold'] = 10 ** 6; e.res['wood'] = 50; e.step('gamble_h06D')
        m = e.mask()
        self.assertEqual([k for k in m if k.startswith('portal_enter:') or k.startswith('portal_return:')], [])
        self.assertEqual(m['portal_story_entry'], 'UNKNOWN')


if __name__ == '__main__':
    unittest.main()
