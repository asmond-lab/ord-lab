"""Extract the ORDR 2.331 player action entry-point inventory and env coverage.

Usage: python scripts/action_inventory.py [--out scratch/action_inventory]
Deterministic: sorted output, input sha256 recorded. No eval, no training.
"""
import argparse
import json
import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))

from ordr import action_inventory as ai  # noqa: E402
from ordr.objects import UNPACK  # noqa: E402

MAP = pathlib.Path(r'C:/Users/123/Documents/Warcraft III/Maps/Download/ORDR_S2_2.331[R].w3x')
MAP_SHA = 'd79290d342f941b486052762f32180fdca17c9e38562e51767859f0301581976'
INPUTS = {'war3map-recovered.j': None, 'war3map.w3u': False, 'war3map.w3t': False,
          'war3map.w3a': True, 'war3map.w3q': True}


def main(argv=None):
    ap = argparse.ArgumentParser()
    ap.add_argument('--out', default=str(ROOT / 'scratch' / 'action_inventory'))
    a = ap.parse_args(argv)
    out = pathlib.Path(a.out); out.mkdir(parents=True, exist_ok=True)
    sources, parsed, missing = {}, {}, []
    for name, leveled in INPUTS.items():
        p = UNPACK / name
        if not p.exists():
            missing.append(name); continue
        b = p.read_bytes(); sources[name] = ai.sha256_bytes(b)
        parsed[name] = b.decode('utf8', errors='replace') if leveled is None else ai.parse_objects(b, leveled)
    inv = ai.extract_script(parsed['war3map-recovered.j'], 'war3map-recovered.j')
    inv += ai.extract_objects(units=parsed.get('war3map.w3u'), items=parsed.get('war3map.w3t'),
                              abilities=parsed.get('war3map.w3a'), upgrades=parsed.get('war3map.w3q'))
    inv += ai.engine_candidates()
    from ordr import trait_use as tu
    for r in tu.load_map_rows():
        inv.append(ai.make_candidate('trait_use', 'war3map-recovered.j', {'rawcode': r['spell'], 'handler': r['handler']},
            player_entrypoint=True, actor=','.join(r['casters']) or 'unknown', citations=r['citations'],
            cost={'trait_points': r['cost_points']}, preconditions=['FOOD_USED>=4', 'caster has ' + r['spell']],
            effects={'inc_abilities': r['inc_abilities'], 'add_abilities': r['add_abilities'],
                     'removes_cast_ability': r['removes_cast_ability']},
            unresolved=[r['combat_effect_status']]))
    for raw, v in tu.classify_h07a().items():
        inv.append(ai.make_candidate('boss_challenge_summon', 'war3map-recovered.j', {'rawcode': raw, 'boss': v['boss']},
            player_entrypoint=True, actor='h07A', effects={'summons_boss': v['boss'], 'label': v['label']},
            unresolved=['YZo spawn/reward chain not traced', 'tech-max gate timing']))
    inv.sort(key=lambda c: c['stable_id'])
    manifest = ai.env_manifest()
    cov = ai.coverage(inv, manifest)
    map_sha = ai.sha256_bytes(MAP.read_bytes()) if MAP.exists() else 'map_file_missing'
    prov = {'map_path': str(MAP), 'map_sha256': map_sha, 'map_sha256_matches': map_sha == MAP_SHA,
            'inputs_sha256': sources, 'missing_inputs': missing,
            'not_used': ['base-game SLK (unavailable; inherited fields unresolved)', 'war3map.w3d/w3b/w3h (not parsed yet)'],
            'note': 'candidates are evidence of entry points, not executable-verified actions'}
    cats = {}
    for c in inv:
        cats.setdefault(c['category'], 0); cats[c['category']] += 1
    chat = [c for c in inv if c['category'] == 'chat_command']
    summary = {'provenance': prov, 'candidate_counts': dict(sorted(cats.items())),
               'chat_instances': len(chat), 'chat_alias_strings': sum(len(c['params']['aliases']) for c in chat),
               'coverage_totals': cov['totals'], 'coverage_by_category': cov['by_category'],
               'env_unbacked': cov['env_unbacked'], 'env_disabled': cov['env_disabled'],
               'complete_claim': cov['complete_claim'], 'denominator': cov['denominator']}
    dump = lambda o: json.dumps(o, ensure_ascii=False, indent=1, sort_keys=True)
    (out / 'inventory.json').write_text(dump({'provenance': prov, 'candidates': inv}), encoding='utf8')
    (out / 'env_manifest.json').write_text(dump(manifest), encoding='utf8')
    (out / 'coverage.json').write_text(dump({'summary': summary, 'candidates': cov['candidates']}), encoding='utf8')
    print(dump(summary))


if __name__ == '__main__':
    main()
