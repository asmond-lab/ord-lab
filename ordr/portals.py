"""Map-cited individual portal eligibility and destinations.

Citations are from waves/ordr-2331-rules/unpack/war3map-recovered.j.
These primitives do not invent path timing, whole-army teleport, or automatic
attacks. User observation t4u is not treated as a map citation.
"""
from __future__ import annotations

# RiF destinations IS[0..3] = jc,kc,nc,Cc (recovered.j 58185-58188, 81286-81289)
STORY_PADS = {
    0: (-7168.0, -4864.0, -7008.0, -4704.0),
    1: (-6560.0, -4864.0, -6400.0, -4704.0),
    2: (-7168.0, -5440.0, -7008.0, -5280.0),
    3: (-6560.0, -5440.0, -6400.0, -5280.0),
}
# Lane-side trigger rects Sc,Ec,Uc,Jc and exit hc (81290-81294)
ENTRY_REGIONS = {
    0: (-3392.0, 4864.0, -3072.0, 5120.0),
    1: (2624.0, 4864.0, 2944.0, 5120.0),
    2: (-3360.0, -256.0, -3072.0, 0.0),
    3: (2624.0, -256.0, 2944.0, 0.0),
}
EXIT_REGION = (-7072.0, -4064.0, -5920.0, -3552.0)
OC_RECT = (-6880.0, -5184.0, -6656.0, -4960.0)  # 81295
FTF_HOLD_X = -10400.0  # FtF first SetUnitX, recovered.j:5201
BLOCKED_OWNER_SLOTS = frozenset({5, 6})


def rect_contains(rect, x, y) -> bool:
    min_x, min_y, max_x, max_y = rect
    return min_x <= x <= max_x and min_y <= y <= max_y


def rect_center(rect):
    min_x, min_y, max_x, max_y = rect
    return ((min_x + max_x) / 2.0, (min_y + max_y) / 2.0)


def ftf_snap(dest_x, dest_y) -> dict:
    """FtF recovered.j:5200-5205. Intermediate X is a placement bypass, not travel."""
    return {
        'intermediate_x': FTF_HOLD_X,
        'final': (float(dest_x), float(dest_y)),
        'order': 'stop',
        'models_travel_time': False,
        'issues_attack': False,
    }


def _owner_blocked(owner_slot, owner_is_go, has_locust) -> str | None:
    if has_locust:
        return 'locust_Aloc'
    if owner_is_go:
        return 'owner_go'
    if owner_slot in BLOCKED_OWNER_SLOTS:
        return 'owner_computer_slot'
    return None


def evaluate_story_entry(player_id, has_locust, owner_slot, ct=0, la=0, owner_is_go=False) -> dict:
    """RiF recovered.j:26933-26945; blocked-path message KiF:18616-18619."""
    reason = _owner_blocked(owner_slot, owner_is_go, has_locust)
    if reason:
        return {'allowed': False, 'destination': None, 'reason': reason, 'primitive': None, 'order_after': None}
    if ct != 0 or la != 0:
        return {
            'allowed': False,
            'destination': None,
            'reason': 'boss_or_mission_unit_alive',
            'primitive': None,
            'order_after': None,
        }
    pad = STORY_PADS[int(player_id)]
    dest = rect_center(pad)
    snap = ftf_snap(*dest)
    return {
        'allowed': True,
        'destination': dest,
        'reason': 'rif_to_IS_pad',
        'primitive': 'FtF',
        'order_after': snap['order'],
    }


def evaluate_story_return(has_locust, owner_slot, start_xy, owner_is_go=False) -> dict:
    """HiF recovered.j:14958-14971 and eiF:50828+. Destination is start location."""
    reason = _owner_blocked(owner_slot, owner_is_go, has_locust)
    if reason:
        return {'allowed': False, 'destination': None, 'reason': reason, 'primitive': None, 'order_after': None}
    dest = (float(start_xy[0]), float(start_xy[1]))
    snap = ftf_snap(*dest)
    return {
        'allowed': True,
        'destination': dest,
        'reason': 'return_to_start_location',
        'primitive': 'FtF',
        'order_after': snap['order'],
    }


def classify_command_target(x, y) -> str | None:
    if rect_contains(OC_RECT, x, y):
        return 'oc'
    if rect_contains(EXIT_REGION, x, y):
        return 'exit'
    for player_id, rect in ENTRY_REGIONS.items():
        if rect_contains(rect, x, y):
            return f'entry_p{player_id}'
    for player_id, rect in STORY_PADS.items():
        if rect_contains(rect, x, y):
            return f'story_pad_p{player_id}'
    return None


LANE_HOLD = (-4992.0, 3456.0)  # lc rect center, waypoint cited in lane journals


def straight_distance(a, b) -> float:
    return ((a[0] - b[0]) ** 2 + (a[1] - b[1]) ** 2) ** 0.5


def story_route(player_id: int, movespeed: float, from_xy=LANE_HOLD) -> dict:
    """One-way story route built only from cited rect centers.

    Teleport legs are FtF snaps and model zero travel. Walking legs are
    straight-line geometry between cited rect centers, not a pathfinding model.
    The return leg from the start location back to the lane has no cited
    destination, so it stays UNKNOWN rather than being estimated.
    """
    if movespeed <= 0:
        raise ValueError('movespeed must be > 0')
    entry = rect_center(ENTRY_REGIONS[int(player_id)])
    pad = rect_center(STORY_PADS[int(player_id)])
    oc = rect_center(OC_RECT)
    exit_point = rect_center(EXIT_REGION)
    legs = [
        {'leg': 'lane_to_entry_region', 'distance': straight_distance(from_xy, entry), 'teleport': False},
        {'leg': 'entry_region_to_story_pad', 'distance': 0.0, 'teleport': True},
        {'leg': 'story_pad_to_oc', 'distance': straight_distance(pad, oc), 'teleport': False},
        {'leg': 'oc_to_exit_region', 'distance': straight_distance(oc, exit_point), 'teleport': False},
        {'leg': 'exit_region_to_start_location', 'distance': 0.0, 'teleport': True},
    ]
    walk = sum(leg['distance'] for leg in legs if not leg['teleport'])
    return {
        'legs': legs,
        'walk_distance': walk,
        'walk_seconds': walk / float(movespeed),
        'unknown_legs': ['start_location_to_lane'],
        'straight_line_not_pathing': True,
        'models_attack': False,
    }


def story_engage_seconds(player_id: int, movespeed: float) -> float:
    """Walk needed before story damage can start: lane->entry plus pad->Oc.

    Both legs are cited rect-center straight lines; the FtF teleports between
    them model zero travel. The return leg is not charged here.
    """
    route = story_route(player_id, movespeed)
    legs = {leg['leg']: leg['distance'] for leg in route['legs']}
    return (legs['lane_to_entry_region'] + legs['story_pad_to_oc']) / float(movespeed)


def classify_command_target_info(x, y) -> dict:
    return {
        'region': classify_command_target(x, y),
        'is_unit_position': False,
    }


# ---------------------------------------------------------------------------------------------------------------------
# Step43 lane E: two story residuals closed with map data (plus the engine metadata that is absent from the map).
# ---------------------------------------------------------------------------------------------------------------------

FUSION_POSITION_CITE = 72546


def fusion_output_position(player_id: int, caster_xy, is_undead: bool, has_A0TJ: bool, oj_center) -> dict:
    """v6t :72540-:72555: KNo creates every fusion output at WI,AI.

    72541-72544  if IsUnitType(caster,UNIT_TYPE_UNDEAD) and GetUnitAbilityLevel(caster,A0TJ)>0 -> GetRectCenter(Oj[p])
    72546        otherwise GetUnitX/Y(GetSpellAbilityUnit())
    The map has no third branch; an unknown caster position is therefore an env gap, reported as `known=False`.
    """
    if is_undead and has_A0TJ:
        return {'xy': (float(oj_center[0]), float(oj_center[1])), 'known': True, 'source':
                'v6t :72542-:72544 undead caster with A0TJ -> GetRectCenter(Oj[p])'}
    if caster_xy is None:
        return {'xy': None, 'known': False, 'source': 'v6t :72546 caster position unknown'}
    return {'xy': (float(caster_xy[0]), float(caster_xy[1])), 'known': True, 'source'
            : 'v6t :72546-:72554 caster position -> KNo :18313'}


# Story-unit abilities. Values are the map's own w3a overrides; the base rows are engine metadata (AbilityData.slk),
# because w3a stores only modifications over the base SLK. A904 is the marker: its Idef level 1 is 0, so it grants
# +0 armor (base AIde = DefenseBonus). A04Q's Def* fields are recorded but their field semantics are engine metadata
# and are NOT asserted here; the story unit has uaen 0, so no attack-time effect can arise in the model.
STORY_ABILITY_DATA = {
    'A904': {'base': 'AId1', 'fields': {'Idef': {1: 0}}, 'levels': 1, 'effect':
             'DefenseBonus Idef 0 -> +0 armor; marker only (w3a A904)', 'cite': 'war3map.w3a A904; :34051'},
    'A04Q': {'base': 'Aegr', 'fields': {'Def1': {1: 1.0}, 'Def2': {1: 0.0}, 'Def5':
              {1: 0.75, 21: 0.95, 41: 1.15}, 'Def7': {1: 0.0}, 'Def8': {1: 0.0}}, 'levels': 41,
             'effect': 'field semantics are engine metadata; not asserted by the map', 'cite': 'war3map.w3a A04Q; :34052'},
}


def story_unit_ability_effect(raw: str):
    return STORY_ABILITY_DATA.get(raw)


# Hidden-mission creep2 reward (the stage-2 body `EDt` :10056-:10083). It is listed on the story_portal residual
# because both chains share the Oc trigger; `hidden` itself stays disabled in the autonomous profile.
CREEP2_REWARD_LINES = (10065, 10068, 10071, 10076)


def creep2_reward(roll: int) -> dict:
    """EDt :10065 `if Mto(1,2)==1` -> h060 + 2 wood, else +7 wood; then spawn n00G (:10076)."""
    if roll == 1:
        return {'unit': 'h060', 'wood': 2, 'next_stage_raw': 'n00G'}
    return {'unit': None, 'wood': 7, 'next_stage_raw': 'n00G'}
