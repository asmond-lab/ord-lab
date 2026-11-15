"""Action entry-point inventory: fixture tests (no real-map numbers hard-coded)."""
import hashlib
import struct
import unittest

from ordr import action_inventory as ai

JASS = '''function lib takes nothing returns nothing
call TriggerRegisterPlayerUnitEvent(t,p,EVENT_PLAYER_UNIT_SELL,null)
call TriggerRegisterPlayerUnitEvent(t,p,EVENT_PLAYER_UNIT_DEATH,null)
endfunction
function reg takes string s,boolean b,code c returns nothing
local integer i=0
loop
exitwhen i>=4
call TriggerRegisterPlayerChatEvent(tt,Player(i),s,b)
set i=i+1
endloop
endfunction
function h1 takes nothing returns boolean
return GetSpellAbilityId()==$41303035
endfunction
function h2 takes nothing returns nothing
call IssueImmediateOrder(u,"stop")
if GetIssuedOrderId()==OrderId("smart") then
endif
if GetResearched()==$52303032 then
endif
if GetUnitTypeId(GetSoldUnit())==$68303630 then
endif
endfunction
function main takes nothing returns nothing
call reg("tigercombo",true,y0)
call reg("tiger",true,y0)
call reg("sabo",false,d0)
set b=DialogAddButton(dlg,"Easy",0)
endfunction
'''


def by_cat(inv, cat):
    return [c for c in inv if c['category'] == cat]


class ScriptExtraction(unittest.TestCase):
    def setUp(self):
        self.inv = ai.extract_script(JASS, 'fixture.j')

    def test_chat_alias_dedup(self):
        chats = by_cat(self.inv, 'chat_command')
        self.assertEqual(len(chats), 2)
        tiger = [c for c in chats if c['params']['handler'] == 'y0'][0]
        self.assertEqual(sorted(tiger['params']['aliases']), ['tiger', 'tigercombo'])
        self.assertEqual(tiger['params']['wrapper'], 'reg')
        self.assertEqual(tiger['status'], 'partial')
        self.assertEqual(tiger['effects'], 'unknown')

    def test_map_issued_order_is_not_player(self):
        issued = by_cat(self.inv, 'map_issued_order')
        self.assertEqual([c['params']['order'] for c in issued], ['stop'])
        self.assertFalse(issued[0]['player_entrypoint'])
        smart = by_cat(self.inv, 'order_reaction')
        self.assertEqual(smart[0]['params']['order'], 'smart')
        self.assertEqual(smart[0]['player_entrypoint'], 'unknown')  # callback evidence only

    def test_reactions(self):
        self.assertEqual(by_cat(self.inv, 'spell_reaction')[0]['player_entrypoint'], 'unknown')
        self.assertEqual(by_cat(self.inv, 'spell_reaction')[0]['params']['rawcode'], 'A005')
        self.assertEqual(by_cat(self.inv, 'research_reaction')[0]['params']['rawcode'], 'R002')
        self.assertEqual(by_cat(self.inv, 'sold_reaction')[0]['params']['rawcode'], 'h060')
        self.assertEqual(by_cat(self.inv, 'dialog_button')[0]['params']['label'], 'Easy')

    def test_citation_validity(self):
        lines = JASS.splitlines()
        for c in self.inv:
            for cit in c['citations']:
                self.assertEqual(cit['source'], 'fixture.j')
                self.assertIn(cit['snippet'], lines[cit['line'] - 1])

    def test_unknown_fields_explicit(self):
        for c in self.inv:
            for f in ai.SCHEMA_FIELDS:
                self.assertIn(f, c)
                self.assertNotIn('TODO', str(c[f]))

    def test_deterministic_and_stable_ids(self):
        again = ai.extract_script(JASS, 'fixture.j')
        self.assertEqual(self.inv, again)
        ids = [c['stable_id'] for c in self.inv]
        self.assertEqual(len(ids), len(set(ids)))

    def test_source_change_tracked(self):
        changed = ai.extract_script(JASS.replace('"sabo"', '"sabo2"'), 'fixture.j')
        old = {c['stable_id'] for c in self.inv}
        new = {c['stable_id'] for c in changed}
        self.assertEqual(old, new)  # stable id keyed on handler, alias set changes
        sabo = [c for c in changed if c['params'].get('handler') == 'd0'][0]
        self.assertEqual(sabo['params']['aliases'], ['sabo2'])

    def test_event_library_is_boilerplate(self):
        ev = by_cat(self.inv, 'event_registration')
        self.assertTrue(ev)
        self.assertTrue(all(not c['player_entrypoint'] for c in ev))


def _w3u(objs, leveled=False):
    out = struct.pack('<I', 2)
    out += struct.pack('<I', 0)
    out += struct.pack('<I', len(objs))
    for orig, new, fields in objs:
        out += orig.encode() + new.encode() + struct.pack('<I', len(fields))
        for fid, val in fields:
            out += fid.encode() + struct.pack('<I', 3)
            if leveled:
                out += struct.pack('<II', 0, 0)
            out += val.encode() + b'\x00' + b'\x00\x00\x00\x00'
    return out


class ObjectExtraction(unittest.TestCase):
    def test_shop_sales_research_and_unresolved_base(self):
        units = ai.parse_objects(_w3u([('hfoo', 'h06B', [('useu', 'h001,h002'), ('ures', 'R002'), ('uabi', 'A005')])]), leveled=False)
        inv = ai.extract_objects(units=units, source='u.w3u')
        cats = sorted({c['category'] for c in inv})
        self.assertIn('shop_sells_unit', cats)
        self.assertIn('research_button', cats)
        self.assertIn('unit_ability', cats)
        sells = [c for c in inv if c['category'] == 'shop_sells_unit']
        self.assertEqual(sorted(c['params']['rawcode'] for c in sells), ['h001', 'h002'])
        self.assertTrue(all(c['actor'] == 'h06B' for c in sells))
        self.assertIn('base:hfoo', sells[0]['unresolved'])

    def test_leveled_parser_consumes_file(self):
        data = _w3u([('AHbz', 'A005', [('anam', 'x')])], leveled=True)
        objs = ai.parse_objects(data, leveled=True)
        self.assertEqual(objs['A005']['fields']['anam'], 'x')


class CoverageMapping(unittest.TestCase):
    def test_env_action_cannot_claim_missing_candidate(self):
        inv = [ai.make_candidate('spell_reaction', 'fixture.j', {'rawcode': 'A005'}, player_entrypoint=True),
               ai.make_candidate('chat_command', 'fixture.j', {'handler': 'y0', 'aliases': ['x']}, player_entrypoint=True)]
        manifest = [{'env_action': 'fuse:A005', 'exposure': 'policy', 'maps_to': [('spell_reaction', 'A005')]},
                    {'env_action': 'fuse:ZZZZ', 'exposure': 'policy', 'maps_to': [('spell_reaction', 'ZZZZ')]},
                    {'env_action': 'hidden:x', 'exposure': 'disabled', 'maps_to': []}]
        cov = ai.coverage(inv, manifest)
        st = {c['stable_id']: c['coverage'] for c in cov['candidates']}
        self.assertEqual(sorted(st.values()), ['env_mapped', 'missing_in_env'])
        self.assertEqual(cov['env_unbacked'], ['fuse:ZZZZ'])
        self.assertEqual(cov['env_disabled'], ['hidden:x'])
        self.assertEqual(cov['totals']['unclassified'], 0)
        self.assertFalse(cov['complete_claim'])


if __name__ == '__main__':
    unittest.main()
