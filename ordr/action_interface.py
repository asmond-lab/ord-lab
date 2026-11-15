"""Legal-action masks over fields that run_easy_episode already has.

Portal eligibility stays UNKNOWN while unit world positions or Ct/lA are
absent. story_attack is forbidden when story_track is off, and UNKNOWN
under optimistic-zero-travel because FtF issues stop (map) while attack
on arrival remains user observation t4u — neither claim is erased.
"""

def legal_action_mask(*, story_track, has_lane_targets, unit_world_positions=None, ct=None, la=None):
    # evaluate_story_* is not wired here. Current episode state has no army
    # world positions and no Ct/lA, so portal actions stay UNKNOWN.
    portal = 'UNKNOWN'
    if story_track == 'off':
        story_attack = 'forbidden'
    else:
        story_attack = 'UNKNOWN'
    return {
        'attack_in_range_lane': 'allowed' if has_lane_targets else 'unavailable',
        'portal_story_entry': portal,
        'portal_story_return': portal,
        'story_attack': story_attack,
    }
