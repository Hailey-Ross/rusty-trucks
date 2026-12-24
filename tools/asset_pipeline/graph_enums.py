"""Extract the enum tables the challenge state graphs read (assets/private/challenge_graphs/enums.json).

The game executable unpacks the owned default.xex and decodes the Lua library registrations by content
(skate_data::graph_enums, `skate3rust --extract-graph-enums`; research b1116, doc 42 "Challenge state graphs as
data"): library -> enum -> entry -> number, as retail's scripts see them. No game content is embedded in this tool.
"""
import json
from pathlib import Path

NAME = 'enums.json'
FORMAT = 'skate3rust.challenge-graph-enums'


def convert(game_exe, xex, folder, log=None):
    """Writes <folder>/enums.json from the owned default.xex; returns the number of enum tables."""
    import subprocess
    from .install import spawn
    output = Path(folder) / NAME
    output.parent.mkdir(parents=True, exist_ok=True)
    with spawn([str(game_exe), '--extract-graph-enums', str(xex), str(output)],
               stdout=subprocess.PIPE, stderr=subprocess.STDOUT) as process:
        text = process.stdout.read()  # spawn() opens text-mode pipes
        code = process.wait()
    if log is not None:
        log.write(text)
        log.flush()
    if code or 'GRAPH_ENUMS_READY' not in text:
        output.unlink(missing_ok=True)
        raise RuntimeError('Graph enum extraction failed: ' + (text.strip().splitlines() or ['no output'])[-1])
    data = json.loads(output.read_text(encoding='utf-8'))
    tables = sum(len(enums) for enums in (data.get('libraries') or {}).values())
    if data.get('format') != FORMAT or data.get('version') != 1 or not tables:
        output.unlink(missing_ok=True)
        raise ValueError('Graph enum tables are incomplete')
    return tables
