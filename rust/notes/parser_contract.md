# ordr parser contract (Python -> Rust byte-for-byte port)

Scope: the read-only parsers that turn Warcraft III map bytes / recovered JASS text into the structures the
simulator consumes. Every statement below was read off the Python source at the line numbers given, and every
number in section E was measured on the pinned inputs in section 0.

Status of the two files the brief named but which do not exist:

* `ordr/nav*.py` -> the module is **`ordr/navigation.py`** (there is no `nav.py` / `navi.py`). Documented below.
* `ordr/rule_check.py` -> **does not exist**. The citation rule lives in `tests/test_all_citations_resolve.py`
  plus a byte-level copy in `ordr/shop_h062.py:30-31`. Documented in section B.

---

## 0. Pinned inputs

All paths resolve from `ordr.objects.UNPACK = Path(__file__).resolve().parents[1] / "waves" / "ordr-2331-rules" / "unpack"`
(`ordr/objects.py:6`), i.e. `<repo>/waves/ordr-2331-rules/unpack`.

| file | bytes | sha256 |
|---|---|---|
| `war3map.w3u` | 831562 | `d70db5f364589966b966edd2cf80f3b4768a78dd381ce5acaa3c23c7e38021cb` |
| `war3map.w3a` | 660257 | `cf5733831e5da03cd24d3fdd26b5fdd9e5c71c2ab5d0e5937ae803c4f2226a3c` |
| `war3map.w3t` | 3948 | `f483566071b240a928d970d7caa9edb9d06c221a5764aab7abeed1e35eb37c6d` |
| `war3map.w3q` | 62680 | `d146eeb452266d567f77b6295f39a8a196d2d458524a4cd559224e7d019882eb` |
| `war3map.w3d` | 10015 | `fd6564c031546bea274ea810ec61f535154a1502746cb278951f2f72c2929023` |
| `war3map.w3b` | 2611 | `097cb54cfe87e7ca95f2e560bfb2e4f58847825d689ce9297f0d4a2f4a1a1c4c` |
| `war3map.wts` | 1830662 | `f3a2ec1f8f30e6c500540f4264aa6f49aa6d4c6e7ed966a8bddc34f448822a76` |
| `war3map-recovered.j` | 3127135 | `e0f193b1924d0f53e33bb4d2c1f64e76d1bb47fe23cd723d0eea7bb44a0cbbcb` |

Text facts that the port must reproduce exactly:

* `war3map-recovered.j` is **100% valid UTF-8, LF-only** (0 CRLF, 86735 LF, 0 U+FFFD after decode). All the
  regexes below therefore match on `\n`, and a CRLF-normalising read would break every multi-line regex.
* `war3map.wts` is **not** valid UTF-8: 3 invalid byte sequences, decoded with `errors='replace'` into 3 U+FFFD.
  The file is CRLF (72751 CRLF of 72751 LF) and starts with a UTF-8 BOM.
* Python `bytes.decode('utf-8','replace')` and WHATWG/Rust lossy decoding are **byte-identical on both files**
  once the BOM is preserved: sha256 of the re-encoded text is
  `72e5b6b3413d1c6ce551c00660e922f10d911ec32b5a8182146d53c88f029818` (wts) and
  `e0f193b1924d0f53e33bb4d2c1f64e76d1bb47fe23cd723d0eea7bb44a0cbbcb` (script), matching Python exactly.
  A Rust port must therefore keep the leading U+FEFF (do not use a BOM-stripping reader) and use
  `String::from_utf8_lossy`, which follows the same maximal-subpart rule.

---

## A. Shared object-mod (v2) binary layout — `w3u`, `w3a`, `w3t`, `w3q`, `w3d`, `w3b`

Four independent readers implement this layout, and **they do not agree with each other**:

| reader | file(s) | keying | type-0 read | string decode | leveled |
|---|---|---|---|---|---|
| `objects.read_unit_fields` (`ordr/objects.py:38`) | w3u | `new_id` **always** | `<I` unsigned | `latin1` | no |
| `action_inventory.parse_objects` (`ordr/action_inventory.py:199`) | w3u/w3a/w3t/w3q/w3d/w3b | `new` if table 1 else `orig` | `<i` **signed** | `utf8`+replace | via argument |
| `upgrades.read_w3q` (`ordr/upgrades.py:11`) | w3q | `c or o` (empty new -> orig) | `<i` signed | `utf8`+replace | always |
| `data_skills.read_w3a` (`ordr/data_skills.py:10`) | w3a | `c or o` | `<i` signed | `utf8`+replace, then `_s()` | always |
| `hidden.read_object_fields` (`ordr/hidden.py:96`) | w3b | `new` always | `<I` unsigned | `latin1` | no |
| `game_clock._w3u_base` (`ordr/game_clock.py:95`) | w3u | `new.strip('\x00') or orig` -> orig | value bytes skipped (type 3 still NUL-scanned) | skipped | no |

### A.1 Byte layout

```
offset 0            int32   version            # always 2 here; EVERY reader starts at pos=4 and never checks it
offset 4            uint32  table[0].count
  per entry:
    +0              char[4] oldid              # base object rawcode
    +4              char[4] newid              # custom rawcode, or \0\0\0\0 = "modify the original in place"
    +8              uint32  mod_count
    per mod:
      +0            char[4] field_id           # ASCII, e.g. "uhpm", "ua1b", "gba1"
      +4            int32   type               # 0 = int, 1 = unreal, 2 = real, 3 = string
      (+8, +12)     int32   level, int32 data_ptr   # ONLY when leveled (w3a, w3d, w3q)
      value:        type 0           -> int32 (objects/hidden read it as uint32; see A.2)
                    type 1 / 2       -> float32 (IEEE-754 single, little-endian)
                    type 3           -> NUL-terminated bytes; the NUL is consumed and is not part of the value
      +after value  int32   end                # always 0, ignored by every reader
  ...after table[0] entries:
offset ...          uint32  table[1].count
  per entry:        same as above (table 1 = custom objects; newid is always non-null here in this map)
EOF                 must be consumed exactly; every reader raises otherwise
```

Verified pass/fail per file (`parse_objects`, all four `leveled` combinations tried):

| file | table 0 entries | table 1 entries | total consumed | `leveled=True` | `leveled=False` |
|---|---|---|---|---|---|
| w3u | 1 (`hpea`) | 1407 | 831562 = filesize | fails | **OK, 1408 keys** |
| w3a | 7 | 1676 | 660257 | **OK, 1683 keys** | fails |
| w3t | 0 | 15 | 3948 | fails | **OK, 15 keys** |
| w3q | 7 | 103 | 62680 | **OK, 110 keys** | fails |
| w3d | 5 | 34 | 10015 | **OK, 39 keys** | fails |
| w3b | 0 | 12 | 2611 | fails | **OK, 12 keys** |

Field-type distribution in `w3u` (all 43733 mods): `{3: 18976, 2: 8524, 0: 12422, 1: 3811}`. No tag outside
0..3 occurs, so the `else: raise` branches are never taken on this map.

### A.2 The `\x00\x00\x00\x00` key issue — STILL LIVE

`ordr/objects.py:39-66`:

```python
    pos = 4
    units: dict[str, dict[str, int | float | str]] = {}
    for _table in range(2):
        count = struct.unpack_from("<I", data, pos)[0]
        pos += 4
        for _ in range(count):
            new_id = data[pos + 4:pos + 8].decode("latin1")
            pos += 8
            ...
            units[new_id] = fields
```

The key is `new_id` **unconditionally**. For the 1 entry of table 0, `new_id == "\x00\x00\x00\x00"`, so:

* the entry's fields land under the literal 4-NUL key, and
* **`hpea` (the only table-0 unit in this map) is absent from the dictionary**.

Measured: `len(read_unit_fields(w3u)) == 1408`, of which 1407 are real custom rawcodes and 1 is
`"\x00\x00\x00\x00"`. `hpea` is the **only** affected rawcode, and it is the only table-0 entry in the file.

It is live, and it is load-bearing in two places:

1. `ordr/data_skills.unit_data_skills()` iterates `read_unit_fields(...)` and therefore emits a
   `"\x00\x00\x00\x00"` unit with `((Hit(ability='A0TH',...),), (Aura(ability='A0TF',...),), ())` — the base
   peasant's `uabi` (143 units total, 142 real + the null key).
2. `tests/test_trait_handlers.py:124` **asserts the defect**: `self.assertNotIn('hpea', ep._fields())`, with the
   comment "`objects.read_unit_fields`, which has no hpea entry". A Rust port that "fixes" this changes
   `unit_data_skills` key count, `episode._fields()` contents and that test.

Correct behaviour (do **not** implement it in the port; it would break the diff): key by
`newid if newid != "\0\0\0\0" else oldid`, which is exactly what `action_inventory.parse_objects:236` does
(`oid = new if table == 1 and new.strip('\x00') else orig`) and what `upgrades.read_w3q` does
(`out[c or o] = (o, f)`). Note `parse_objects` keys **table 0 by `orig` only when table == 1's new id is
non-null**; because the test is `table == 1 and new.strip('\x00')`, a table-1 entry with a null newid would fall
back to `orig` there, while `read_unit_fields` would keep the NUL key. No such entry exists (table 1 null-new
count is 0 in every file).

Consequence for `hidden.read_object_fields`: same defect shape, but `w3b` has **0** table-0 entries, so nothing is
lost today.

### A.3 Signed vs unsigned type-0 values

`objects.py:55` and `hidden.py:121` read `struct.unpack_from("<I", ...)` (unsigned);
`action_inventory.py:219`, `upgrades.py:22`, `data_skills.py:21` read `<i` (signed).

The map has **22 negative type-0 fields in w3u**, all `udup`:

```
o02F -10, o02C -50, o02B -55, o01Y -25, o01X -20, o01W -3, o01V -1, o001 -50,
n00D -24, n00C -21, n00B -28, n00A -14, n009 -32, n008 -13, n007 -12, n006 -10,
n005 -8,  n004 -6,  n003 -5,  n001 -19, n000 -1, n002 -3
```

`read_unit_fields` returns e.g. `o02F["udup"] == 4294967286`; `parse_objects(w3u)` returns `-10`. Both are
"correct" for their own consumer; the Rust port must mirror each reader separately (a single shared
`signed_int` helper is a bug).

### A.4 String decoding is per-reader

18 `w3u` string fields contain bytes >= 0x80, all `umdl` values such as `ec9786ec9d8c2e6d646c` (UTF-8 for
`없음.mdl`). `read_unit_fields` decodes them as **latin1** -> 18 chars of mojibake;
`parse_objects`/`read_w3q`/`read_w3a` decode them as **UTF-8 with replace** -> 3 correct Korean chars.
All 18 differ between the two decoders, so a shared decode helper is a byte-diff bug.

`latin1` never fails, so `_read_string` only raises on a missing NUL. `utf8`+`replace` never fails either; the
`data.index(b'\x00', pos)` form (action_inventory, upgrades, data_skills) raises `ValueError` if there is no
terminator, while `objects._read_string` uses `find` + an explicit `raise ValueError("unterminated w3u string")`.

---

## 1. `ordr/objects.py` (179 lines) — w3u unit fields + script round tables

### 1.1 Public entry points

| signature | returns |
|---|---|
| `jass_rawcode(value: int) -> str` (l.9) | 4 chars, `value.to_bytes(4, "big").decode("latin1")` |
| `read_round_unit_ids(script: bytes) -> dict[int, str]` (l.13) | round -> creep rawcode |
| `read_unit_fields(data: bytes) -> dict[str, dict[str, int \| float \| str]]` (l.38) | newid -> field dict |
| `read_boss_unit_ids(script: bytes) -> dict[int, str]` (l.72) | round -> boss rawcode |
| `spawn_hit_points(round_number: int, script: bytes, w3u: bytes) -> list[int]` (l.97) | HP list |
| `round_unit_hp(round_number: int, script: bytes, w3u: bytes) -> tuple[str, int]` (l.110) | (rawcode, uhpm) |
| `unit_attack(rawcode, w3u) -> tuple[int, float]` (l.118) | (ua1b, ua1c) |
| `unit_cost(rawcode, w3u) -> tuple[int, int]` (l.127) | (ugol, ulum) |
| `load_unit_cost/load_gold_cost/load_unit_movespeed/load_unit_range/load_unit_attack/load_round_unit_hp` (l.136-179) | one-arg wrappers that re-read the file on every call |

### 1.2 Input format

`war3map.w3u` (layout A.1, non-leveled, keyed by `new_id`), and `war3map-recovered.j` as **bytes** decoded
`utf-8`, `errors="replace"` inside `read_round_unit_ids` / `read_boss_unit_ids`.

```python
        at = text.find("set mv[", idx)          # boss: "set hp["
        ...
        line = text[at:text.find("\n", at)]
        idx = at + 7
        if "=$" not in line:
            continue
        left, right = line.split("=", 1)
        round_number = int(left.split("[")[1].split("]")[0])
        found[round_number] = jass_rawcode(int(right.strip().lstrip("$"), 16))
```

### 1.3 Output shape

* `read_round_unit_ids`: `{int: str}` — 60 entries spanning rounds 1..65 (`[(1,'o00I'), (2,'o004'), (3,'o00A'), ...]`).
* `read_boss_unit_ids`: `{int: str}` — 8 entries, rounds 10..65 (`[(10,'o01V'), (20,'o01W'), (30,'o01X'), ...]`).
* `read_unit_fields`: 1408 keys; values are field-id -> value where the value type depends on the tag:
  `int` (tag 0, **unsigned**), `float` (tags 1, 2), `str` (tag 3, **latin1**).
* `spawn_hit_points(10, ...)` -> `[14500]` (boss only, one element). `len(spawn_hit_points(1,...)) == 35`.
  `len(spawn_hit_points(55,...)) == 36` (boss inserted at index 0).
* `round_unit_hp(1, ...)` -> `('o00I', 135)`.

### 1.4 Defaults and fallbacks

There are no field defaults: a missing field is a `KeyError`, a missing rawcode is a `KeyError`, and type
mismatches raise. The only "defaults" are control-flow:

```python
    if round_number <= 0:
        return []                                          # spawn_hit_points
    if round_number <= 50 and round_number % 10 == 0:
        return [_hit_points(units, read_boss_unit_ids(script)[round_number])]
    creep = _hit_points(units, read_round_unit_ids(script)[round_number])
    spawned = [creep] * 35
    if round_number > 50 and round_number % 5 == 0:
        spawned.insert(0, _hit_points(units, read_boss_unit_ids(script)[round_number]))
```

```python
    if round_number > 0 and (round_number % 10 == 0 or (round_number > 50 and round_number % 5 == 0)):
        rawcode = read_boss_unit_ids(script)[round_number]
    else:
        rawcode = read_round_unit_ids(script)[round_number]
```

Type assertions that must be reproduced as hard errors (not coercions):

```python
    if not isinstance(damage, int) or not isinstance(cooldown, float):   # unit_attack
        raise ValueError(f"{rawcode} attack fields are not int/float")
    if not isinstance(gold, int) or not isinstance(lumber, int):         # unit_cost
```

Note `isinstance(True, int)` is true in Python; irrelevant here because the values come from `struct`.

### 1.5 Python-specific behaviour to preserve

* `pos = 4` skips the version word without validating it.
* `read_unit_fields` is **not memoised**; every `load_*` call re-parses 831 KB.
* `_read_string` returns `latin1` text; the NUL is consumed (`end + 1`).
* `int(right.strip().lstrip("$"), 16)`: `lstrip` removes **all** leading `$`; `strip()` runs first. Third
  argument base 16 also accepts a bare `0x`-less hex string.
* `text.find("\n", at)` returning `-1` makes `line` be `text[at:-1]` (drops the file's last character). No such
  line exists today; a port must not "fix" it silently if it wants identical behaviour on a truncated input.
* `idx = at + 7` (the length of `"set mv["`) means the next search starts *inside* the bracket; a line whose
  left-hand side is not `set mv[<n>]` cannot match the `=$` test twice.
* The dict is insertion-ordered: rounds ascending by script position.

### 1.6 Known traps

* The `\x00\x00\x00\x00` key / missing `hpea` (section A.2).
* Unsigned type-0 (`4294967286`) vs signed elsewhere (section A.3).
* `spawn_hit_points` for a pre-50 `%10` round returns **one** value, not 35; for post-50 `%5` rounds it returns
  36 (boss at index 0, then 35 creeps).
* `round_unit_hp` uses `round_number > 0` in its guard but `spawn_hit_points` uses `round_number <= 0: return []`;
  for round 0 the two disagree (one raises `KeyError`, the other returns `[]`).
* `read_round_unit_ids` and `read_boss_unit_ids` are byte-identical except the needle (`"set mv["` vs `"set hp["`).

---

## 2. `ordr/action_inventory.py` (383 lines) — JASS action extraction + generic object parser

### 2.1 Public entry points

| signature | returns |
|---|---|
| `sync_registry(text: str) -> list[dict]` (l.49) | custom-UI sync registrations |
| `make_candidate(category, source, params, *, player_entrypoint, actor='unknown', citations=(), status='partial', unresolved=(), key=None, **extra) -> dict` (l.83) | one record |
| `extract_script(text: str, source: str) -> list[dict]` (l.115) | records sorted by `stable_id` |
| `parse_objects(data: bytes, leveled: bool) -> dict` (l.199) | oid -> `{'base','custom','fields'}` |
| `extract_objects(units=None, items=None, abilities=None, upgrades=None, source='war3map.w3u', item_source='war3map.w3t', ability_source='war3map.w3a', upgrade_source='war3map.w3q') -> list[dict]` (l.244) | inventory rows |
| `engine_candidates() -> list[dict]` (l.280) | 10 engine-native commands |
| `sha256_bytes(b) -> str` (l.286) | hex digest |
| `env_manifest() -> list[dict]` (l.293) | **builds `EpisodeEnv()` and resets it** (imports `ordr.env`) |
| `coverage(inventory, manifest) -> dict` (l.333) | coverage report |

Constants: `SCHEMA_FIELDS` (15 names, l.12), `STATUSES` (l.14), `U = 'unknown'`, `ENGINE_COMMANDS` (10),
`SYNC_CATEGORIES` (8), `SYNC_SEMANTICS` (19 prefixes), `_UNIT_LISTS` (9 `(field, category)` pairs, l.239),
`LIBRARY_EVENT_THRESHOLD = 2`, `EXPLICIT_ENV_RAW` (l.290).

### 2.2 Input format

`war3map-recovered.j` as **str** (caller decodes; `source_groups()` at `action_audit.py:694` decodes
`utf8`/replace) and the object files via `parse_objects` (layout A.1; `leveled=True` for w3a/w3d/w3q,
`False` for w3u/w3t/w3b).

Regexes (l.102-111), all `re.match`/`re.search`/`re.findall` on **stripped or whole** lines:

```python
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
```

`_FUNC` is applied with `re.match` to raw lines (function headers are column 0 in JASS), everything else to
the stripped line (`s = ln.strip()`), except `_FUNC` in the first pass which uses the raw line.

### 2.3 Output shape

`make_candidate` returns a dict with exactly these 15 keys, in this insertion order, every one initialised to
`'unknown'` first and then overwritten:

```python
SCHEMA_FIELDS = ('stable_id', 'category', 'player_entrypoint', 'actor', 'target', 'params', 'preconditions',
                 'cost', 'cooldown', 'stock', 'timing', 'effects', 'citations', 'status', 'unresolved')
```

plus any `**extra` key (only `boilerplate: bool` is ever passed, `extract_script:181`). Types:

* `stable_id: str` = `f'{category}:{actor}:{key}'` where the default key is
  `'|'.join(f'{k}={params[k]}' for k in sorted(params) if k != 'aliases')`.
* `params: dict[str, ...]` — keys vary by category: `rawcode`, `field`, `order`, `native`, `event`, `function`,
  `label`, `handler`, `aliases: list[str]`, `exact_match: list[str]`, `wrapper`, `wrapper_registration_line: int`,
  `abilities`, `uses`, `cost_gold`, `cost_wood`, `base`.
* `citations: list[dict]` — `{'source','line','snippet'}` or `{'source','object'}` / `{'source','object','field','value'}`.
* `unresolved: list[str]` = `sorted(set(unresolved))`.
* `player_entrypoint: bool | 'unknown'`.

`extract_script` returns `[out[k] for k in sorted(out)]` — sorted by `stable_id`, one record per id, citations
concatenated when the id repeats (`add()` at l.128). Ordering is therefore **stable and independent of script
scan order**.

`sync_registry` records: `{prefix, code_var, function, line, via, classification, category, param,
function_line, effect_verified}` (`classification` ∈ `{'player_choice_navigation','unknown'}`,
`effect_verified` always `False`).

`parse_objects` value: `{'base': str, 'custom': bool, 'fields': dict[str, value]}` with keys
`'{fid}@{level}'` when `level != 0`, else `fid`.

### 2.4 Defaults and fallbacks

```python
def make_candidate(category, source, params, *, player_entrypoint, actor=U, citations=(), status='partial',
                   unresolved=(), key=None, **extra):
    key = key if key is not None else '|'.join(f'{k}={params[k]}' for k in sorted(params) if k != 'aliases')
```

```python
        if m and m.group(2) in var:                       # _registrations-style gate; ditto below
            regs.setdefault(var[m.group(2)], []).append(...)
```

```python
        cat, param, fn = SYNC_SEMANTICS.get(x['prefix'], ('unknown', 'not read', None))
```

```python
        if x['function'] and fn and x['function'] != fn:
            cat, param = 'unknown', f"callback {x['function']} differs from read {fn}"
```

Object-inventory defaults are literal `'unknown'` (`U`) for every absent field:

```python
        out.append(make_candidate('item_object', item_source, {'rawcode': iid,
                                  'abilities': f.get('iabi', U), 'uses': f.get('iuse', U),
                                  'cost_gold': f.get('igol', U), 'cost_wood': f.get('ilum', U)}, ...
```

Dead-code oddity that a port must reproduce (it always evaluates to the second branch):

```python
        unres = [] if o['custom'] and False else ([f"base:{o['base']}"] if o['custom'] else ['standard_object'])
        unres.append('inherited_fields_from_base_slk_unavailable')
```

`parse_objects` keying: `oid = new if table == 1 and new.strip('\x00') else orig` (l.236) and
`bytes.decode('utf8', errors='replace')` for type 3.

### 2.5 Python-specific behaviour to preserve

* `level` is `0` for non-leveled fields; the key becomes `fid` (not `fid@0`): `fields[fid if not level else f'{fid}@{level}']`.
* `leveled` reads `level, _dp = struct.unpack_from('<II', data, pos)` — 8 bytes, data pointer discarded.
* `_rc(hexval)` = `bytes.fromhex(hexval).decode('latin1')`; `_h` in fusion is the same function.
* `extract_script` merges aliases with `sorted(set(...))` and appends citations, so repeated handlers aggregate.
* `SYNC_SEMANTICS` is keyed by the *prefix string* (`'NAVI_1IDX'`, `'UIPD_EBCL'`, ...); an unknown prefix yields
  `('unknown', 'not read', None)`.
* `LIBRARY_EVENT_THRESHOLD` marks a registration helper when a function has >= 2 distinct `EVENT_*` and the event
  starts with `EVENT_PLAYER_UNIT`; the flag surfaces as `boilerplate: bool` (extra key, not in `SCHEMA_FIELDS`).
* `env_manifest()` has a **module-level import side effect** (`from ordr.env import EpisodeEnv`), resets an env and
  calls `lp.STATIC_ACTIONS`/`lp.FUSE_INDEX`/`lp.RESEARCH_INDEX`. Do not port it into the pure parser layer.

### 2.6 Known traps

* `parse_objects` (signed) vs `read_unit_fields` (unsigned) on the same file; both are used in the same process.
* `parse_objects` keys base-table objects by `orig`, so `parse_objects(w3u)` **has** `hpea` while
  `read_unit_fields(w3u)` does not. A Rust `units_map` shared by both is wrong.
* `extract_script` matches `_SPELL`/`_RES`/`_SOLD`/`_ITEM` without `re.M`, on stripped lines, and hex rawcodes
  are always 8 hex digits — a 7-digit or uppercase-hex id would not match (all are 8 lowercase here).
* `_ISSUE`'s `[^"]*` swallows an arbitrary number of characters before the quote, so `IssueImmediateOrder(u,"x")`
  and `IssueTargetOrder(u,"x",t)` both yield the same shape.
* `sorted(out)` is a **string sort** (`'buy_' < 'chat_' < 'event_' ...`); Rust `BTreeMap<String, _>` matches it
  because the ids are ASCII.

---

## 3. `ordr/fusion.py` (156 lines) — 조합 recipe parser

### 3.1 Public entry points

| signature | returns |
|---|---|
| `parse_recipes(text: str \| None = None) -> dict[str, dict]` (l.73) | ability rawcode -> `{'results': [...], 'req': [...]}` |
| `usable(recipe) -> bool` (l.89) | |
| `usable_gated(recipe) -> bool` (l.100) | |
| `skpt_need(recipe) -> int` (l.107) | sum of SKPT counts |
| `rmax_round(recipe) -> int \| None` (l.112) | `min` of RMAX counts |
| `charge_need(recipe) -> int` (l.118) | sum of CHCT counts |
| `needs(recipe, lumber_inflation: int = 0) -> tuple[dict, int, int]` (l.123) | `(units, gold, wood)` |
| `ifct_rows(recipe) -> int` (l.152) | count of IFCT rows |
| `_jass_int(literal: str) -> int` (l.30) | `$`=hex else decimal |

Constants: `MODELED = {"UNIT","GOLD","WOOD","CHCT","IFCT"}`, `DISPLAY_ONLY = {"UPUN"}`,
`PASS_CHECKS = {"KING","UBAN","PICK"}`, `GATED = {"SKPT","RMAX","ITEM"}`, `BOARD_ONLY = {"SPEC","GREN"}`,
`IFCT_LV_STEP = 5`.

### 3.2 Input format

`war3map-recovered.j` decoded `utf-8`, `errors="replace"` when `text is None` (l.75-76). Three regexes, all
line-structured (literal `\n`):

```python
_PAT = re.compile(r"call SaveBoolean\(ok,\$(\w{8}),1,true\)\nset Hj=\$\w{8}\n(.*?)(?=call SaveBoolean\(ok,|\nendfunction)", re.S)
_RES = re.compile(r"SaveInteger\(Ik,Hj,Bj,\$(\w{8})\)\ncall SaveInteger\(Qk,Hj,Bj,(\d+)\)")
_REQ = re.compile(r"SaveInteger\(qj,Hj,dj,\$(\w{8})\)\ncall SaveInteger\(sk,Hj,dj,\$?(\w+)\)\ncall SaveInteger\(fj,Hj,dj,(\$?[0-9a-fA-F]+)\)")
```

So: one recipe = a `SaveBoolean(ok,$ABILITY,1,true)`, then `set Hj=$ABILITY`, then a body up to the next
recipe header or `endfunction`. Inside the body each requirement is a **three-line triple** in exactly that
order and adjacency.

### 3.3 Output shape

```python
        out[_h(m.group(1))] = {"results": results, "req": req}
```

* key: `str` (4 chars decoded from 8 hex digits, latin1) — 267 keys, **insertion order = first appearance in
  the script**.
* `results: list[tuple[str, int]]` — `(rawcode, count)` from `_RES`.
* `req: list[tuple[str, str, int]]` — `(type_word, value, count)`. `type_word` is the decoded 4 chars
  (`'UNIT'`, `'GOLD'`, `'WOOD'`, `'CHCT'`, `'IFCT'`, `'UPUN'`, `'KING'`, `'UBAN'`, `'PICK'`, `'SKPT'`, `'RMAX'`,
  `'ITEM'`, `'SPEC'`, `'GREN'`, `'RDUN'`). `value` is a 4-char rawcode **only for UNIT/UPUN with an 8-char hex
  capture**, otherwise the raw 8-hex string:

```python
        for t, v, n in _REQ.findall(body):
            t = _h(t)
            val = _h(v) if t in ("UNIT", "UPUN") and len(v) == 8 else v
            req.append((t, val, _jass_int(n)))
```

So `('GOLD', '474f4c44', 5000)`, `('WOOD', '574f4f44', 5)`, `('UNIT', 'h003', 1)`, `('CHCT', '43484354', 2)`.

Measured requirement-kind histogram over all 267 recipes (1574 rows):

| kind | rows | kind | rows | kind | rows |
|---|---|---|---|---|---|
| UNIT | 777 | UPUN | 496 | WOOD | 91 |
| CHCT | 4 | SPEC | 9 | IFCT | 6 |
| GREN | 4 | UBAN | 60 | KING | 75 |
| GOLD | 25 | ITEM | 5 | SKPT | 1 |
| RMAX | 1 | RDUN | 14 | PICK | 6 |

`needs()` -> `(dict[str,int], int, int)`: UNIT rows accumulate into the dict, GOLD into gold, WOOD into wood,
IFCT into `wood += n + lumber_inflation` (`lumber_inflation` = the player's `Lv[p]`).

### 3.4 Defaults and fallbacks

```python
def parse_recipes(text: str | None = None) -> dict[str, dict]:
    if text is None:
        text = (UNPACK / "war3map-recovered.j").read_bytes().decode("utf-8", "replace")
```

```python
def usable(recipe: dict) -> bool:
    return all(t in MODELED or t in DISPLAY_ONLY or t in PASS_CHECKS for t, _, _ in recipe["req"]) and recipe["results"]
```

`recipe["results"]` is truthiness of the list: an empty result list makes the recipe unusable even if every
requirement is modelled. `usable_gated` additionally requires `kinds <= ok` **and** `kinds & GATED` non-empty.
`rmax_round` returns `None` when there is no RMAX row.

### 3.5 Python-specific behaviour to preserve

* `_PAT` uses `re.S`, so `.` crosses newlines; the lookahead is `call SaveBoolean(ok,` **or** `\nendfunction`.
* All three patterns require **LF** separators; CRLF input silently yields zero recipes.
* Duplicate ability headers would overwrite (`out[key] = ...`), leaving the last body; 267 matches and 267
  unique keys means no duplication today.
* `int()` on the count is Python arbitrary precision; counts are small.
* `needs()` returns ints, not floats; `units` is a plain dict (insertion order = row order).

### 3.6 Known traps

* **The `fj` hex bug (`$1388` vs decimal).** Fixed at l.28 by `(\$?[0-9a-fA-F]+)` plus `_jass_int`. The
  1574 `fj` rows are decimal in 1549 and `$`-hex in 25; the 25 hex rows are **all GOLD**, with exactly three
  literals: `$1388` (5000, 9 rows), `$2710` (10000, 15 rows), `$7530` (30000, 1 row). The old `(\d+)` made the
  **whole triple** fail, so 25 GOLD rows vanished completely.
* Impact measured: 25 recipes lost their gold row; of those, 22 are `usable()`, 21 reach `episode.recipes()`
  and **15 of them are craftable on EASY** (the KING-gated ones listed in `tests/test_fusion_hex_fj.py`); the
  remaining 6 are PICK (isekai-only). `sum(needs(r)[1] for r in recipes if GOLD) == 225000`; the
  `episode.recipes()` gold total is `200000` (the 4 excluded recipes carry 25000). `usable()` count is
  **unchanged at 234** — the bug never flipped usability, it only made 22 usable recipes cost 0 gold.
* `sk` is captured as `\$?(\w{8})`, i.e. exactly 8 word chars — a `$`-prefixed **decimal** value there would be
  captured as hex text and then passed through `_h()` for UNIT rows (crash on `bytes.fromhex`); all current rows
  are 8 hex digits.
* `_jass_int` uses `int(literal)` for a bare literal, so a bare hex-looking token (`abc`) raises `ValueError`.
  The regex `[0-9a-fA-F]+` allows letters, so a malformed row would raise rather than be skipped.
* Do **not** deduplicate `req` rows: `needs()` sums them and `charge_need()` counts them; duplicates are
  semantically meaningful (two UNIT rows of the same rawcode sum).

---

## 4. `ordr/fusion_counters.py` (101 lines) — 일석이조 counters (pure tables + predicates)

### 4.1 Public entry points

`is_hero(raw) -> bool` (l.12), `classify(raw, uabi) -> str | None` (l.26), `pco_grant(av, point_value) -> int`
(l.37), `classify_unit(attacker) -> str | None` (l.52), `top_tier_abilities(attacker) -> bool` (l.78),
`top_tier(attacker) -> bool` (l.84), `king_blocked(vv, ev) -> bool` (l.89).

Constants: `COUNTERS = ('Uv','dp','Dp','tv','sv','Bp','fp','Hp','bp')`, `ZV = ('h05S','h07N','h05W','h0CK')`,
`_CHAIN` (7 `(ability, counter)` pairs), `HERO_TAG_ABILITY = 0x4130374F`, `AV = {'일석이조':1,'긴급소집':2,
'특성공학':3}`, `UNSUPPORTED` (5 strings), `QI_SOURCE` (dict of strings), `EV_EXCLUDED = ('H0BK','h057')`,
`ROYAL_ABILITIES = ('A0IW','A0VQ')`, `KING_RECIPES` (l.99, **computed at import by calling
`ordr.fusion.parse_recipes()`**; 75 abilities).

### 4.2 Input format

None of its own: `parse_recipes()` at import time reads `war3map-recovered.j`; `classify` takes a comma string
(the w3u `uabi` field); `is_hero`/`classify_unit` import `ordr.episode.is_hero_unit` / `ordr.unit_state.has_ability`
at call time (deliberate cycle avoidance).

### 4.3 Output shape

`classify` returns one of the 9 counter names or `None`; `pco_grant` returns `0|1|2`; `king_blocked` returns bool.

### 4.4 Defaults and fallbacks

```python
def pco_grant(av, point_value):
    if av is None or av <= 0 or av == 2 or point_value <= 100:
        return 0
    return 2 if av == 1 else 1
```

```python
    ab = set(a for a in str(uabi).split(',') if a)
    if 'A07O' in ab and is_hero(raw):
        return 'Uv'
    for a, name in _CHAIN:
        if a in ab:
            return name
    return 'bp' if raw in ZV else None
```

The `set(...)` is membership-only; empty strings are dropped (`if a`), and `str(None)` = `'None'` would be
treated as an ability name — no caller passes `None`.

### 4.5 Python-specific behaviour to preserve

* `_CHAIN` order is the map's `elseif` order and is observable: `A905 -> dp`, `A906 -> Dp`, `A907 -> tv`,
  `A909 -> sv`, `A910 -> Bp`, `A912 -> fp`, `A07N -> Hp`. First match wins.
* `is_hero` delegates to the field-backed test (`upro`/`A07O`), explicitly *not* the uppercase-rawcode shortcut.
* `KING_RECIPES` is a `frozenset`; consumed only with `in` (`env.py:970,992`), so its iteration order never leaks.

### 4.6 Known traps

* Importing this module reads the map (through `_king()`), so an "empty fixture" build must still provide
  `parse_recipes()` or the import fails.
* `classify` takes `uabi` as a **comma string** while `classify_unit` uses `has_ability`; they can disagree for
  script-added abilities (the former is static w3u only).

---

## 5. `ordr/fusion_quest.py` (146 lines) — QI grants, mco timeout, UBAN ban table

### 5.1 Public entry points

`counter_total(counters) -> int` (l.74), `pco_units(av, point_value) -> int` (l.81),
`qi_grant(navigation, point_value, counters=None) -> dict` (l.86),
`mco_fires(navigation, round_no, connected=True) -> bool` (l.99),
`mco_timeout(navigation, round_no, connected=True, counters=None) -> dict | None` (l.104),
`ban_mode_active(difficulty_lp, variant_mode) -> bool` (l.113),
`ban_rows(recipe) -> list[tuple[str,int]]` (l.128), `uban_blocked(recipe, ban_types) -> bool` (l.133),
`recipe_available(recipe, ban_types=None) -> bool` (l.143).

Constants: `MCO_ROUND = 24`, `MCO_NAVIGATION = '일석이조'`, `MCO_AV = 1`,
`BAN_DRAW = (('CS',8),('Dx',3),('NF',1),('vW',2))`, `BAN_UNIT_TYPES = 14`, `BAN_MIN_DIFFICULTY = 4`,
`BAN_TINT_RGBA = (15,15,15,35)`, `BAN_ABILITY = 'A908'`, `CITATIONS` (18 `str`/`tuple[str,...]` values).

### 5.2 Input format

Pure functions over an already-parsed recipe dict plus a navigation name. `_unit_raw` decodes the map's
8-hex-digit requirement value to a rawcode:

```python
def _unit_raw(value):
    """parse_recipes keeps non-UNIT requirement values as the map's 8-digit hex ($474f4c44-style); decode them."""
    if isinstance(value, str) and len(value) == 8:
        try:
            return bytes.fromhex(value).decode('latin1')
        except ValueError:
            return value
    return value
```

### 5.3 Output shape

* `qi_grant` -> `{'units': int, 'av': int|None, 'counter_total': int, 'line': str}`.
* `mco_timeout` -> `None` or `{'navigation','av','retro_units','chosen','round','line'}`.
* `ban_rows` -> `[(rawcode, count)]`; `uban_blocked`/`recipe_available` -> bool.

### 5.4 Defaults and fallbacks

```python
    return bool(connected) and round_no >= MCO_ROUND and navigation is None   # mco_fires
```

```python
    if isinstance(counters, dict):
        return sum(int(counters.get(name, 0)) for name in COUNTERS)
    return int(counters)                                                     # counter_total
```

```python
    banned = set(ban_types or ())                                            # uban_blocked
```

### 5.5 Python-specific behaviour to preserve

* `counter_total` sums in `COUNTERS` order and tolerates a dict, an int, or anything `int()` accepts.
* `_unit_raw` swallows `ValueError` and returns the original string, so a non-hex 8-char value passes through.
* `mco_fires` uses `>=`, not `==` (`o0o` only fires at 24, but the guard is a contract).
* `qi_grant`'s `av = AV.get(navigation) if isinstance(navigation, str) else navigation` — passing an int `av`
  directly is supported and must not be coerced.

### 5.6 Known traps

* `ban_mode_active` casts with `int(difficulty_lp)`; a `Difficulty` IntEnum passes through.
* Nothing here reads map bytes; all 14 ban unit identities are deliberately unmodelled.

---

## 6. `ordr/upgrades.py` (107 lines) — w3q + string table + MSF cascades

### 6.1 Public entry points

| signature | returns |
|---|---|
| `read_w3q() -> dict` (l.11, `@lru_cache(None)`) | uid -> `(orig, fields)` |
| `wts() -> dict` (l.29, `@lru_cache(None)`) | `int -> str` |
| `_s(v)` (l.33) | resolves `TRIGSTR_<n>` |
| `name(uid: str) -> str` (l.36) | wts-resolved `gnam@1` |
| `upgrades() -> dict` (l.40, `@lru_cache(None)`) | uid -> `{'base','mod','max','gold','gold_inc','wood','time','req13'}` |
| `applies() -> dict` (l.54) | unit -> `list[str]` from `upgr` |
| `researchers() -> dict` (l.62) | upgrade -> `list[str]` from `ures` |
| `cascades() -> dict` (l.73) | upgrade -> `list[str]` children |
| `start_levels() -> dict` (l.82) | uid -> `1` |
| `next_cost(uid, lv) -> tuple[int,int]` (l.86) | `(gold + gold_inc*lv, wood)` |
| `bonus(unit, levels) -> float` (l.89) | |
| `can_research(uid, lv, have_r00h) -> bool` (l.97) | |
| `research(uid, levels) -> None` (l.103) | mutates `levels` |

### 6.2 Input format

`war3map.w3q` (layout A.1, leveled): `fid(4) + int32 t + int32 lvl + int32 dp + value + int32 end`, keyed
`(fid, lvl)`. `war3map.wts`: a text table. `war3map-recovered.j` for `MSF` and the start-level block.

```python
@lru_cache(None)
def wts() -> dict:
    t = (UNPACK / "war3map.wts").read_bytes().decode("utf8", "replace")
    return {int(m.group(1)): m.group(2) for m in re.finditer(r"STRING (\d+)\r?\n(?://[^\n]*\n)?\{\r?\n(.*?)\r?\n\}", t, re.S)}
```

```python
    t = _script(); s = t.index("function MSF takes"); body = t[s:t.index("endfunction", s)]
    out = {}
    for m in re.finditer(r"if GetResearched\(\)==\$(\w{8}) then\n((?:call SetPlayerTechResearched.*\n)+)", body):
        out[_raw(m.group(1))] = [_raw(h) for h in re.findall(r"SetPlayerTechResearched\(ZSF,\$(\w{8})", m.group(2))]
```

```python
    t = _script(); i = t.index("set TC[r9o]=CreateUnit(Player(r9o),$68303651"); e = t.index("endfunction", i)
    return {_raw(h): 1 for h in re.findall(r"SetPlayerTechResearched\(g9o,\$(\w{8}),1\)", t[i:e])}
```

### 6.3 Output shape

* `read_w3q()`: 110 keys. 7 are base-table upgrades keyed by their **original** id (`Rhra`, `Rhpt`, `Rhme`,
  `Rhgb`, `Rhfs`, ...) because `c` is empty, 103 are custom ids. Values `(orig: str, fields: dict[(str,int), value])`.
* `wts()`: 10897 entries, ids 0..11090, 10822 of them carry a `//` comment line.
* `upgrades()`: 40 keys (`R000`..`R03x` with a `ratx` effect). Example:
  `('R000', {'base': 7250.0, 'mod': 725.0, 'max': 21, 'gold': 70, 'gold_inc': 50, 'wood': 0, 'time': 0, 'req13': 'R00H'})`.
  `base`/`mod` floats, `max`/`gold`/`gold_inc`/`wood`/`time` ints, `req13` `str | None`.
* `applies()`: 461 units -> list of `upgr` ids (insertion order = w3u order, then field order).
* `researchers()`: 22 upgrade ids.
* `cascades()`: `{'R004': ['R022','R006','R02Q','R01T','R01U'], 'R002': [...], 'R000': [...], 'R003': [...]}`.
* `start_levels()`: 28 ids -> `1`.

### 6.4 Defaults and fallbacks

```python
def _s(v):
    return wts().get(int(v[8:]), v) if isinstance(v, str) and v.startswith("TRIGSTR_") else v
```

```python
        g = lambda k, dflt=0: _s(f.get((k, 0), dflt))
        eff = [i for i in (1, 2, 3, 4) if g(f"gef{i}", "") == "ratx"]
        if not eff: continue
        i = eff[0]
        out[uid] = dict(base=float(g(f"gba{i}")), mod=float(g(f"gmo{i}")), max=int(g("glvl", 1)),
                        gold=int(g("gglb")), gold_inc=int(g("gglm")), wood=int(g("glmb")), time=int(g("gtib", 0)),
                        req13=_s(f.get(("greq", 13))) or None)
```

```python
def name(uid: str) -> str:
    return _s(read_w3q()[uid][1].get(("gnam", 1), ""))
```

Every default is `0` unless stated: `g(k)` -> `f.get((k,0), 0)`; `glvl` -> `1`; `gtib` -> `0`; `gnam@1` -> `""`;
`gef<i>` -> `""` (so a non-string or missing effect never equals `"ratx"`); `req13` -> `None`.
`bone: if v is not None` style guards do not exist here: `float(...)`/`int(...)` on a missing value raises
`TypeError` (never reached, all 40 rows have the fields).

### 6.5 Python-specific behaviour to preserve

* `read_w3q` reads counts with `rd("<i")` (**signed**), whereas `parse_objects` uses `<I` for counts; both work
  (counts are positive) but a negative/huge count would behave differently.
* `out[c or o]`: `c = newid.rstrip(b"\0").decode()` — the **rstrip is on bytes**, so a newid of
  `b"ABCD\x00"` would be kept whole; only table-0 entries have all-NUL newids.
* `_s` only converts `str` starting with `"TRIGSTR_"`, then `int(v[8:])` — `"TRIGSTR_"` with a non-numeric tail
  raises `ValueError` (never occurs). 876 w3q values are `TRIGSTR_*`.
* `wts()` regex: `re.S` + non-greedy body, optional `//` comment line, `\r?` optional line ends. A value line
  that itself ends with `}` would truncate the entry; a duplicated `STRING n` block would keep the last one
  (10897 blocks, 10897 unique ids -> no duplicates today).
* `cascades()` and `start_levels()` use `str.index`, so a missing anchor raises `ValueError` (fail-closed).
* `research()` mutates the caller's dict; `bonus()` reads `applies()` in w3u order, so float addition order is
  fixed but values are large integers-as-floats (`7250.0`), where order does not change the result.

### 6.6 Known traps

* `wts()` decodes the whole 1.8 MB table with `errors="replace"`; a BOM-stripping reader changes every offset
  (harmless for the dict, fatal for any byte-diff of the decoded text).
* `bonus()` uses `ups[x]["base"] + ups[x]["mod"] * (L - 1)` only when `L > 0 and x in ups`; upgrade ids in
  `applies()` that are not in `upgrades()` (i.e. no `ratx`) are silently skipped.
* `can_research`: `if lv >= u["max"]` — the *next* level is `lv+1`; the `req13` gate triggers when
  `lv + 1 >= 13`.
* `name()` indexes `read_w3q()[uid]` (KeyError for unknown) and `.get(("gnam", 1), "")` — level 1 only, never 0.

---

## 7. `ordr/trait_use.py` (132 lines) — 특성포인트 spell handler extraction

### 7.1 Public entry points

`extract(text, source, casters_by_ability=None) -> list[dict]` (l.52), `unregistered(text) -> list[str]` (l.86),
`load_map_rows() -> list[dict]` (l.107, `@lru_cache(maxsize=1)` on `_map_text`), `dispatch_cited() -> bool`
(l.111), `classify_h07a() -> dict` (l.116).

Constants: `DISPATCH`, `SOLD_DISPATCH` (exact JASS lines), `H07A_UNITS` (7 rawcodes).

### 7.2 Input format

`war3map-recovered.j` text; lines split with `str.splitlines()`. Registration table 12:

```python
        m = re.search(r'call Kdt\(' + str(table) + r',\$([0-9a-fA-F]{8}),(\w+)\)', ln)
```

`_funcs` (l.25) attributes every line after a `function X takes` header to `X` until the next header
(**including** the `endfunction` line). `_spenders` (l.36) keeps functions containing
`'RESOURCE_FOOD_USED)-4'`.

### 7.3 Output shape

One row per `(spender function, registered spell)` pair, keys in this order:

`spell: str`, `handler: str`, `handler_line: int` (1-based), `cost_points: int | 'unknown'`,
`requires_points_check: bool`, `inc_abilities: list[str]`, `add_abilities: list[str]`,
`set_abilities: list[tuple[str,int]]`, `disables: list[str]`, `creates: list[str]`, `replaces_unit: bool`,
`trigger_executes: list[str]`, `removes_cast_ability: bool`, `casters: list[str]`,
`combat_effect_status: 'unsupported_per_attacker_ability_state'`, `citations: list[dict]`.

`rows.sort(key=lambda r: r['spell'])` — **string sort on the rawcode**.

### 7.4 Defaults and fallbacks

```python
                'cost_points': 4 if 'RESOURCE_FOOD_USED)-4' in joined else 'unknown',
                'requires_points_check': 'RESOURCE_FOOD_USED)<4' in joined,
```

```python
                'casters': sorted((casters_by_ability or {}).get(spell, [])),
```

```python
    for f, d in sorted(_spenders(funcs).items()):
        for spell, rline, rsnip in regs.get(f, []):
```

`regs.get(f, [])` means a spender with no registration yields no row (and is reported by `unregistered`).
`classify_h07a` uses `m.group(1) if m else None` and falls back to `'unknown'` for `boss`, `label`, `system`.

### 7.5 Python-specific behaviour to preserve

* `_registrations` uses `var.setdefault(var_name, fn)` — the **first** `set X=function Y` wins for each var.
* `_casters()` imports `ordr.shop_h062._units()` (which calls `parse_objects(w3u, leveled=False)`) and splits
  `uabi` on `,`, stripping.
* `classify_h07a` builds the regex needle with `raw.encode('latin1').hex()`, i.e. **lowercase** hex; the script
  is lowercase, so an uppercase script would silently return `'unknown'`.
* `joined` is `'\n'.join(...)` over the already-split lines — `-4` and `<4` checks are substring tests on that.
* Citation snippets are `l.strip()` (trailing/leading whitespace removed) but `handler_line` is the 1-based line
  of the `function` header.

### 7.6 Known traps

* `_funcs` does not stop at `endfunction`, so a top-level line after a function belongs to it; the `joined`
  text used for `cost_points` includes `endfunction` and interleaved globals.
* `extract` iterates `sorted(_spenders(...))` (function name order) but then sorts the rows by spell — both
  matter for a byte-diff of the pre-sort sequence.

---

## 8. `ordr/trait_skills.py` (459 lines) — hand-decoded trait tables

### 8.1 Public entry points

`trait_procs(rank: int = 1) -> dict[str, ProcSkill]` (l.391), plus the data: `TRAIT_SKILLS` (40 entries,
`dict[(unit, ability)] -> dict`), `UNRESOLVED` (1 entry), `RANK2_UNRESOLVED` (1), `RANK2_IDENTICAL` (1),
`_PRIORITY` (9 keys), `_RADIUS` (10 keys).

### 8.2 Input format

None — a literal Python table. `trait_procs` imports `ordr.skills.ProcSkill` lazily (l.392).

### 8.3 Output shape

`{unit_rawcode: ProcSkill(unit, chance, damage, radius, spell=True)}` — 10 units at rank 1 and 10 at rank 2.
`ProcSkill` defaults fill `secondary=0.0, lo=1.0, hi=1.0, flat=0.0, roll_once=False, damage_type=None`.

### 8.4 Defaults and fallbacks

```python
def _at(value, rank: int):
    if isinstance(value, dict):
        if rank in value:
            return value[rank]
        base = value.get(1)
        return base
    if isinstance(value, (int, float)):
        return value
    return None
```

```python
        chance = float(chance)
        if chance > 1.0:
            chance = chance / 100.0
        if not 0 < chance <= 1:
            continue
```

```python
        if not damage:
            continue
```

A spec without a chance key, with chance 0, with chance > 1 after /100, or with no damage is **skipped**.
Missing rank key falls back to rank 1 (never to an error). `_mean` for `{'flat','scale'}` uses
`flat * (lo + hi) / 2.0`; `hits` multiplies damage.

### 8.5 Python-specific behaviour to preserve

* Iteration order of `TRAIT_SKILLS` = literal insertion order; `skills()` copies with `setdefault`, so the first
  writer of a unit wins.
* `_at` for a dict **without** rank 1 and without the requested rank returns `None` (e.g. `{2: ...}` at rank 1 is
  `None`, not an error) — this is why `H095/A0HG` contributes nothing at rank 1.
* `damage`/`radius` are `float`; `float(chance)` before the `>1.0` test.

### 8.6 Known traps

* Do not "improve" the table: 40 entries, 10 procs at each rank, and `h04G/A0QS` is forced to rank 1 via
  `_effective_rank` (its rank 2 cannot be expressed as one proc).
* A dict-valued `hits` uses the same `_at` fallback, so a `{1: 1, 2: 2}` hits table at rank 2 yields 2 and
  multiplies damage.

---

## 9. `ordr/skill_decode.py` (173 lines) — diagnostic handler decoder

### 9.1 Public entry points

`decode(name: str) -> Decoded | None` (l.149); dataclasses `Proc{chance: float, damage: float, cond: str,
source: str}` (l.37) and `Decoded{handler: str, procs: list[Proc], unconditional: list[float],
unresolved: list[str]}` (l.45); helpers `_actions()`, `_body_lines()`, `_split()`, `_static_chance()`,
`_damage_in()`.

### 9.2 Input format

Delegates to `ordr.skills_extract`: `se.text()`, `se.functions()` (`name -> (offset, body)` for
`^function (\w+) takes` with `re.M`, body up to the first `"\nendfunction"`), `se.codevars()`
(`dict(re.findall(r"set (\w+)=function (\w+)", text))`), `se.calls(body, name)` and `se._num(s)`.

```python
_IF = re.compile(r"^if (.+?) then$", re.I)
_ELSEIF = re.compile(r"^elseif (.+?) then$", re.I)
_MTO = re.compile(r"^Mto\(\$?(\w+),\s*\$?(\w+)\)\s*<=\s*(\d+)$", re.I)
_TRIGGER_ACTION = re.compile(r"TriggerAddAction\(([A-Za-z0-9_]+),\s*([A-Za-z0-9_]+)\)")
_TRIGGER_EXEC = re.compile(r"TriggerExecute\(([A-Za-z0-9_]+)\)")
```

### 9.3 Output shape

`Decoded` with `procs` (chance, damage, cond string, handler name), `unconditional` (damage floats),
`unresolved` (human strings, e.g. `f"nested gate inside: {cond}"`, `f"gate {cond} has no literal damage"`,
`f"non-static condition: {cond}"`).

### 9.4 Defaults and fallbacks

```python
def _static_chance(cond: str) -> float | None:
    m = _MTO.match(cond.strip())
    if not m:
        return None
    lo, hi, y = int(m.group(1), 16), int(m.group(2), 16), int(m.group(3))
    if hi < lo:
        return None
    chance = y / float(hi - lo + 1)
    if not 0.0 < chance <= 1.0:
        return None
    return chance
```

```python
def _body_lines(name: str) -> list[str] | None:
    fn = se.functions().get(name)
    if not fn:
        return None
```

Damage is only counted when `v and v >= 50` (strict `>=`), and `_damage_in` recurses at most 3 levels
(`if depth < 3`), skipping branches that still contain an `if`/`elseif`.

### 9.5 Python-specific behaviour to preserve

* **`int(m.group(1), 16)` and `int(m.group(2), 16)` — lo/hi are always base-16**, whether or not they carry a
  `$`. `Mto(1,$64)` -> 1, 100; but `Mto(1,100)` would read 100 as `0x100 = 256` and produce a wrong chance. All
  current gates use `$`-hex, so this is a latent trap, not a current bug.
* `m.group(3)` (`<=y`) is decimal (`int(..., )` default base 10).
* `_split` is depth-aware and yields `(cond, lines)` blocks, with `cond=None` for the `else` arm; `elseif`
  closes the previous block and opens a new one.
* `aVo` branch: `v = se._num(a[2]) if len(a) > 4 else None`, then `lo`/`hi` also guarded by `len(a) > 4`, and
  the value becomes `v * (lo + hi) / 200.0` (mean of two factors scaled by 100 each).
* `_actions()` memoises a module global (`_ACTIONS`), not an `lru_cache`.

### 9.6 Known traps

* This decoder must **not** feed combat (documented at module level): literals summed over a gated state machine
  overstate one attack. A port used by the diff harness is fine, but keep it out of the damage model.
* `se.calls(..., skip_story=True)` default drops calls preceded by the A904 story guard — a port must reproduce
  the guard skip or damage lists change.

---

## 10. `ordr/skills.py` (140 lines) — trigger proc selection

### 10.1 Public entry points

`skills() -> dict[str, ProcSkill]` (l.56), `expected_proc_dps(unit, cd, targets_aoe=3.0) -> float` (l.84),
`armor_reduces(damage_type) -> bool` (l.92), `proc_amount(amount, spell, armor, config, damage_type=None) ->
float` (l.101), `proc_area_damage(skill, armors, config, state=None) -> list[float]` (l.112),
`proc_combat_damage(skill, armor, config, state=None) -> float` (l.122), `proc_type_census() -> dict` (l.131);
frozen dataclass `ProcSkill` (l.28) with 12 fields.

### 10.2 Input format

`ordr.skills_extract.extract()` (call-graph walk of the same script) and `trait_procs(1)`; plus the literal
`SCRIPT_PROCS = {'h05C': ProcSkill('h05C', 0.075, 850000.0, 650.0, True, 0.0, 1.0, 1.5, 250000.0, True,
'DAMAGE_TYPE_NORMAL')}`.

### 10.3 Output shape

72 entries; `proc_type_census()` = `{'universal': 54, 'normal': 10, 'undecoded': 8}`. Each `ProcSkill`:
`unit: str, chance: float, damage: float, radius: float, spell: bool=False, secondary: float=0.0, lo: float=1.0,
hi: float=1.0, flat: float=0.0, roll_once: bool=False, damage_type: str|None=None,
secondary_type: str|None=None`.

### 10.4 Defaults and fallbacks

```python
                if getattr(s, "supported", False) and s.damage and 0 < s.chance <= 1:
                    rad = max([r for r in s.radius if r and r <= 2000], default=0.0)
                    pool = getattr(s, 'primary', None) or s.damage
                    i = max(range(len(s.damage)), key=s.damage.__getitem__)
                    primary = max(pool) if pool else s.damage[i]
                    sec = max(s.secondary) if getattr(s, 'secondary', None) else 0.0
                    lo = s.lo[i] if getattr(s, 'lo', None) and i < len(s.lo) else 1.0
```

```python
        for unit, proc in trait_procs(1).items():
            _S.setdefault(unit, proc)
        _S.update(SCRIPT_PROCS)
```

Fail-closed: unsupported handlers and chance `0` are dropped (never defaulted to 1). Missing `lo`/`hi` -> `1.0`;
missing radius -> `0.0`; missing secondary -> `0.0`. `SCRIPT_PROCS` **overrides** both extract and trait rows.

### 10.5 Python-specific behaviour to preserve

* `max(range(len(s.damage)), key=s.damage.__getitem__)` returns the **first** index of the maximum (Python's
  `max` keeps the first); `max(pool)` is a value max, not index.
* `_S` is a plain module global, mutated on first call; a second call returns the same dict object, and callers
  can mutate it.
* `expected_proc_dps` = `chance * (damage*mean + flat) * (aoe if radius else 1) / max(cd, 0.01)`; `cd<=0` is
  clamped to `0.01`, not rejected.
* `armor_reduces(None) is True` (undecoded = fail-closed, armor-scaled).
* `proc_amount` has two compatibility branches keyed on `config.armor_track` (`'legacy-all-procs'`,
  `'optimistic-e9'`); default path multiplies by `armor_mult(armor)` only for physical types.

### 10.6 Known traps

* `range(len(...))` with a very long list is fine, but `max` over an **empty** `pool` would raise; the guard
  `pool or s.damage` covers it.
* `trait_procs(1)` runs at import of the first `skills()` call; a port that memoises before loading traits
  changes which units win (`setdefault`).

---

## 11. `ordr/data_skills.py` (110 lines) — w3a-native combat skills

### 11.1 Public entry points

`read_w3a() -> dict` (l.10, `@lru_cache(None)`), frozen dataclasses `Hit{ability,chance,mult,bonus}`,
`Aura{ability,armor,radius}`, `MultiHit{ability,targets,radius}` (l.28-45), `unit_data_skills() -> dict`
(l.84, `@lru_cache(None)`), `multi_targets(unit) -> tuple[int,float]` (l.96),
`expected_mult(unit) -> tuple[float,float]` (l.104).

### 11.2 Input format

`war3map.w3a` (layout A.1, leveled) and `war3map.w3u` via `read_unit_fields`. Every w3a string value is passed
through `upgrades._s` at parse time (`f[(fid, lvl)] = _s(v)`, l.25) — so `TRIGSTR_` resolution happens **inside**
the parser, unlike w3q.

### 11.3 Output shape

* `read_w3a()`: 1683 keys, value `(orig_rawcode, {(field, level): value})`.
* `unit_data_skills()`: 143 keys -> `(tuple[Hit], tuple[Aura], tuple[MultiHit])`; includes the
  `'\x00\x00\x00\x00'` key (base peasant abilities `A0TH`/`A0TF`).
* `multi_targets` -> `(int, float)`, `expected_mult` -> `(float, float)`.

### 11.4 Defaults and fallbacks

```python
    if ch is None or (not m and not b):
        return None  # base-default fields not in map bytes -> not modeled
    return Hit(aid, float(ch) / 100.0, float(m) if m and float(m) > 1 else 1.0, float(b or 0))
```

```python
    if a is None or float(a) >= 0 or "enemies" not in tgt:
        return None
    return Aura(aid, float(a), float(f.get(("aare", 1)) or 0))
```

```python
    try:
        n = int(float(n)); rad = float(rad)
    except (TypeError, ValueError):
        return None
```

Defaults: `mult` -> `1.0` when absent/<=1; `bonus` -> `0.0`; `aare` -> `0.0` (via `or 0`); the whole entry ->
`None` when the map does not override the field. `_hit` divides chance by 100 (`0.16` from `16`).

### 11.5 Python-specific behaviour to preserve

* `_hit` looks up `("Hbh1",1),("Hbh2",1),("Hbh3",1)` for base `AHbh` and `("Ocr1",1),("Ocr2",1),("Ocr3",1)` for
  base `AOcr`; `_aura` requires base `AHad`, `("Had1",1) < 0` and `"enemies"` in `atar@1`; `_multi` requires
  base `Aroc`.
* `int(float(n))` truncates toward zero; a string `"3.9"` becomes `3`.
* `unit_data_skills()` iterates `read_unit_fields(w3u)` in file order and only keeps units with at least one
  hit/aura/multi; `map(...)` over `abis` preserves the `uabi` order.
* `expected_mult` sums `chance*(mult-1)` and `chance*bonus` in `uabi` order and starts from `(1.0, 0.0)` — float
  addition order matters for a byte-diff of a long ability list.

### 11.6 Known traps

* The `'\x00\x00\x00\x00'` unit is a real key here (section A.2). Filtering it out changes the dict size.
* `_aura`'s `"enemies" not in tgt` is a case-sensitive substring test on the resolved tooltip target string.
* `read_w3a` has no "level -> 0" fallback: values are keyed exactly by the level stored in the file.

---

## 12. `ordr/quest_source.py` (187 lines) — quest pool and swap state

### 12.1 Public entry points

`mto_value(oi, lo, hi) -> int` (l.99), `mto(roll, lo, hi) -> int` (l.109),
`SourceDraw(roll, native)` with `randint`/`choice` (l.115), `QuestState(roll, players=4, on_assign=None)`
(l.128) with `_draw`, `_dgo`, `slots(p=0) -> list[str|None]`, `can_swap(slot, rnd, p=0) -> bool`,
`swap(slot, rnd, p=0) -> bool`, `slot_of(code, p=0) -> int|None`, `complete(code, p=0) -> bool`; exception
`InvalidSimulation(RuntimeError)` (l.50) and `GuardedRollState(RollState)` (l.55); tables `POOL` (18),
`ASSIGN_BODIES` (18), `SOURCE_QUESTS` (18), `COMBO_LEGACY_KEY` (7), `SWAP_DEADLINE = 10`.

### 12.2 Input format

Pure Python over an injected roll state (`ordr.combat.RollState`, `ROLL_MODULUS`), no map bytes.

### 12.3 Output shape

`QuestState.ba: dict[(player, slot) -> str|None]`, `QuestState.done: dict[(player, slot) -> bool]`,
`es: list[str]` (remaining pool), `swap_used: dict[int, bool]`.

### 12.4 Defaults and fallbacks

```python
    return int(oi / LCG_MOD * (abs(hi - lo) + 1)) + min(lo, hi)     # mto_value
```

```python
        q = len(self.es) - 1
        i = mto(self.roll, 0, q)
        code = self.es[i] if 0 <= i <= q else None
        if 0 <= i <= q:
            self.es[i] = self.es[q]
            self.es.pop()
        return code
```

Out-of-range draw resolves to `None` (contract check for injected fixtures), never an exception. `players`
defaults to `4`. `can_swap` rejects non-int slots, out-of-range slots, `rnd >= 10`, a used swap, a completed
slot and an empty slot.

### 12.5 Python-specific behaviour to preserve

* `mto_value` is **float division then `int()` truncation toward zero**: `oi / (2**31-1) * (hi-lo+1)`. Rust must
  use `f64` and `as i64`/`trunc()`, not integer math (`oi * n / m` differs on some values).
* `QuestState.__init__` deals 3 slots per player in player-major order (`for p: for s:`), matching `A5t`/`t5t`.
* `_draw` swap-removes: `es[i] = es[q]; es.pop()` — this is order-sensitive and must be replicated exactly.
* `swap()` appends the old code to the **end** (`self.es.append(old)`) after drawing the new one — draw first,
  then push back.
* `slots(p=0)` requires all three keys to exist (`KeyError` otherwise).

### 12.6 Known traps

* `int()` truncates toward zero for negatives too; a negative `oi` (a broken fixture) yields a different index
  than floor division. `GuardedRollState` exists precisely to turn that into an `InvalidSimulation`.
* `COMBO_LEGACY_KEY` maps the four 조합 codes to legacy keys `Q001/Q002/Q003` that are *known-wrong labels*;
  a port must keep the mapping, not the semantics.

---

## 13. `ordr/story_rewards.py` (110 lines) — story stage rewards (pure)

### 13.1 Public entry points

`stage_side_effects(index: int) -> dict` (l.48), `credit_damage(credited, damage, max_life) -> float` (l.58),
`threshold_sm(n_active) -> int` (l.65), `contribution_pct(credit, max_life) -> float|None` (l.70),
`threshold_met(pct, sm) -> bool` (l.75), `payout_units(stage_raw) -> list[str]` (l.79),
`payout_wisps(raw, count) -> dict|None` (l.91), `mvp_index(contribs, my_init=0.0) -> int|None` (l.103).

Tables: `PLACED_UNITS`, `STAGES` (14 dicts), `ITEM_NOT_FROM_STORY`, `HERO_XP_PER_UNIT = 300`,
`HERO_XP_CALLBACKS`, `STORY_REWARD_ABILITY = 'A13A'`, `STORY_TECH_MARKERS`, `STORY_TECH_LINES`.

### 13.2 Input format

None — literal tables. `STAGES` entries: `raw, fn, lines(tuple), all(dict), thr(tuple|None), mvp(dict),
roll(str, optional), unmodelled(tuple, optional)`.

### 13.3 Output shape

`stage_side_effects` -> `{'techs': list[str], 'hero_xp_per_story_group_unit': int, 'permanent_ability': str|None}`.
For index 12: `{'techs': [], 'hero_xp_per_story_group_unit': 300, 'permanent_ability': None}`; index 13 adds
`'A13A'`. `threshold_sm` -> `30|25|20`.

### 13.4 Defaults and fallbacks

```python
def stage_side_effects(index: int) -> dict:
    tech = STORY_TECH_MARKERS.get(index)
    return {
        'techs': [tech] if tech else [],
        'hero_xp_per_story_group_unit': HERO_XP_PER_UNIT if index in (12, 13) else 0,
        'permanent_ability': STORY_REWARD_ABILITY if index == 13 else None,
    }
```

```python
    room = max(0.0, max_life - credited)
    return min(damage, room)
```

```python
    return None if max_life <= 0 else 100.0 * credit / max_life
```

```python
    return 30 if n_active == 2 else 25 if n_active == 3 else 20
```

Unknown stage -> `[]` (payout_units) / `None` (payout_wisps); negative room -> `0.0`; `max_life <= 0` -> `None`.

### 13.5 Python-specific behaviour to preserve

* `mvp_index` uses `if my <= c` — **ties go to the later slot**, and with `my_init=0.0` a zero-credit active
  slot still wins over nothing. `contribs` must be iterated in the given order.
* `payout_units` uses `for _ in range(1)` — always at most one copy per placed-unit key even if the count were
  > 0; it returns keys of `st['all']` that are in `PLACED_UNITS`.
* `threshold_met` uses `>=` on `float(sm)` (equality passes).

### 13.6 Known traps

* `contribution_pct` guard is `max_life <= 0`, not `credit <= 0`.
* `credit_damage` is `min(damage, room)` with `room` clamped at 0 — a negative `damage` would pass through.

---

## 14. `ordr/game_clock.py` (174 lines) — cast timing from w3a/w3u

### 14.1 Public entry points

`ability_times(ability: str, level: int = 1) -> tuple` (l.77, `@lru_cache(None)`) ->
`(acas: float, acdn: float, sources: tuple[str, ...])`;
`cast_point(raw: str | None) -> tuple` (l.118, `@lru_cache(None)`) -> `(seconds: float, source: str)`;
`caster_raw(spec, env=None) -> str | None` (l.132); `cast_delay(spec, env=None) -> tuple` (l.143);
`cast_spec(action: str, env=None) -> tuple | None` (l.150). Constants `BASE_SLK`, `ENGINE_EXTERNAL`,
`SELL_ABILITY`, `NAMED_CASTER_RAW`, `BASE_SLK_URL`.

### 14.2 Input format

`war3map.w3a` via `data_skills.read_w3a()`, `war3map.w3u` via `episode._fields()` (`read_unit_fields`), a
private `_w3u_base()` that re-walks the w3u headers, and `BASE_SLK` (engine-external literals).

```python
@lru_cache(None)
def _w3u_base():
    """new raw -> original (base) raw, from war3map.w3u custom table headers."""
    ...
            out[new.strip('\x00') or orig] = orig
```

### 14.3 Output shape

`ability_times` -> `(float, float, tuple[str, ...])`; `cast_point` -> `(float, str)`; `cast_delay` ->
`(acas + cpt, acdn, sources)`; `cast_spec` -> `(ability, caster_key, caster_uid_or_None, level)` or `None`.

### 14.4 Defaults and fallbacks

```python
    for fid in ('acas', 'acdn'):
        v = fields.get((fid, level), fields.get((fid, 1)))
        if v is not None:
            out.append(float(v)); src.append(f'{ability} {fid}={float(v):g} (war3map.w3a)')
        elif fid == 'acas' and base in BASE_SLK['ability_cast1']:
            out.append(BASE_SLK['ability_cast1'][base]); src.append(...)
        else:
            out.append(0.0); src.append(f'{ability} {fid}: not overridden, base {base} not tabled -> 0')
```

```python
    if raw is None:
        return 0.0, 'caster unknown -> 0'
    ...
    return 0.0, f'{raw} castpt: base {base} not tabled -> 0'
```

Order of precedence: map override at the requested level, then level 1, then base-SLK (`acas` only, and only for
the 7 tabled bases: `AHpx, ANcl, AHta, Arsg, ANsg, AHtc, AAns`), then `0.0`. `acdn` has **no** SLK fallback
(always `0.0` when absent). Unit cast point: override, then the 16 tabled bases, then `0.0`.

### 14.5 Python-specific behaviour to preserve

* Sources are formatted with `f'{float(v):g}'` — 6 significant digits, trailing zeros removed
  (`2.0` -> `2`, `0.2` -> `0.2`). This string is observable in `families()`-adjacent reports; a Rust `{}` would
  print `2` for f64 but `0.30000000000000004` for a long literal, so use a `%g`-equivalent.
* `_w3u_base()` keys `new.strip('\x00') or orig` — it therefore **does** include `hpea` (unlike
  `read_unit_fields`).
* `caster_raw` walks `('army','bench','held')` and returns the first `a.raw` for the matching `a.uid`; returns
  `None` if the uid is not found (so the cast point becomes 0).
* `cast_spec('search')` picks level 2 iff `env.search_cooldown == 80.0`.

### 14.6 Known traps

* `fields.get((fid, level), fields.get((fid, 1)))` — the *fallback* is evaluated eagerly (a dict lookup), no
  side effects, but a level-0 store is never consulted.
* `_w3u_base` duplicates the layout walk with **its own** skip logic (`t == 3` -> `_read_string`, else `pos += 4`)
  and ignores `leveled`; it is not interchangeable with `read_unit_fields` (it keeps `hpea`, skips type-0
  sign issues entirely).
* `caster_raw` returns the rawcode of the unit that has the uid, but `cast_point` then looks up `episode._fields`
  (i.e. `read_unit_fields`), which has no `hpea` — so a peasant caster silently falls to the base-SLK value.

---

## 15. `ordr/navigation.py` (183 lines) — 항법 catalog (the `nav*.py` of the brief)

### 15.1 Public entry points

`alo_dispatch(nlo: int, wlo: int) -> str` (l.37), `alo_reroll_nlo(draw: int) -> int` (l.42),
`alo_roll(mto, ev: int) -> tuple[str, list[tuple[int,int,int]]]` (l.47), `kc_mana_gain(kind, round_no=None)`
(l.73), `alchemy_ingredients(raw) -> tuple[tuple[str,int], ...]` (l.95),
`timeout_default(round_finished, has_navigation, active=True) -> str|None` (l.116),
`a0ii_rider(level, hits_since_big=0) -> tuple|None` (l.129), `royal_proc_damage(attack_cooldown) -> float|None`
(l.148), `bounty_roll(roll, pity) -> tuple[bool,int]` (l.163), `implemented() -> list[str]` (l.170),
`partial() -> list[str]` (l.174), `coverage() -> dict` (l.178).

Tables: `CHOICES` (13 tuples `(action, category_fn, idx, name, status, reason, cite)`), `GATE`,
`ALO_FAMILY = {1:'UPo',2:'gPo',3:'PPo',4:'CPo'}`, `KC_ROUND_MANA`, `KC_POTION_MANA`, `HELPSHOP_MANA` (13),
`ALCHEMY_TARGET_ABILITIES`, `ALCHEMY_TARGET_RAWS`, `UNIQUE_DIG_USES` (11), `TIMEOUT_ROUND = 24`, `A0II_RIDER`,
`A0II_LV2_FINISHER`, `A0II_FINISHER_HITS = 3`, `ROYAL_PROC_*`, `BOUNTY_DENOMINATOR = 10000`,
`BOUNTY_PITY_STEP = 8`.

### 15.2 Input format

No map bytes; `alchemy_ingredients` imports `ordr.episode.recipes()` (which reads the map) at call time.

### 15.3 Output shape

`alo_dispatch` -> `f'navi:{ALO_FAMILY[nlo]}:{wlo}'` (`KeyError` outside 1..4). `alo_roll` -> `(action,
[(lo, hi, result), ...])`. `coverage()` -> `{'source_choices': 12, 'random_entry': 1, 'implemented': [...],
'partial': [...], 'partial_missing': {...}, 'full': [...], 'unsupported': {}}`.

### 15.4 Defaults and fallbacks

```python
def alo_reroll_nlo(draw: int) -> int:
    return draw + 1 if draw >= 2 else draw
```

```python
    if kind == 'potion':
        return KC_POTION_MANA[1]
    if kind == 'e0ix' and round_no is not None:
        return min(KC_ROUND_MANA[3], KC_ROUND_MANA[1] + int(KC_ROUND_MANA[2] * float(round_no)))
    return None
```

```python
    if attack_cooldown is None or attack_cooldown <= 0:
        return None
```

```python
    if not level or level <= 0:
        return None
```

### 15.5 Python-specific behaviour to preserve

* `alo_roll` draw order is exactly `Mto(1,4)`, then `Mto(1,3)`, then the conditional re-roll — the shared LCG
  state makes the order observable.
* `alo_roll` re-rolls only when `nlo == 2` **and** (`ev >= 2` or (`ev == 1 and wlo == 1`)); `ev` is the map's
  `Ev` counter.
* `royal_proc_damage` = `min(flat + slope*(acd-0.38) if acd>0.38 else flat, acd*flat/0.38)`; both branches use
  `f64`.
* `bounty_roll(roll, pity)` returns `(True, 0)` when `roll <= 1 + pity`, else `(False, pity + 8)`.
* `kc_mana_gain` truncates with `int(...)` (`R2I` semantics), and caps at 100.

### 15.6 Known traps

* `CHOICES` is both data and the input to `action_audit.families()`; its tuple positions are load-bearing
  (`action, fn, idx, name, status, reason, cite`). One of its `reason` strings is multi-KB.
* `coverage()['source_choices']` is the literal `12`; `CHOICES` has **13** entries (12 + `navi:random`).
* `alchemy_ingredients` returns `tuple(out)` where `out` is a `list` extended per recipe in
  `episode.recipes()` order.

---

## 16. `ordr/rules.py` (474 lines) — `CitedRule` and the numeric rule tables

### 16.1 Public entry points

`class Difficulty(IntEnum)` (l.14: EASY=1 .. NIGHTMARE=6), `KOREAN_NAME`, `class CitedRule` (l.34),
~100 `CitedRule` constants (`EASY_CLEAR` .. `SOLO_GOLD`), `BASE_LIMIT`, `LATE_LIMIT`, numeric constants
(`STARTING_DEATHS=20`, `LATE_ROUND=41`, `PLAYERS=4`, `NORMAL_SPAWNS=35`, `EARLY_BOSS_SPAWNS=1`,
`LATE_BOSS_EXTRA=1`, `UCZ_SNAPSHOT_DK=65`, `EASY_HP_FACTOR=0.85`, `EASY_STORY_HP_FACTOR=0.80`), and
`spawns_per_player`, `unit_count_limit`, `warning_margin`, `round_seconds`, `unit_count_zero_map`.

```python
@dataclass(frozen=True)
class CitedRule:
    snippet: str
    note: str
```

There is **no `verify()` method**. See section B.

### 16.2 Input format

None at import; verification happens in tests against the map corpus.

### 16.3 Output shape

Frozen dataclass with exactly two `str` fields. Equality/hash are field-based, so two rules with the same
snippet+note compare equal.

### 16.4 Defaults and fallbacks

`spawns_per_player`: `<=0 -> 0`; `is_early_boss = round_number % 10 == 0 and round_number <= 50`;
`extra` only when `round_number > 50 and round_number % 5 == 0`.
`unit_count_limit`: `LATE_LIMIT` only for `round_number >= 41` and the two late difficulties, else `BASE_LIMIT`.
`round_seconds`: `60` only for `0 < r <= 50 and r % 10 == 0`, else `32`.
`warning_margin`: `15` for `r <= 40`, else `10`.

### 16.5 Python-specific behaviour to preserve

* `Difficulty` is an `IntEnum`: `BASE_LIMIT[Difficulty]` keyed by enum; a Rust port keyed by `u8` must map the
  same six values and must not accept 0 or 7.
* Multi-line snippets embed `\n` (e.g. `WARNING_MARGIN`, `EASY_END`, `ROUND_START_FN`) and colour codes such as
  `|r`, `|cffff00ff` — they are byte-for-byte substrings of the LF-only script.

### 16.6 Known traps

* A snippet may occur in more than one place; nothing anchors it to a line or a function.
* `EASY_CLEAR = "41라운드|r 진입시 클리어합니다."` — the `|r` is a Warcraft colour terminator embedded *inside*
  the sentence; "cleaning up" the text breaks the citation.

---

## 17. `ordr/hidden.py` — `w3b` destructable parser (the `.w3b` of the brief)

`_read_string(data, pos) -> (str, int)` (l.89) and `read_object_fields(data) -> dict[str, dict]` (l.96) implement
layout A.1 for w3b **and** w3d; `destructables(data=None) -> dict` (l.138), `destructable_hp(raw, data=None) ->
float` (l.144), `hidden_destructable_hp() -> dict` (l.152).

Keying is `out[new] = fields` (l.132) — the null-key defect shape, harmless because w3b has **0** table-0
entries. Values are `latin1` strings and **unsigned** ints. `bhps` is stored type-2 real, so
`destructable_hp` returns `float(...)`; a missing row/field raises `KeyError`. 12 destructables total;
`hidden_destructable_hp()` resolves `B004`, `B005`, `B008`.

---

## B. The citation rule (requirement 1) — `cite.rs` must match this exactly

There is no `rule_check.py`. The rule is defined by two artifacts:

**1. `tests/test_all_citations_resolve.py`** (the normative one). It walks every module in `ordr`, collects every
`CitedRule` instance by `isinstance`, and asserts:

```python
def _corpus():
    script = (UNPACK / 'war3map-recovered.j').read_bytes().decode('utf-8', 'replace')
    strings = (UNPACK / 'war3map.wts').read_bytes().decode('utf-8', 'replace')
    return script, strings
...
        missing = [(m, a, s) for m, a, s in _all_citations() if s not in script and s not in strings]
```

**2. `ordr/shop_h062.py:25-36`** (a `Cite` class, not `CitedRule`):

```python
@dataclass(frozen=True)
class Cite:
    snippet: str
    note: str

    def verify(self) -> bool:
        return self.snippet.encode('utf8') in _script()

@lru_cache(maxsize=1)
def _script() -> bytes:
    return (UNPACK / 'war3map-recovered.j').read_bytes()
```

### The contract

* **Matching is a plain substring test over the whole decoded corpus, not per line, not exact-match, not
  word-bounded.** A snippet may span lines (it contains `\n`) and may match inside a comment, a string literal,
  or a different function than the one the note names.
* **There is no normalisation at all**: no trimming, no lowercase, no whitespace collapsing, no Unicode NFC/NFD,
  no `\r` stripping. The snippet is compared as-is.
* The corpus is `war3map-recovered.j` **OR** `war3map.wts`; a snippet is valid if it appears in *either*. Both are
  decoded `utf-8`/`replace`.
* `CitedRule.note` must be non-empty (`test_every_citation_carries_a_note`), and the walk must find
  `>= MIN_EXPECTED_CITATIONS = 200` instances across more than one module
  (`test_the_audit_covers_a_substantial_number_of_rules`).
* `shop_h062.Cite.verify()` compares **bytes** (`snippet.encode('utf8') in raw_file_bytes`), i.e. the script only
  (never wts). For a valid-UTF-8 script the two rules are equivalent; the byte form is the safer one to port.

### Rust `cite.rs` requirements

1. Load `war3map-recovered.j` and `war3map.wts` as `String::from_utf8_lossy(bytes)` **without stripping the BOM**
   (verified identical to Python: section 0), or keep raw `Vec<u8>` and compare `snippet.as_bytes()` for the
   `shop_h062` variant.
2. `fn resolves(snippet: &str) -> bool { script.contains(snippet) || wts.contains(snippet) }`.
3. No trimming/normalisation anywhere on either side.
4. `note` non-empty; count `>= 200`.
5. A snippet with CRLF would never resolve (both files are LF apart from the wts CRLF; the wts snippets in use
   are single-line), so do **not** normalise line endings.

---

## C. `action_audit.families()` contract

### C.1 Signature and input

`families() -> list[dict]` (`ordr/action_audit.py:148`), no arguments, no caching. Inputs:

* `ordr.navigation.CHOICES` (l.152-177) — 12 handler rows plus `navi:random`;
* two literal exchange loops (l.178-194, 7 `exchange:*` rows);
* the literal `G` list (l.195-216, **18** tuples `(sid, kind, impl, fidelity, reason, env_actions, phase,
  profiles, remaining, path)`);
* the literal `reviewed` dict (l.248-387): **25 written entries, 21 distinct keys**;
* 4 `open_e0**` records appended individually (l.599, 612, 624, 638);
* `warehouse` (l.659-674) and `berry_shop` (l.675-683) appended individually;
* `ordr.game_clock.ENGINE_EXTERNAL` (l.684-687), copied into `engine_external` for the 14
  `STEP38_CLOCK_FAMILIES` rows whose fidelity is `engine-approx`.

Returns **65 records** = 13 (`navi`) + 7 (`exchange`) + 18 (`G`) + 21 (`reviewed`) + 4 (`open_e0**`) + 1
(`warehouse`) + 1 (`berry_shop`), emitted in that order and then
`return sorted(out, key=lambda r: r['stable_id'])` (l.688).

**Shadowed literal entries:** `reviewed` writes `'gamble_h06B'`, `'gamble_h06C'`, `'gamble_h06D'` and
`'gamble'` twice each. Python keeps the **last** value, so the first occurrence of each of those four keys is
dead code (its prose and evidence never reach the output) while the key itself still emits once. A Rust port
must reproduce the surviving values, not the union.

Everything in `families()` is a literal table **except** three live reads:

1. `from ordr import navigation as nav` (import-time module data),
2. `from ordr import game_clock as GC` (l.684; imports `data_skills` -> **reads `war3map.w3a`/`w3u`**),
3. `_tests_mentioning()` (l.108-113), which **scans `tests/test_*.py` on disk** for the literal and returns
   matching file names.

### C.2 The 65 records

`_fam()` (l.116-121) builds every record with exactly these 16 keys:

| key | type | meaning |
|---|---|---|
| `stable_id` | `str` | unique id, also the sort key |
| `candidate_kind` | `str` | one of `CANDIDATE_KINDS` (14 values, l.25) |
| `impl_label` | `str` | code/catalog label: `implemented` / `exposed` / `partial` / ... |
| `fidelity` | `str` | one of `FIDELITY` (7 values, l.19) |
| `fidelity_reason` | `str` | prose, often multi-KB; carries the `[...]` citation suffix |
| `env_actions` | `list[str]` | action literals or family patterns |
| `phase` | `str` | `build` / `combat` / `build+combat` / `any` |
| `profiles` | `list[str]` | `['autonomous']`, `['compat','autonomous']`, ... |
| `source_evidence` | `list[str]` | citations |
| `engine_assumptions` | `list[str]` | |
| `effect_test_evidence` | `str` | default `'unit tests (fixture)'` |
| `path` | `str` | `natural` / `fixture` / free text |
| `remaining_unmodelled` | `list[str]` | |
| `full_evidence` | `dict \| None` | required for `full`; `{'source','implementation','checks': [...], 'tests': [...]}` |
| `tests` | `list[str]` | **filesystem-derived** (see C.3) |
| `engine_external` | `list[dict]` \| absent | present on exactly 14 records |

Key presence: 15 keys on all 65; `engine_external` on 14 (`STEP38_CLOCK_FAMILIES` ∩ `engine-approx`).

### C.3 Field computation

* `fidelity` is **not computed** from evidence. It is assigned:
  * `navi:*` rows: `'full'` only when `status == 'full'`; otherwise `'partial'` if status is
    `implemented`/`partial`, else `'unsupported'` (l.176).
  * `exchange:*`, `reroll`, `search`, `sell_*`, `recycle_uid`: the literal `'engine-approx'`.
  * `G` / `reviewed` rows: the literal 4th/2nd element.
  * Totals: `{'partial': 22, 'full': 27, 'engine-approx': 14, 'alias': 2}`.
* `remaining_unmodelled`: for `navi:*` rows, `[reason.split('not modelled:', 1)[1].strip()]` when the reason
  contains the literal `'not modelled:'`, else the whole reason (l.175); for every other row the literal list.
* `full_evidence`: literal dicts, attached only where the row is `full`
  (`quest_reroll_slot`, `open_wisp`, the five `STEP36_SELL_EVIDENCE` keys, and the per-`k` blocks in the
  `reviewed` loop at l.395-673). `tests/test_action_family_full_is_earned.py` enforces that a `full` row has it.
* `tests`: `_tests_mentioning(test_literal or env_actions[0].split('<')[0].rstrip(':@') if env_actions else sid)`
  — note Python's precedence: the `or` binds before the conditional expression, so this is
  `tests_mentioning((test_literal or env_actions[0].split('<')[0].rstrip(':@')) if env_actions else sid)`.
  It reads `ROOT/tests/test_*.py` sorted by filename and returns every file whose text contains the literal.
* `engine_external` (l.684-687) is `[dict(e) for e in GC.ENGINE_EXTERNAL]` — a **copy**, so callers cannot
  mutate the module constant.

`normalize(key)` (l.37-51) is the other public helper: maps a concrete action literal to a family pattern
(`reroll:<uid>`, `fuse:<ability>`, `sell:<rarity>:<uid>`, `trait:<spell>@<uid>`, `move:<uid>:<lane>` ...).

---

## D. Determinism hazards

Legend: **PINNED** = a test or a comparator locks it; **LATENT** = no test, a naive port can silently diverge.

| # | hazard | where | status |
|---|---|---|---|
| 1 | `.tests` field depends on the **tests directory contents** (file names / text) | `action_audit._tests_mentioning` l.108 | LATENT for a byte-diff of `families()`: adding/renaming a test changes the JSON |
| 2 | Dict **insertion order** is the output order | `read_unit_fields` (file order, table 0 then 1), `parse_objects`, `read_w3q`, `read_w3a`, `unit_data_skills`, `applies`, `researchers`, `parse_recipes` (script order), `stages`, `CHOICES` | LATENT: a Rust `HashMap` reorders everything. Use an order-preserving map (IndexMap / Vec of pairs / BTreeMap only where the Python side sorts) |
| 3 | `sorted(...)` vs insertion order | `extract_script` -> `sorted(out)`; `families()` -> `sorted(by stable_id)`; `trait_use.extract` -> `rows.sort(key=spell)`; `unresolved`/`aliases`/`casters` -> `sorted(set(...))` | LATENT both ways: these must sort; everything else must not |
| 4 | `set` iteration | `skills_extract._walk` (`for n in nxt`, plus `depth > 4` pruning), `extract_script` events (only `len`), `coverage` | measured identical for `PYTHONHASHSEED` in {0,1,7,99,12345,424242} (sha of the full extract = `f1a284a5...`); **LATENT** in principle, not observed |
| 5 | `PYTHONHASHSEED` | any `dict`/`set` of `str` | not pinned anywhere; only #4 is affected and it did not move |
| 6 | `lru_cache` / module globals | `read_w3q`, `wts`, `upgrades`, `applies`, `researchers`, `cascades`, `start_levels`, `read_w3a`, `unit_data_skills`, `ability_times`, `_w3u_base`, `cast_point`, `_w3a`, `_script`, `_units`, `_map_text`, `_ACTIONS`, `_S`, `_TEXT`, `_FUN`, `_CODEVAR`, `_TRIG` | LATENT: caches return the **same mutable object**, so a caller mutating `read_w3q()`'s inner dict changes later reads. `read_unit_fields` and `parse_objects` are **not** cached and re-parse per call |
| 7 | Import-time map reads | `fusion_counters.KING_RECIPES` (calls `parse_recipes()`), `game_clock` imports `data_skills` when `_w3a()` runs, `action_audit` imports `navigation`/`game_clock` | LATENT: a "pure table" module cannot be loaded without the map bytes; error paths differ |
| 8 | Float formatting | `game_clock` source strings `f'{float(v):g}'`; `nearest` none | LATENT: `:g` = 6 significant digits; Rust `Display` differs |
| 9 | Float arithmetic order | `upgrades.bonus` (`tot += base + mod*(L-1)`), `data_skills.expected_mult`, `skills.expected_proc_dps`, `trait_skills._mean` | LATENT but benign today (values are exact in f64 except `mod*(L-1)` sums); must still use f64, never f32 |
| 10 | Integer vs float division | `trait_skills`: `chance/100.0`, `flat*(lo+hi)/2.0`; `quest_source.mto_value`: `int(oi/LCG_MOD*(...))`; `story_rewards.contribution_pct`; `skill_decode`: `y/float(hi-lo+1)`, `/(200.0)`; `skills`: `/max(cd,0.01)` | **PINNED** for `mto_value` by the LCG tests; LATENT elsewhere: `int()` truncates toward zero, `//`-like semantics must not be used |
| 11 | File mtime / locale | nowhere | no risk |
| 12 | `Path(__file__).resolve().parents[1]` | `objects.UNPACK` | LATENT: the Rust binary needs an explicit unpack root, not a repo-relative guess |
| 13 | `sha256` of inputs | `action_audit.build()['inputs_sha256']` | deterministic, but ties any output JSON to exact file bytes |
| 14 | Regex flags | `re.S` in `fusion._PAT`, `upgrades.wts`, `skill_decode` none; `re.M` in `skills_extract.functions`; `re.I` in `skill_decode._IF/_ELSEIF/_MTO` | LATENT: dropping `re.I` in `_MTO` (`^mto(...)`) changes nothing today (all call sites are `Mto(`), but `_IF` uses lowercase `then` in the script |
| 15 | `re.match` vs `re.search` | `_FUNC` (match), `_EVENT`/`_ISSUE`/`_SPELL` (findall/search) | LATENT: `_CHAT_DIRECT.search` on the **stripped** line |

---

## E. Counts to hit (measured on the pinned inputs)

| probe | result |
|---|---|
| `len(read_unit_fields(w3u))` | **1408** (1407 real rawcodes + the `"\x00\x00\x00\x00"` key; `hpea` absent) |
| `parse_recipes()` | **267 recipes**, **234** `usable()` |
| `len(read_w3q())` | **110** (7 base-keyed + 103 custom) |
| `families()` | **65** records, fidelity split `{'partial': 22, 'full': 27, 'engine-approx': 14, 'alias': 2}` |
| abilities probe as written in the brief | prints **`n/a`** — `ordr.objects` has no `parse_objects`; the parser lives in `action_inventory` |
| `action_inventory.parse_objects(w3a, leveled=True)` | **1683** (7 base-keyed + 1676 custom) |

Supporting numbers a diff harness should also pin:

| quantity | value |
|---|---|
| `parse_objects(w3u, leveled=False)` | 1408 (`hpea` present under its own key) |
| `parse_objects(w3t, leveled=False)` | 15 |
| `parse_objects(w3d, leveled=True)` | 39 |
| `parse_objects(w3b, leveled=False)` | 12 |
| `parse_objects(w3q, leveled=True)` | 110 |
| `read_w3a()` | 1683 |
| `wts()` | 10897 entries, ids 0..11090, 10822 with a `//` comment |
| `upgrades()` (ratx) | 40 |
| `applies()` / `researchers()` | 461 / 22 |
| `cascades()` | 4 upgrade ids, 21 child ids |
| `start_levels()` | 28 |
| `unit_data_skills()` | 143 (142 units + null key) |
| `skills()` | 72; census `{'universal':54,'normal':10,'undecoded':8}` |
| `trait_procs(1)` / `(2)` | 10 / 10 (`TRAIT_SKILLS` has 40 entries) |
| recipe rows total | 1574 |
| GOLD rows / sum | 25 rows, `sum == 225000` = 30000 + 9x5000 + 15x10000 |
| `episode.recipes()` | 232 (gold total 200000) |
| fusion `KING` rows / `KING_RECIPES` | 75 / 75 |
| `read_round_unit_ids` / `read_boss_unit_ids` | 60 (rounds 1..65) / 8 (rounds 10..65) |
| `spawn_hit_points` lengths for rounds 1 / 10 / 55 | 35 / 1 / 36 |
| `navigation.CHOICES` | 13 (12 handlers + `navi:random`) |
| `story_rewards.STAGES` | 14 |
| `quest_source.SOURCE_QUESTS` / `ASSIGN_BODIES` | 18 / 18 |
| `policy` note | `usable()` count is 234 both before and after the `fj` fix; only the gold cost changed |

---

## Trap index (ordered by blast radius)

1. **`fj` written as `$hex`** (`fusion._REQ`) — 25 GOLD rows / 25 recipes; 22 still `usable()`, 15 craftable on
   EASY; a `(\d+)` port silently makes them free. Pinned by `tests/test_fusion_hex_fj.py`.
2. **`\x00\x00\x00\x00` key in `read_unit_fields`** — `hpea` missing, null-key entry present, leaks into
   `unit_data_skills()`; pinned (as a defect) by `tests/test_trait_handlers.py:124`.
3. **Unsigned vs signed type-0** — 22 negative `udup` fields read as `4294967xxx` by `read_unit_fields`/`hidden`
   and as negative by `parse_objects`/`read_w3q`/`read_w3a`.
4. **latin1 vs utf8-replace strings** — 18 `umdl` fields decode differently between readers.
5. **Insertion order everywhere** — a `HashMap` port changes `applies()`, `unit_data_skills()`, `parse_recipes()`,
   `read_w3q()`, `read_w3a()`, `families()` inputs.
6. **Citation = raw substring, no normalisation** — any trimming/case-folding/line-end normalisation breaks
   requirement (1) in both directions (accepts wrong, rejects right).
7. **LF-only regexes** — CRLF-normalising the script yields 0 recipes, 0 function bodies, 0 citations.
8. **BOM** — stripping the wts BOM shifts the decoded text; Python keeps it.
9. **`int(lo, 16)` in `skill_decode._MTO`** — a bare decimal bound would be read as hex.
10. **`mto_value` float truncation** — `int(oi / MOD * n)`, not integer arithmetic.
11. **`read_unit_fields` is uncached** while `episode._fields`/`read_w3a`/`read_w3q` are cached globals; mutating
    a cached dict is visible to later readers.
12. **`families()['tests']` scans the filesystem** — not a pure function.

---

## PRIORITY ORDER

Dependency order (each wave is verifiable against the previous one; the Rust side should carry a
`dump` subcommand per wave and diff it against a Python `json.dumps(..., ensure_ascii=False, sort_keys=...)`
fixture produced by the corresponding Python function).

### Wave 0 — corpus + primitives (nothing else can be diffed without these)

1. `war3map-recovered.j` loader: bytes -> `String` (UTF-8, lossy, BOM preserved), LF-only, plus the raw-bytes
   handle for `shop_h062.Cite`.
2. `war3map.wts` loader + `wts()` table (10897 entries) — needed by `_s`, `read_w3a`, `upgrades`, `name`.
3. `jass_rawcode` / `_rc` / `_h` (`bytes.fromhex(...).decode(latin1)`) and `_jass_int`.
4. `cite.rs` (section B) — 200+ citation fixture; cheapest possible fixture, and it validates the loader.

### Wave 1 — the object-mod reader and its two variants

5. `read_unit_fields` (unsigned, latin1, `new_id` key, no cache) — **the single most depended-upon parser**:
   `episode._fields`, `upgrades.applies/researchers`, `data_skills.unit_data_skills`, `shop_h062`,
   `game_clock.cast_point`.
6. `parse_objects(data, leveled)` (signed, utf8, table-aware keying) — unlocks w3a/w3t/w3q/w3d/w3b dumps and
   `action_inventory.extract_objects`.
7. `_w3u_base` (base-id map) and `read_w3q` (leveled reader + `(fid, level)` keys).

Fixtures produced here first: w3u field dump (1408 keys, values with their exact Python types), w3a/w3t/w3q/
w3d/w3b key lists + field dicts.

### Wave 2 — the two text parsers with hard fixtures

8. `fusion.parse_recipes` (+ `_jass_int`, `usable`, `needs`, `charge_need`, `rmax_round`, `skpt_need`,
   `ifct_rows`) — fixture: 267 recipes / 1574 rows in script order, gold sum 225000.
9. `upgrades.upgrades` / `next_cost` / `bonus` / `can_research` / `research` / `cascades` / `start_levels`.
10. `data_skills` (`read_w3a` with `_s`, `_hit`/`_aura`/`_multi`, `unit_data_skills`).

### Wave 3 — inventory + rules

11. `rules.rs` (`Difficulty`, `CitedRule` constants, limit/timer functions).
12. `action_inventory.parse_objects`, `extract_script`, `extract_objects`, `sync_registry`, `coverage`.
13. `action_audit.families()` — depends on `navigation.CHOICES` + `game_clock.ENGINE_EXTERNAL` + the tests
    directory; produce the 65-record JSON fixture **last** in this wave (it is the widest aggregate).

### Wave 4 — simulation-adjacent pure models

14. `quest_source` (`mto_value`/`QuestState`) — needs the shared LCG `RollState` port.
15. `trait_use.extract` / `classify_h07a` (text scanners), `trait_skills.trait_procs`, `skills.skills`
    (needs `skills_extract`), `skill_decode.decode`.
16. `story_rewards`, `navigation`, `fusion_counters`, `fusion_quest`.

### Wave 5 — engine-external glue

17. `game_clock` (`ability_times`, `cast_point`, `cast_delay`, `cast_spec`) — needs w3a + w3u + `BASE_SLK` and the
    `:g` formatting.

**Why this order:** everything downstream of the w3u table (episode fields, upgrade applicability, native skills,
cast points) fails identically if `read_unit_fields` is wrong, so diffing wave 1 first contains the blast radius.
`fusion.parse_recipes` is second because it is the only parser whose historical bug produced a *semantic* (not
structural) divergence, and its fixture (267/1574/225000) is the sharpest single check in the repo.
