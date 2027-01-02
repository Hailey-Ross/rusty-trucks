"""The road network of the first Skate and Skate 2: private/living_world/roads.bin, which people and traffic read.

Both games store the road objects Skate 3 does (0x00EB0013), so living_world_roads.py decodes and writes them. Ids, lanes,
speed limits and junctions are the disc's own.
"""
import struct
from pathlib import Path

from tools.asset_pipeline import living_world, living_world_roads
from tools.asset_pipeline.setup_state import atomic_json

ERRORS = (ValueError, KeyError, IndexError, struct.error)


def tidy(blob):
    """An object without roads (a lone junction) keeps stale memory for the offsets of its empty tables."""
    counts, offsets = struct.unpack_from('>3I', blob, 0x20), struct.unpack_from('>3I', blob, 0x2C)
    return blob[:0x2C] + struct.pack('>3I', *(at if count else 0 for count, at in zip(counts, offsets))) + blob[0x38:]


def network(assets):
    """The merged graph of the road objects in `assets` (the data of a world's simulation stream)."""
    return living_world_roads.build([tidy(blob) for data in assets for blob in living_world.arena_objects(data, living_world.ROADDATA)])


def write(assets, private, map_name, report):
    """Returns the graph, or None without one: then the city has no traffic and its people do not know the roads."""
    try:
        graph = network(assets)
        if not graph['segments']:
            raise ValueError('the disc lists none')
        packed = living_world_roads.write_graph({map_name: graph})
    except ERRORS as error:
        report(f'The roads are left out: {error}')
        return None
    for problem in graph['problems'][:5]:
        report(f'Roads: {problem}')
    output = Path(private) / 'living_world'
    output.mkdir(parents=True, exist_ok=True)
    (output / 'roads.bin').write_bytes(packed)
    atomic_json(output / 'roads.json', {'version': living_world.ROADS_VERSION, 'graph': 'roads.bin', 'districts': {
        map_name: {'segments': len(graph['segments']), 'junctions': len(graph['junctions']), 'problems': graph['problems']}}})
    return graph
