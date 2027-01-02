"""The first Skate's state graph XML compiled to the binary `.stategraph` format of Skate 2 and Skate 3
(crates/skate-data/src/state_graph.rs). Skate 2 ships both forms, which is what the rules below were checked against."""
import re
import struct
from pathlib import Path

from tools.owned_game.binary import FormatError

ROOT = 'data/state/'
GRAPHS = ('ActionGraph_OnBoard', 'MotionGraph_OnBoard', 'MotionGraph_OffBoard')
TOKEN = re.compile(r'<(/?)([A-Za-z_]\w*)((?:[^<>"]|"[^"]*")*?)(/?)>')
ATTRIBUTE = re.compile(r'\s*([^\s="<>]+)\s*=\s*"([^"]*)"')
NUMBER = re.compile(r'(-?(?:\d+\.?\d*|\.\d+))f?')  # the game also writes 2.0f and 10.f


def _attributes(text, where):
    """Name and text pairs in file order. A repeated name is accepted only with the same text."""
    values, at = {}, 0
    while text[at:].strip():
        match = ATTRIBUTE.match(text, at)
        if not match:
            raise FormatError(f'{where}: cannot read attributes {text[at:].strip()[:60]!r}')
        name, value = match.groups()
        if values.setdefault(name, value) != value:
            raise FormatError(f'{where}: attribute {name} has two values')
        at = match.end()
    return list(values.items())


def parse(text, where='graph'):
    """The elements of an XML fragment as [tag, attributes, children]. An operation that is never closed ends at
    its parent's closing tag (wipeout.xml has one); any other mismatch is an error."""
    top, at = ['', [], []], 0
    stack = [top]
    for match in TOKEN.finditer(text):
        if text[at:match.start()].strip():
            raise FormatError(f'{where}: unexpected text {text[at:match.start()].strip()[:60]!r}')
        at = match.end()
        closing, tag, attributes, single = match.groups()
        if closing:
            if stack[-1][0] != tag and stack[-1][0] in ('behaviour', 'condition', 'hook') and not stack[-1][2]:
                stack.pop()
            if len(stack) < 2 or stack[-1][0] != tag:
                raise FormatError(f'{where}: </{tag}> closes <{stack[-1][0]}>')
            stack.pop()
            continue
        element = [tag, _attributes(attributes, where), []]
        stack[-1][2].append(element)
        if not single:
            stack.append(element)
    if text[at:].strip() or len(stack) != 1:
        raise FormatError(f'{where}: unfinished XML')
    return top[2]


def expand(read, name, values=None):
    """The elements of file `name` with its includes in place. `read(name)` returns a file's text. `$NAME$` is
    replaced in the raw text, because it also stands for attribute names."""
    def fill(match):
        if match[1] not in values:
            raise FormatError(f'{name}: no value for ${match[1]}$')
        return values[match[1]]

    values = values or {}
    text = re.sub(r'<!--.*?-->', '', read(name), flags=re.S)
    return _include(read, parse(re.sub(r'\$(\w+)\$', fill, text), name))


def _include(read, elements):
    result = []
    for tag, attributes, children in elements:
        if tag == 'include':
            values = dict(attributes)
            result += expand(read, values.pop('filename'), values)
        else:
            result.append([tag, attributes, _include(read, children)])
    return result


def encode(element):
    tag, attributes, children = element
    parts = [tag.encode() + b'\0', struct.pack('>I', len(attributes))]
    for name, text in attributes:
        match = NUMBER.fullmatch(text)
        number = float(match[1]) if match else 0.0
        parts.append(name.encode() + b'\0' + text.encode() + b'\0' + struct.pack('>fB', number, text == 'true'))
    return b''.join(parts) + struct.pack('>I', len(children)) + b''.join(map(encode, children))


def compile_graph(read, name):
    roots = expand(read, name)
    if len(roots) != 1 or roots[0][0] != 'state':
        raise FormatError(f'{name}: a graph needs one root state')
    return encode(roots[0])


def reader(archive, root=ROOT):
    entries = {entry.path.lower(): entry for entry in archive.entries}

    def read(name):
        entry = entries.get((root + name.replace('\\', '/')).lower())
        if entry is None:
            raise FormatError(f'{archive.path}: {root}{name} is missing')
        return archive.read(entry).decode('utf-8-sig')
    return read


def convert(archive, destination):
    """Writes the three graphs of `data/big/miscload.big` into `destination` and returns their paths."""
    read, destination = reader(archive), Path(destination)
    graphs = {destination / f'{name}.stategraph': compile_graph(read, f'{name}.xml') for name in GRAPHS}
    destination.mkdir(parents=True, exist_ok=True)
    for path, data in graphs.items():
        path.write_bytes(data)
    return list(graphs)
