import ast
import collections
import unittest
from pathlib import Path


def defined_twice(source):
    """Top-level names a module assigns or defines more than once."""
    names = collections.Counter()
    for node in ast.parse(source).body:
        if isinstance(node, (ast.FunctionDef, ast.ClassDef)):
            names[node.name] += 1
        elif isinstance(node, ast.Assign):
            stored = (n for target in node.targets for n in ast.walk(target))
            names.update(n.id for n in stored if isinstance(n, ast.Name) and isinstance(n.ctx, ast.Store))
    return sorted(name for name, count in names.items() if count > 1)


class ModuleNames(unittest.TestCase):
    def test_a_second_definition_is_found(self):
        self.assertEqual(defined_twice('A, B = 1, 2\nC = 3\nB = 4\ndef C(): pass\n'), ['B', 'C'])

    def test_no_converter_defines_a_name_twice(self):
        found = {path.name: defined_twice(path.read_text(encoding='utf-8')) for path in Path(__file__).parent.glob('*.py')}
        self.assertEqual({name: twice for name, twice in found.items() if twice}, {})


if __name__ == '__main__':
    unittest.main()
