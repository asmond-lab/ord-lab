"""Bounded fidelity controls; synthetic rounds only, no held-out episodes."""
import argparse
import json
from io import StringIO
from types import SimpleNamespace
from unittest.mock import mock_open
from contextlib import redirect_stdout
import importlib
import unittest
from contextlib import ExitStack
from unittest.mock import patch
from dataclasses import FrozenInstanceError
from pathlib import Path
from ordr import episode as E
from ordr import skills as S

class FidelityTests(unittest.TestCase):
 def config(self, story='off', armor='on'):
  from ordr.fidelity import FidelityConfig
  return FidelityConfig(story_track=story, armor_track=armor)

 def tiny(self, cfg, *, line=False):
  # Synthetic 1-round harness, not a full episode/eval. Real combat code retained.
  with ExitStack() as st:
   st.enter_context(patch.dict(E.END_ROUND, {E.Difficulty.EASY:2}))
   st.enter_context(patch.object(E,'round_seconds',return_value=2.0))
   st.enter_context(patch.object(E,'round_units',return_value=[(1e9,10,0)] if line else []))
   st.enter_context(patch.object(E,'pos_at',return_value=E.LC))
   st.enter_context(patch.object(E,'wisp_pick',return_value='h012'))
   st.enter_context(patch.object(E,'story_stats',return_value=(1.0,10.0)))
   return E.run_easy_episode(500, config=cfg)

 def test_immutable_conservative_default_and_invalid_values(self):
  from ordr.fidelity import FidelityConfig
  c=FidelityConfig(); self.assertEqual((c.story_track,c.armor_track),('off','on'))
  with self.assertRaises(FrozenInstanceError): c.story_track='optimistic-zero-travel'
  with self.assertRaises(ValueError): FidelityConfig(story_track='invented-travel')
  with self.assertRaises(ValueError): FidelityConfig(armor_track='verified-universal')

 def test_stories_off_no_damage_no_rewards_and_no_config_leak(self):
  off=self.tiny(self.config())
  opt=self.tiny(self.config('optimistic-zero-travel','optimistic-e9'))
  off2=self.tiny(self.config())
  for r in (off,off2):
   self.assertEqual(r.extras['story_done'],[])
   self.assertEqual(r.extras['story_damage'],0)
   self.assertEqual(r.extras['story_rewards'],{'gold':0,'wood':0,'select_wisps':0,'random_wisps':0,'specials':0,'uncommons':0})
   self.assertEqual(r.extras['fidelity']['story_track'],'off')
  self.assertGreater(opt.extras['story_damage'],0)
  self.assertGreater(opt.extras['story_rewards']['gold'],0)
  self.assertTrue(opt.extras['story_done'])
  self.assertEqual(off.extras,off2.extras)
  self.assertEqual(S.skills()['h012'].chance,.16)
  self.assertNotIn('h03A',S.skills())

 def test_supported_proc_armor_model_options(self):
  from ordr.skills import proc_combat_damage
  c=self.config(); o=self.config(armor='optimistic-e9'); l=self.config(armor='legacy-all-procs')
  sk=S.skills()['h012']  # QNF :25017-25019 is DAMAGE_TYPE_UNIVERSAL -> no armor in the faithful model
  self.assertEqual(proc_combat_damage(sk,10,c),3000)
  self.assertEqual(proc_combat_damage(sk,10,o),3000)
  self.assertAlmostEqual(proc_combat_damage(sk,10,l),3000*E.armor_mult(10))  # pre-fix model only
  physical=next(s for s in S.skills().values() if s.damage_type=='DAMAGE_TYPE_NORMAL')
  self.assertAlmostEqual(proc_combat_damage(physical,10,c),physical.damage*E.armor_mult(10))
  # the historical candidate tag still bypasses for a spell-tagged NORMAL skill, exactly as before
  tagged=next(s for s in S.skills().values() if s.spell and s.damage_type=='DAMAGE_TYPE_NORMAL')
  self.assertEqual(proc_combat_damage(tagged,10,o),tagged.damage)
  self.assertAlmostEqual(proc_combat_damage(tagged,10,c),tagged.damage*E.armor_mult(10))

 def test_real_line_combat_receives_per_episode_armor_option(self):
  from ordr.skills import proc_combat_damage
  totals=[]
  for track in ('on','optimistic-e9','legacy-all-procs','on'):
   cfg=self.config(armor=track)
   amounts=[]
   def real_damage(skill, armor, selected, state=None):
    amount=proc_combat_damage(skill,armor,selected,state)
    amounts.append(amount)
    return amount
   with patch.object(E,'proc_combat_damage',side_effect=real_damage) as damage:
    self.tiny(cfg,line=True)
   self.assertTrue(damage.called,'synthetic line must trigger supported h012 proc')
   self.assertTrue(all(c.args[2] == cfg for c in damage.call_args_list))
   totals.append(sum(amounts))
  # h012's proc is UNIVERSAL, so the faithful default and the candidate-tag bypass agree, and only the
  # pre-fix all-proc model reduces it by armor
  self.assertEqual(totals[0],totals[1])
  self.assertGreater(totals[0],totals[2])
  self.assertEqual(totals[0],totals[3])

 def test_cli_tracks_explicit_and_provenance_coverage(self):
  from ordr.fidelity import add_fidelity_arguments, config_from_args
  from ordr.skills_extract import unsupported_count
  p=argparse.ArgumentParser(); add_fidelity_arguments(p)
  with self.assertRaises(SystemExit): p.parse_args([])
  ns=p.parse_args(['--story-track','off','--armor-track','on'])
  c=config_from_args(ns); d=c.provenance()
  self.assertEqual(d['story_track'],'off');self.assertEqual(d['armor_track'],'on')
  self.assertEqual(d['unsupported_skill_units'],unsupported_count())
  self.assertIn('unverified',d['damage_status'].lower())
  self.assertIn('partial',d['coverage_status'].lower())
  for name in ('eval_easy','eval_normal'):
   mod=importlib.import_module('scripts.'+name)
   with patch.object(mod,'run_policy_episode',side_effect=AssertionError('must not execute')) as run:
    with self.assertRaises(SystemExit): mod.main(['--split','validation','-n','1'])
    self.assertEqual(mod.main(['--split','final','-n','1','--story-track','off','--armor-track','on']),2)
    run.assert_not_called()


 def test_entrypoints_record_tracks_and_forward_config_without_real_episode(self):
  self.config().provenance()  # load source coverage before mocking output IO
  for name in ('eval_easy','eval_normal'):
   mod=importlib.import_module('scripts.'+name)
   output=mock_open()
   fake=SimpleNamespace(seed=500,win=False,ucz_map=False,ucz_strict=False)
   # Mock ONLY external episode and output boundaries; real parsing/provenance remain.
   # step 30 design change: real entries are refused by eval_preflight (see test_step30_entry_gate, rc=3).
   # This test only checks config forwarding AFTER the gate, so the gate is mocked here (test seam; no production bypass).
   from ordr import eval_preflight as EP
   with patch.object(EP,'require_eval_ready',return_value=None), \
        patch.object(mod,'run_policy_episode',return_value=fake) as run, \
        patch.object(mod.LinearSoftmaxPolicy,'load',return_value=mod.LinearSoftmaxPolicy()), \
        patch.object(mod,'source_identity',return_value={'test-source':'hash'}), \
        patch.object(Path,'open',output), redirect_stdout(StringIO()):
    rc=mod.main(['--split','validation','-n','1','--story-track','off','--armor-track','on','--weights','w.json'])
   self.assertEqual(rc,0)
   self.assertEqual(output.call_args.args[0],'x','preserve historical evidence: exclusive create, never overwrite')
   self.assertEqual(run.call_args.args[0],500)
   self.assertEqual(run.call_args.kwargs['config'],self.config())
   written=''.join(c.args[0] for c in output().write.call_args_list)
   summary=json.loads(written.splitlines()[-1])['summary']
   cfg=summary['provenance']['config']
   self.assertEqual(cfg['fidelity']['story_track'],'off')
   self.assertEqual(cfg['fidelity']['armor_track'],'on')
   self.assertGreater(cfg['fidelity']['unsupported_skill_units'],0)
   self.assertEqual(cfg['source_sha256'],{'test-source':'hash'})
   self.assertEqual(summary['seeds'],[500])
   self.assertEqual(summary['eval_label'],'developmental')
   self.assertFalse(summary['final_gate_certificate'])

if __name__=='__main__':unittest.main()
