"""Invariant checks for replay train-candidate datasets.

Datasets are split by complete replay. Eligibility that depends on unseen
world state must be the string UNKNOWN. Gold, HP, rewards, and Ct/lA are
not fabricated.
"""
from __future__ import annotations

FORBIDDEN_FABRICATED = frozenset({'gold', 'hp', 'hp_current', 'rewards', 'ct', 'lA', 'Ct', 'LA'})
KNOWN_ARCHIVE_SHA256 = 'd79290d342f941b486052762f32180fdca17c9e38562e51767859f0301581976'
KNOWN_REPLAY_SHA256 = {
    'LastReplay': '3846eee526d16a3930b3d103dc86ea1914d01e6dd07009f308d67f6e4533103f',
    '1104_fujitora': 'bea491c3833bfcb7ec7f54659e581439ab12e50bcf324f126f49ae0639d517be',
    '1102_usopp': '927cb781f3d51585e4c3663048e5a4f437a586c40564d1a556e71a6f9d0e11e4',
}


def check_invariants(record: dict) -> dict:
    errors = []
    label = record.get('label')
    expected = KNOWN_REPLAY_SHA256.get(label)
    if expected and record.get('sha256') != expected:
        errors.append('sha256_mismatch')
    if record.get('split_unit') != 'complete_replay':
        errors.append('split_unit_not_complete_replay')
    if 'clock_discrepancy_ms' not in record or 'header_replay_length_ms' not in record:
        errors.append('missing_clock_fields')
    actions = record.get('actions') or []
    confident = 0
    uncertain = 0
    for index, action in enumerate(actions):
        if action.get('target_is_unit_position'):
            errors.append(f'row_{index}_target_treated_as_position')
        if action.get('selected_handle_kind') != 'network_tag':
            errors.append(f'row_{index}_handle_kind')
        for handle in action.get('selected_handles') or []:
            if not (isinstance(handle, (list, tuple)) and len(handle) == 2):
                errors.append(f'row_{index}_handle_not_network_tag')
                break
        for key in FORBIDDEN_FABRICATED:
            if key in action and action[key] not in (None, 'UNKNOWN'):
                errors.append(f'row_{index}_fabricated_{key}')
        eligibility = action.get('eligibility') or {}
        for name, value in eligibility.items():
            if value != 'UNKNOWN':
                errors.append(f'row_{index}_eligibility_{name}_not_unknown')
        if action.get('uncertain'):
            uncertain += 1
        else:
            confident += 1
    counts = record.get('confidence_counts') or {}
    if counts.get('confident') != confident or counts.get('uncertain') != uncertain:
        errors.append('confidence_counts_mismatch')
    if confident + uncertain != len(actions):
        errors.append('confidence_sum')
    return {
        'ok': not errors,
        'errors': errors,
        'confident': confident,
        'uncertain': uncertain,
        'n_actions': len(actions),
    }
