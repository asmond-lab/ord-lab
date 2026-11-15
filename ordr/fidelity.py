"""Explicit uncertainty tracks, not verified WC3 engine semantics or performance bounds."""
from dataclasses import dataclass
from hashlib import sha256
from pathlib import Path

STORY_TRACKS = ('off', 'cited-route', 'optimistic-zero-travel')
ARMOR_TRACKS = ('on', 'optimistic-e9', 'legacy-all-procs')
# Hidden quests: whole-army-absent-for-one-round is NOT cited by the map; off excludes them.
HIDDEN_TRACKS = ('off', 'legacy-full-army-absence', 'cited-air')
# Trait combat effects: 'verified' applies only script-verified parts; tooltip numbers are experimental.
TRAIT_EFFECT_TRACKS = ('verified', 'tooltip-experimental')
# e0IX random wisps: legacy env opens them at income ('auto-open'); 'held' keeps them for player actions (open_wisp, A0VD).
WISP_TRACKS = ('auto-open', 'held')

@dataclass(frozen=True)
class FidelityConfig:
    story_track: str = 'off'
    armor_track: str = 'on'
    hidden_track: str = 'off'
    trait_effect_track: str = 'verified'
    wisp_track: str = 'auto-open'

    def __post_init__(self):
        if self.story_track not in STORY_TRACKS:
            raise ValueError(f'unknown story track {self.story_track!r}')
        if self.armor_track not in ARMOR_TRACKS:
            raise ValueError(f'unknown armor track {self.armor_track!r}')
        if self.hidden_track not in HIDDEN_TRACKS:
            raise ValueError(f'unknown hidden track {self.hidden_track!r}')
        if self.trait_effect_track not in TRAIT_EFFECT_TRACKS:
            raise ValueError(f'unknown trait effect track {self.trait_effect_track!r}')
        if self.wisp_track not in WISP_TRACKS:
            raise ValueError(f'unknown wisp track {self.wisp_track!r}')

    def provenance(self):
        from ordr.skills_extract import unsupported_count
        from ordr.skills import skills, proc_type_census
        return {
            'story_track': self.story_track,
            'armor_track': self.armor_track,
            'hidden_track': self.hidden_track,
            'trait_effect_track': self.trait_effect_track,
            'trait_effect_status': ('verified = only script-verified parts applied (A0RN: proc chance only); '
                'rank-1 proc radius/damage model errors remain (h05C 850 vs 650, IHo 850000x(1..1.5) missing)'),
            'wisp_track': self.wisp_track,
            'hidden_status': ('conservative exclusion: hidden quests masked, no damage/reward/state change; '
                'participants, air restriction, duration and return are unverified'
                if self.hidden_track == 'off' else
                'legacy experimental: whole-army DPS x round time, then a full round with an empty lane; '
                'army absence and air-only eligibility are NOT map-cited'),
            'story_status': ('conservative exclusion: no story combat or rewards; route/pathing/duty unverified'
                if self.story_track == 'off' else
                'cited-route: story damage starts only after lane->entry plus pad->Oc straight-line walk '
                'at the slowest unit umvs; return leg unknown and not charged'
                if self.story_track == 'cited-route' else
                'optimistic: zero travel, full army attacks stories on idle lane ticks; NOT justified travel model'),
            'damage_status': ('proc mitigation is source-verified: the map forwards its own DAMAGE_TYPE_* to '
                'UnitDamageTarget/UnitDamagePointLoc (war3map-recovered.j:4479-4483, :5325-5329) and WC3 reduces only '
                'physical damage by armor, so UNIVERSAL/MAGIC procs bypass armor; auto attacks (line hit) keep the '
                'armor model. unverified remainder: procs whose call site is not decoded keep the conservative armor '
                'reduction and are counted in proc_damage_type_census'),
            'armor_track_status': ('on = faithful default: armor only on physical procs; legacy-all-procs = pre-fix model '
                'that armor-scaled every proc (kept to reproduce archived numbers); optimistic-e9 = historical candidate-tag bypass'),
            'proc_damage_type_census': proc_type_census(),
            'unsupported_skill_units': unsupported_count(),
            'supported_combat_skill_units': len(skills()),
            'coverage_status': 'partial skill model: excluded skill damage unknown, NOT true zero; no rigorous performance bound',
            'planner_status': 'unchanged raw expected-proc score; armor/story tracks affect combat only, no policy tuning',
        }


def add_fidelity_arguments(parser):
    parser.add_argument('--story-track', required=True, choices=STORY_TRACKS,
                        help='off=conservative no story combat/rewards; optimistic-zero-travel=unverified idle-lane story duty')
    parser.add_argument('--armor-track', required=True, choices=ARMOR_TRACKS,
                        help='on=faithful (armor scales physical DAMAGE_TYPE_NORMAL procs only); legacy-all-procs=pre-fix all-proc armor model; optimistic-e9=historical candidate-tag bypass')
    parser.add_argument('--hidden-track', default='off', choices=HIDDEN_TRACKS,
                        help='off=hidden quests excluded (default); legacy-full-army-absence=uncited historical model')


def config_from_args(args):
    return FidelityConfig(args.story_track, args.armor_track, getattr(args, 'hidden_track', 'off'))


def source_identity():
    """Content hashes identify actual simulator/config/entry-point source, not stale v15 label."""
    root = Path(__file__).resolve().parents[1]
    paths = sorted((root / 'ordr').glob('*.py')) + sorted((root / 'scripts').glob('eval_*.py'))
    paths.append(root / 'waves/ordr-2331-rules/unpack/war3map-recovered.j')
    return {p.relative_to(root).as_posix(): sha256(p.read_bytes()).hexdigest() for p in paths}
