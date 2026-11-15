"""Player action entry-point inventory for ORDR 2.331 (sub-project 1).

Extracts *candidates* from the recovered JASS and object data. A candidate is evidence that an entry point
exists; it is NOT proof the action is executable in the env. Unknown fields are the literal string 'unknown'.
"""
from __future__ import annotations

import hashlib
import re
import struct

SCHEMA_FIELDS = ('stable_id', 'category', 'player_entrypoint', 'actor', 'target', 'params', 'preconditions',
                 'cost', 'cooldown', 'stock', 'timing', 'effects', 'citations', 'status', 'unresolved')
STATUSES = ('test', 'mapverified', 'partial', 'missing', 'unknown')
U = 'unknown'

ENGINE_COMMANDS = ('move', 'attack', 'attack_ground', 'stop', 'holdposition', 'patrol', 'smart',
                   'select_units', 'control_group_assign', 'control_group_recall')


SYNC_CATEGORIES = ('information_display', 'game_choice_navigation', 'game_choice', 'reward_claim', 'settings',
                   'item_purchase', 'pure_ui', 'unknown')
# Classified from the callback body read in war3map-recovered.j (function line), never from the prefix string.
# effect_verified is False everywhere: a category is not a verified env effect.
SYNC_SEMANTICS = {
    'NAVI_1IDX': ('game_choice_navigation', 'S2I payload = UPo sub-choice 1..3; Dk<20 reject, DW one-time', 'HPo'),
    'NAVI_2IDX': ('game_choice_navigation', 'S2I payload -> gPo 1..3 (Ev gates)', 'qPo'),
    'NAVI_3IDX': ('game_choice_navigation', 'S2I payload -> PPo 1..3', 'oLo'),
    'NAVI_4IDX': ('game_choice_navigation', 'S2I payload -> CPo 1..3', 'ILo'),
    'NAVI_5IDX': ('game_choice_navigation', 'random: NLo=Mto(1,4), WLo=Mto(1,3)', 'ALo'),
    'QUST_INDX': ('game_choice', 'S2I quest slot 0..2 (w1t<0 or >=3 rejected), Dk>=10 rejected, completed quest rejected; swaps with Mto-drawn pool quest', 'B1t'),
    'PAGE_INDX': ('pure_ui', 'S2I 1=next page, 2=prev page; clamps co[p] to 1..Po[p]', 'Twt'),
    'UIPD_EBCL': ('pure_ui', 'no payload read; closes panel (TO[p]=false, local frame)', 'xbF'),
    'UIPB_EBCL': ('pure_ui', 'no payload read; hides frame locally (cj[p]=false)', 'gbF'),
    'UIEM_PICK': ('pure_ui', 'S2I emoji 1..6 (others -> empty texture); local display only', 'F4t'),
    'UIPD_CBCL': ('item_purchase', 'Hbt(payload,",") -> S2I(vS[0]), oo[S2I(vS[1])]; yrF/arF checks then Klo/Dlo; failure shows 상품구매확인 dialog', 'nDo'),
    'UIPD_BYCD': ('item_purchase', 'Hbt(payload,",") -> S2I ids; cost Xto(id) paid in 베리 gE[p]; Dlo grant + TriggerEvaluate(VF)', 'TDo'),
    'UIPD_BYTL': ('settings', 'S2I title id; registered-account check cet(); equips title (Qao) then TriggerEvaluate(VF) (stat side effects unread)', 'aDo'),
    'UIPD_TLCL': ('settings', 'S2I title id; registered-account check cet()', 'IDo'),
    'UIPD_SKCL': ('settings', 'S2I skin raw id; HQo ownership check (VIP skin rule)', 'Nlo'),
    'LogIn': ('settings', 'raw string payload; rejected in single mode (NO=false) and while a login is pending', 'eYF'),
    'CMBT_INDX': ('unknown', 'S2I sub-index dispatching N6t/auo/... (216-line body not fully read)', 'RKo'),
    'CODE_LOAD': ('unknown', 'direct registration, callback code vars fH not resolved', None),
    'CODE_LADD': ('unknown', 'direct registration, callback code vars tB not resolved', None),
    'CODE_SAVE': ('unknown', 'direct registration, callback code vars oB not resolved', None),
}


def sync_registry(text: str):
    """Custom-UI sync events: AcF(prefix, code) (BlzTriggerRegisterPlayerSyncEvent for Player(0..3)) and direct
    BlzTriggerRegisterPlayerSyncEvent calls. NAVI_kIDX are 항법 player choices; every other prefix is 'unknown'
    (it may be UI state transfer, not a player game action)."""
    lines = text.split('\n')
    code = {}
    for l in lines:
        m = re.match(r'set (\w+)=function (\w+)', l)
        if m:
            code[m.group(1)] = m.group(2)
    fline = {}
    for i, l in enumerate(lines, 1):
        fm = re.match(r'function (\w+) takes', l)
        if fm:
            fline.setdefault(fm.group(1), i)
    out = []
    for i, l in enumerate(lines, 1):
        m = re.search(r'call AcF\("([^"]+)",(\w+)\)', l)
        if m:
            p = m.group(1)
            out.append({'prefix': p, 'code_var': m.group(2), 'function': code.get(m.group(2)), 'line': i,
                        'via': 'AcF', 'classification': 'player_choice_navigation' if re.fullmatch(r'NAVI_\dIDX', p) else 'unknown'})
        elif 'BlzTriggerRegisterPlayerSyncEvent(' in l and 'scF' not in l:
            m2 = re.search(r'BlzTriggerRegisterPlayerSyncEvent\([^,]+,[^,]+,"?([^,"]+)"?', l)
            out.append({'prefix': m2.group(1) if m2 else '?', 'code_var': None, 'function': None, 'line': i,
                        'via': 'direct', 'classification': 'unknown'})
    for x in out:
        cat, param, fn = SYNC_SEMANTICS.get(x['prefix'], ('unknown', 'not read', None))
        if x['function'] and fn and x['function'] != fn:
            cat, param = 'unknown', f"callback {x['function']} differs from read {fn}"
        x.update(category=cat, param=param, function_line=fline.get(x['function']), effect_verified=False)
    return out


def make_candidate(category, source, params, *, player_entrypoint, actor=U, citations=(), status='partial',
                   unresolved=(), key=None, **extra):
    key = key if key is not None else '|'.join(f'{k}={params[k]}' for k in sorted(params) if k != 'aliases')
    sid = f'{category}:{actor}:{key}'
    c = {f: U for f in SCHEMA_FIELDS}
    c.update(stable_id=sid, category=category, player_entrypoint=player_entrypoint, actor=actor,
             params=params, citations=list(citations), status=status, unresolved=sorted(set(unresolved)))
    c.update(extra)
    return c


def _rc(hexval):
    return bytes.fromhex(hexval).decode('latin1')


def _cite(source, lineno, snippet):
    return {'source': source, 'line': lineno, 'snippet': snippet}


_FUNC = re.compile(r'^function (\w+) takes (.*?) returns')
_EVENT = re.compile(r'TriggerRegister\w*\((?:[^()]|\([^()]*\))*?(EVENT_[A-Z_]+)')
_CHAT_DIRECT = re.compile(r'TriggerRegisterPlayerChatEvent\([^,]+,[^,]+,(\w+|"[^"]*"),(true|false|\w+)\)')
_ISSUE = re.compile(r'(?<!\w)(Issue\w*Order\w*)\([^"]*"(\w+)"')
_ORDER_CMP = re.compile(r'GetIssuedOrderId\(\)==OrderId\("(\w+)"\)')
_SPELL = re.compile(r'GetSpellAbilityId\(\)==\$([0-9a-fA-F]{8})')
_RES = re.compile(r'GetResearched\(\)==\$([0-9a-fA-F]{8})')
_SOLD = re.compile(r'GetUnitTypeId\(GetSoldUnit\(\)\)==\$([0-9a-fA-F]{8})')
_ITEM = re.compile(r'GetItemTypeId\(GetManipulatedItem\(\)\)==\$([0-9a-fA-F]{8})')
_DIALOG = re.compile(r'DialogAddButton\([^,]+,"([^"]*)"')
LIBRARY_EVENT_THRESHOLD = 2  # per-function distinct generic unit events making it a registration helper


def extract_script(text: str, source: str):
    lines = text.splitlines()
    funcs, cur = {}, None
    for i, ln in enumerate(lines, 1):
        m = _FUNC.match(ln)
        if m:
            cur = m.group(1)
            funcs[cur] = {'start': i, 'params': m.group(2), 'events': set(), 'chat_param': None}
        if cur is None:
            continue
        for ev in _EVENT.findall(ln):
            funcs[cur]['events'].add(ev)
        mc = _CHAT_DIRECT.search(ln)
        if mc and not mc.group(1).startswith('"'):
            pnames = [p.split()[-1] for p in funcs[cur]['params'].split(',') if p.strip() and p.strip() != 'nothing']
            if mc.group(1) in pnames:
                funcs[cur]['chat_param'] = (pnames.index(mc.group(1)), pnames, i, ln.strip())
    wrappers = {n: f for n, f in funcs.items() if f['chat_param']}
    out = {}

    def add(c):
        if c['stable_id'] in out:
            out[c['stable_id']]['citations'] += c['citations']
        else:
            out[c['stable_id']] = c

    cur = None
    for i, ln in enumerate(lines, 1):
        m = _FUNC.match(ln)
        if m:
            cur = m.group(1)
        s = ln.strip()
        for w, f in wrappers.items():
            mw = re.search(r'call ' + w + r'\((.*)\)\s*$', s)
            if mw:
                args = [a.strip() for a in re.findall(r'"[^"]*"|[^,]+', mw.group(1))]
                idx = f['chat_param'][0]
                if len(args) == len(f['chat_param'][1]) and args[idx].startswith('"'):
                    handler = args[-1]
                    alias = args[idx].strip('"')
                    sid_key = f'handler={handler}'
                    sid = f'chat_command:player:{sid_key}'
                    if sid in out:
                        out[sid]['params']['aliases'] = sorted(set(out[sid]['params']['aliases'] + [alias]))
                        out[sid]['params']['exact_match'] = sorted(set(out[sid]['params']['exact_match'] + [args[idx + 1]]))
                        out[sid]['citations'].append(_cite(source, i, s))
                    else:
                        add(make_candidate('chat_command', source,
                                           {'handler': handler, 'aliases': [alias], 'wrapper': w,
                                            'exact_match': [args[idx + 1]],
                                            'wrapper_registration_line': f['chat_param'][2]},
                                           player_entrypoint=True, actor='player', key=sid_key,
                                           citations=[_cite(source, i, s)], unresolved=['handler_effect_not_traced']))
        md = _CHAT_DIRECT.search(s)
        if md and md.group(1).startswith('"'):
            add(make_candidate('chat_command', source, {'aliases': [md.group(1).strip('"')], 'handler': U},
                               player_entrypoint=True, actor='player', key=f'literal={md.group(1)}',
                               citations=[_cite(source, i, s)], unresolved=['handler_effect_not_traced']))
        for fn, order in _ISSUE.findall(s):
            add(make_candidate('map_issued_order', source, {'order': order, 'native': fn}, player_entrypoint=False,
                               actor='map_script', citations=[_cite(source, i, s)], status='mapverified'))
        for order in _ORDER_CMP.findall(s):
            add(make_candidate('order_reaction', source, {'order': order}, player_entrypoint=U,
                               actor='player_or_engine', citations=[_cite(source, i, s)],
                               unresolved=['issuer_may_be_engine_or_map']))
        for cat, rx in (('spell_reaction', _SPELL), ('research_reaction', _RES), ('sold_reaction', _SOLD),
                        ('item_use_reaction', _ITEM)):
            for hx in rx.findall(s):
                add(make_candidate(cat, source, {'rawcode': _rc(hx)}, player_entrypoint=U,
                                   citations=[_cite(source, i, s)],
                                   unresolved=['callback_evidence_only_not_player_confirmed']))
        for label in _DIALOG.findall(s):
            add(make_candidate('dialog_button', source, {'label': label}, player_entrypoint=True,
                               actor='player', citations=[_cite(source, i, s)],
                               unresolved=['button_handler_not_traced']))
        if cur and cur in funcs:
            for ev in _EVENT.findall(s):
                lib = len(funcs[cur]['events']) >= LIBRARY_EVENT_THRESHOLD and ev.startswith('EVENT_PLAYER_UNIT')
                add(make_candidate('event_registration', source, {'event': ev, 'function': cur},
                                   player_entrypoint=False, actor='map_script', citations=[_cite(source, i, s)],
                                   status='unknown', boilerplate=lib))
    return [out[k] for k in sorted(out)]


def parse_objects(data: bytes, leveled: bool):
    """WC3 object-mod (v2) parser; leveled=True for w3a/w3d/w3q. Raises unless the whole file is consumed."""
    pos = 4
    objs = {}
    for table in range(2):
        (count,) = struct.unpack_from('<I', data, pos)
        pos += 4
        for _ in range(count):
            orig = data[pos:pos + 4].decode('latin1')
            new = data[pos + 4:pos + 8].decode('latin1')
            pos += 8
            (mods,) = struct.unpack_from('<I', data, pos)
            pos += 4
            fields = {}
            for _m in range(mods):
                fid = data[pos:pos + 4].decode('latin1')
                (ftype,) = struct.unpack_from('<I', data, pos + 4)
                pos += 8
                level = 0
                if leveled:
                    level, _dp = struct.unpack_from('<II', data, pos)
                    pos += 8
                if ftype == 0:
                    (val,) = struct.unpack_from('<i', data, pos); pos += 4
                elif ftype in (1, 2):
                    (val,) = struct.unpack_from('<f', data, pos); pos += 4
                elif ftype == 3:
                    end = data.index(b'\x00', pos)
                    val = data[pos:end].decode('utf8', errors='replace'); pos = end + 1
                else:
                    raise ValueError(f'unknown field type {ftype} at {pos}')
                pos += 4
                fields[fid if not level else f'{fid}@{level}'] = val
            oid = new if table == 1 and new.strip('\x00') else orig
            objs[oid] = {'base': orig, 'custom': table == 1, 'fields': fields}
    if pos != len(data):
        raise ValueError(f'object parse stopped at {pos}, file is {len(data)}')
    return objs


_UNIT_LISTS = (('useu', 'shop_sells_unit'), ('usei', 'shop_sells_item'), ('ures', 'research_button'),
               ('uabi', 'unit_ability'), ('uhab', 'hero_ability'), ('utra', 'trains_unit'),
               ('ubui', 'builds_unit'), ('uupt', 'upgrades_to'), ('umki', 'makes_item'))


def extract_objects(units=None, items=None, abilities=None, upgrades=None, source='war3map.w3u',
                    item_source='war3map.w3t', ability_source='war3map.w3a', upgrade_source='war3map.w3q'):
    out = []
    for uid, o in sorted((units or {}).items()):
        unres = [] if o['custom'] and False else ([f"base:{o['base']}"] if o['custom'] else ['standard_object'])
        unres.append('inherited_fields_from_base_slk_unavailable')
        for fid, cat in _UNIT_LISTS:
            val = o['fields'].get(fid)
            if not isinstance(val, str) or not val:
                continue
            for raw in [r.strip() for r in val.split(',') if r.strip()]:
                pe = U if cat in ('unit_ability', 'hero_ability') else True
                out.append(make_candidate(cat, source, {'rawcode': raw, 'field': fid}, player_entrypoint=pe,
                                          actor=uid, citations=[{'source': source, 'object': uid, 'field': fid,
                                                                 'value': val}], unresolved=unres))
    for iid, o in sorted((items or {}).items()):
        f = o['fields']
        out.append(make_candidate('item_object', item_source, {'rawcode': iid,
                                  'abilities': f.get('iabi', U), 'uses': f.get('iuse', U),
                                  'cost_gold': f.get('igol', U), 'cost_wood': f.get('ilum', U)},
                                  player_entrypoint=True, actor='item_holder', key=f'rawcode={iid}',
                                  citations=[{'source': item_source, 'object': iid}],
                                  unresolved=['base:' + o['base'], 'inherited_fields_from_base_slk_unavailable']))
    for aid, o in sorted((abilities or {}).items()):
        out.append(make_candidate('ability_object', ability_source, {'rawcode': aid, 'base': o['base']},
                                  player_entrypoint=False, actor=U, key=f'rawcode={aid}',
                                  citations=[{'source': ability_source, 'object': aid}],
                                  unresolved=['manual_or_passive_unknown', 'inherited_fields_from_base_slk_unavailable']))
    for rid, o in sorted((upgrades or {}).items()):
        out.append(make_candidate('upgrade_object', upgrade_source, {'rawcode': rid, 'base': o['base']},
                                  player_entrypoint=False, actor=U, key=f'rawcode={rid}',
                                  citations=[{'source': upgrade_source, 'object': rid}],
                                  unresolved=['inherited_fields_from_base_slk_unavailable']))
    return out


def engine_candidates():
    return [make_candidate('engine_native_command', 'wc3_engine', {'order': o}, player_entrypoint=True,
                           actor='selected_units', status='unknown',
                           unresolved=['engine_builtin_not_extracted_from_map']) for o in ENGINE_COMMANDS]


def sha256_bytes(b):
    return hashlib.sha256(b).hexdigest()


EXPLICIT_ENV_RAW = {'buy_h0az': 'H0AZ', 'buy_rare': 'H0B0'}  # buy_rare: Kdt(13,$48304230,Fxt), Fxt=JnF  # episode.HIGH_COST comment 'H0AZ ugol 500'; w3u h062 useu


def env_manifest():
    """Map every env action key to candidate (category, rawcode) evidence. No guessing: unmapped -> []."""
    from ordr.env import EpisodeEnv
    from ordr import episode as ep
    import ordr.linear_policy as lp
    env = EpisodeEnv(); env.reset(1000)
    m = env.mask()
    keys = sorted(k for k, v in m.items() if not isinstance(v, list))
    rows = []
    policy_static = set(lp.STATIC_ACTIONS) | set(getattr(lp, 'EXTRA_ACTIONS', ()))
    for k in keys:
        if k.startswith('hidden:') or k in ('portal_story_entry', 'portal_story_return', 'story_attack'):
            exposure = 'disabled'
        elif m[k] == 'folded_into_advance':
            exposure = 'folded_into_advance'
        elif k in policy_static or k.startswith('quest:'):
            exposure = 'policy'
        else:
            exposure = 'legacy_only'
        maps = []
        mm = re.fullmatch(r'(?:gamble|buy)_(h0\w\w)', k, flags=re.I)
        if mm:
            raw = mm.group(1)
            raw = raw[:2] + raw[2:].upper()
            maps = [(cat, x) for x in sorted({mm.group(1), raw}) for cat in ('shop_sells_unit', 'trains_unit')]
        if k in EXPLICIT_ENV_RAW:  # case-exact rawcode with citation (h062 useu lists 'H0AZ')
            maps = [(cat, EXPLICIT_ENV_RAW[k]) for cat in ('shop_sells_unit', 'trains_unit')]
        if k == 'sell_ship':
            maps = [('sold_reaction', ep.SHIP), ('object', ep.SHIP)]
        rows.append({'env_action': k, 'exposure': exposure, 'maps_to': maps})
    for f in sorted(lp.FUSE_INDEX):
        rows.append({'env_action': f'fuse:{f}', 'exposure': 'policy', 'maps_to': [('spell_reaction', f), ('ability_object', f), ('unit_ability', f)]})
    for r in sorted(lp.RESEARCH_INDEX):
        rows.append({'env_action': f'research:{r}', 'exposure': 'policy', 'maps_to': [('research_button', r), ('research_reaction', r), ('upgrade_object', r)]})
    rows.append({'env_action': '<legacy auto paths>', 'exposure': 'auto_strategy',
                 'maps_to': [], 'note': 'apply_unexposed_before/after_select, in-combat auto shop/research (legacy), '
                                         'policy_driver teacher deferral; not policy actions'})
    return rows


def coverage(inventory, manifest):
    index = {}
    for c in inventory:
        raw = c['params'].get('rawcode')
        if raw:
            index.setdefault((c['category'], raw), []).append(c['stable_id'])
    mapped, unbacked, disabled = {}, [], []
    for row in manifest:
        if row['exposure'] == 'disabled':
            disabled.append(row['env_action']); continue
        if row['exposure'] == 'auto_strategy':
            continue
        hits = []
        objects_only = True
        for cat, raw in row['maps_to']:
            if cat == 'object':
                continue
            hits += index.get((cat, raw), [])
        if hits:
            for h in hits:
                mapped.setdefault(h, []).append(row['env_action'])
        else:
            unbacked.append(row['env_action'])
    cands = []
    for c in inventory:
        if c['stable_id'] in mapped:
            cov = 'env_mapped'
        elif c['player_entrypoint'] is False:
            cov = 'not_player_entrypoint'
        elif c['player_entrypoint'] == U:
            cov = 'unconfirmed_entrypoint_not_in_env'
        else:
            cov = 'missing_in_env'
        cands.append({'stable_id': c['stable_id'], 'category': c['category'], 'coverage': cov,
                      'env_actions': sorted(mapped.get(c['stable_id'], []))})
    tot = {}
    for c in cands:
        tot[c['coverage']] = tot.get(c['coverage'], 0) + 1
    tot['unclassified'] = sum(1 for c in cands if c['coverage'] not in ('env_mapped', 'missing_in_env', 'not_player_entrypoint', 'unconfirmed_entrypoint_not_in_env'))
    by_cat = {}
    for c in cands:
        d = by_cat.setdefault(c['category'], {})
        d[c['coverage']] = d.get(c['coverage'], 0) + 1
    return {'candidates': cands, 'totals': tot, 'by_category': dict(sorted(by_cat.items())),
            'env_unbacked': sorted(unbacked), 'env_disabled': sorted(disabled),
            'denominator': 'player_entrypoint candidates extracted from recovered.j + custom object data + engine list; '
                           'NOT a proven-complete action set',
            'complete_claim': False}


