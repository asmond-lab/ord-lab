"""Reconstruct WC3 replay selection and control groups from parsed actions.

Semantics follow w3gjs@4.4.0 ActionParser ids 0x16-0x1E and
http://w3g.deepnode.de/files/w3g_actions.txt (document 1.01, 2006-03-25).
0x16 selectMode 1 adds handles; 2 removes them. 0x17 stores a group without
changing selection; 0x18 loads that assigned set and recovers membership
confidence. 0x19 records subgroup handle plus type bytes only. 0x1A is a no-op.
0x1B is the post-1.14b Unknown 10-byte record (parser: skip(1)+NetTag, APM-);
it does not mutate the unit selection set and does not taint membership.
0x1C-0x1E similarly do not rewrite the unit selection set. Unknown is not
sticky forever: assigned 0x18 recall and 0x16 mode-1 onto an empty set recover.
Network tags are not rawcodes or live world identities.
"""
from __future__ import annotations

from dataclasses import dataclass, field

SELECT_ADD = 1
SELECT_REMOVE = 2
GROUP_COUNT = 10


def _as_handle(value):
    if value is None:
        return None
    return (int(value[0]), int(value[1]))


def _as_handles(values):
    return [_as_handle(item) for item in (values or [])]


def _order_hex(order_id):
    if not order_id:
        return None
    value = int(order_id[0]) | (int(order_id[1]) << 8) | (int(order_id[2]) << 16) | (int(order_id[3]) << 24)
    return hex(value)


@dataclass(frozen=True)
class PlayerSelectionState:
    selection: frozenset = frozenset()
    groups: tuple = field(default_factory=lambda: tuple(None for _ in range(GROUP_COUNT)))
    subgroup_handle: tuple | None = None
    subgroup_type_bytes: tuple | None = None
    uncertain: bool = False
    uncertainty_reasons: tuple = ()

    def _reasons(self, extra):
        if extra in self.uncertainty_reasons:
            return self.uncertainty_reasons
        return self.uncertainty_reasons + (extra,)

    def _with(self, **changes):
        data = {
            'selection': self.selection,
            'groups': self.groups,
            'subgroup_handle': self.subgroup_handle,
            'subgroup_type_bytes': self.subgroup_type_bytes,
            'uncertain': self.uncertain,
            'uncertainty_reasons': self.uncertainty_reasons,
        }
        data.update(changes)
        return PlayerSelectionState(**data)


def apply_action(state: PlayerSelectionState, action: dict) -> PlayerSelectionState:
    action_id = int(action.get('id', -1))
    if action_id == 0x16:
        mode = int(action.get('selectMode', -1))
        handles = _as_handles(action.get('units'))
        if mode == SELECT_ADD:
            selection = state.selection.union(handles)
            if not state.selection:
                return state._with(selection=selection, uncertain=False, uncertainty_reasons=())
            return state._with(selection=selection)
        if mode == SELECT_REMOVE:
            missing = [handle for handle in handles if handle not in state.selection]
            selection = state.selection.difference(handles)
            if missing:
                return state._with(
                    selection=selection,
                    uncertain=True,
                    uncertainty_reasons=state._reasons('deselect_missing_handle'),
                )
            return state._with(selection=selection)
        return state._with(uncertain=True, uncertainty_reasons=state._reasons('unknown_select_mode'))
    if action_id == 0x17:
        group_number = int(action.get('groupNumber', -1))
        handles = frozenset(_as_handles(action.get('units')))
        if group_number < 0 or group_number >= GROUP_COUNT:
            return state._with(uncertain=True, uncertainty_reasons=state._reasons('invalid_group_number'))
        groups = list(state.groups)
        groups[group_number] = handles
        return state._with(groups=tuple(groups))
    if action_id == 0x18:
        group_number = int(action.get('groupNumber', -1))
        if group_number < 0 or group_number >= GROUP_COUNT:
            return state._with(uncertain=True, uncertainty_reasons=state._reasons('invalid_group_number'))
        assigned = state.groups[group_number]
        if assigned is None:
            return state._with(
                selection=frozenset(),
                subgroup_handle=None,
                subgroup_type_bytes=None,
                uncertain=True,
                uncertainty_reasons=state._reasons('unassigned_group_recall'),
            )
        return state._with(
            selection=assigned,
            subgroup_handle=None,
            subgroup_type_bytes=None,
            uncertain=False,
            uncertainty_reasons=(),
        )
    if action_id == 0x19:
        item = action.get('itemId') or ()
        return state._with(
            subgroup_handle=_as_handle(action.get('object')),
            subgroup_type_bytes=tuple(int(part) for part in item) if item else None,
        )
    if action_id == 0x1a:
        return state
    if action_id == 0x1b:
        # Unknown / scenario-related (deepnode 0x1B); w3gjs names SelectUnitAction
        # but only parses flag+NetTag. Fixtures show flags 1 and 2, and 0x16/0x18
        # still perform the documented selection mutation afterward.
        return state
    if action_id in (0x1c, 0x1d, 0x1e, 0x1f):
        return state
    return state


def snapshot_for_order(state: PlayerSelectionState, action: dict) -> dict:
    selected = tuple(sorted(state.selection))
    return {
        'selected_handles': list(selected),
        'subgroup_handle': state.subgroup_handle,
        'subgroup_type_bytes': state.subgroup_type_bytes,
        'uncertain': state.uncertain,
        'uncertainty_reasons': list(state.uncertainty_reasons),
        'order_hex': _order_hex(action.get('orderId')),
        'target': action.get('target'),
        'target_is_unit_position': False,
        'selected_handle_kind': 'network_tag',
    }
