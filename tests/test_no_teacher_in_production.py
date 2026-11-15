"""No production path may reach the hand-written teacher.

`ordr/heuristic_teacher.py` is frozen evidence, not a component. The environment-engineering contract
forbids a hand-written strategy in action selection, learning data, reward, evaluation or baseline
performance, and a teacher is exactly that: a function that picks actions from a human-authored plan.
Behavioural cloning in `ordr/bc.py` and the teacher comparison arm in `ordr/capability_diagnosis.py`
were removed for this reason; this test makes a silent re-introduction fail.

The scan covers `ordr/` and `scripts/` (production) and deliberately excludes:
  - `ordr/heuristic_teacher.py` itself, which must stay on disk byte-identical;
  - `tests/`, where exercising the frozen module to prove what it does is legitimate;
  - `scratch/`, which is disposable diagnostics and never an entry point.
Imports are found with `ast` so an aliased or conditional import still trips; string mentions are also
checked, because a manifest that merely names the teacher would re-bless it as a data source.
"""
import ast
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BANNED_NAMES = ('heuristic_teacher', 'choose_teacher_action', 'play_teacher', 'next_plan_recipe_ability')
SCAN_DIRS = ('ordr', 'scripts')
EXEMPT_FILES = ('ordr/heuristic_teacher.py',)
EXEMPT_CALLERS = ('bc.py',)


def _iter_sources():
    for d in SCAN_DIRS:
        for path in sorted((ROOT / d).rglob('*.py')):
            rel = path.relative_to(ROOT).as_posix()
            if rel in EXEMPT_FILES or path.name in EXEMPT_CALLERS:
                continue
            yield rel, path


def _imported_modules(tree):
    names = set()
    for node in ast.walk(tree):
        if isinstance(node, ast.Import):
            for alias in node.names:
                names.add(alias.name)
        elif isinstance(node, ast.ImportFrom):
            if node.module:
                names.add(node.module)
            for alias in node.names:
                names.add(alias.name)
    return names


class NoTeacherInProduction(unittest.TestCase):
    def test_no_production_module_imports_the_teacher(self):
        offenders = []
        for rel, path in _iter_sources():
            tree = ast.parse(path.read_text(encoding='utf-8-sig'), filename=rel)
            for module in _imported_modules(tree):
                tail = module.rsplit('.', 1)[-1]
                if tail in BANNED_NAMES or 'heuristic_teacher' in module:
                    offenders.append(f'{rel}: imports {module}')
        self.assertEqual(offenders, [], 'teacher re-imported into production: ' + '; '.join(offenders))

    def test_no_production_module_names_the_teacher_in_code(self):
        """Comments may describe the frozen teacher; executable text may not name it."""
        offenders = []
        for rel, path in _iter_sources():
            tree = ast.parse(path.read_text(encoding='utf-8-sig'), filename=rel)
            for node in ast.walk(tree):
                if isinstance(node, ast.Constant) and isinstance(node.value, str):
                    for name in BANNED_NAMES:
                        if name in node.value:
                            offenders.append(f'{rel}:{node.lineno}: string literal names {name}')
                elif isinstance(node, ast.Attribute) and node.attr in BANNED_NAMES:
                    offenders.append(f'{rel}:{node.lineno}: attribute access {node.attr}')
                elif isinstance(node, ast.Name) and node.id in BANNED_NAMES:
                    offenders.append(f'{rel}:{node.lineno}: name {node.id}')
        self.assertEqual(offenders, [], 'teacher used as code in production: ' + '; '.join(offenders))

    def test_the_frozen_teacher_still_exists(self):
        self.assertTrue((ROOT / 'ordr' / 'heuristic_teacher.py').is_file(),
                        'the frozen teacher must stay on disk as evidence of what is banned')

    def test_removed_modules_do_not_come_back(self):
        self.assertFalse((ROOT / 'ordr' / 'capability_diagnosis.py').exists(),
                         'capability_diagnosis ran a teacher comparison arm; do not restore it')
        src = (ROOT / 'ordr' / 'bc.py').read_text(encoding='utf8')
        self.assertNotIn('def record_teacher_episode', src)
        self.assertNotIn('train_bc', src)

    def test_learning_entries_have_no_teacher_baseline(self):
        src = (ROOT / 'ordr' / 'learn_smoke.py').read_text(encoding='utf8')
        self.assertNotIn('legacy_heuristic', src)
        self.assertNotIn('play_current_heuristic', src)


if __name__ == '__main__':
    unittest.main()
