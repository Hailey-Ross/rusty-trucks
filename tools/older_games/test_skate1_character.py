import math
import struct
import tempfile
import unittest
import xml.etree.ElementTree as ElementTree
from pathlib import Path
from types import SimpleNamespace

from PIL import Image

from tools.asset_pipeline.retail_character import ABIN, RX2
from tools.older_games import skate1_character as skater


def fields(**values):
    return '<ud n="FE">' + ''.join(f'<FE.{k} value="{v}"/>' for k, v in values.items()) + '</ud>'


def material(ident, group='', tone='65535', **textures):
    textures = textures or {'diffuse': ident + 'd', 'normal': ident + 'n'}
    return (f'<mat id="0x{ident}" type="cloth">{fields(defaultGroup=group, skintone=tone)}'
            + ''.join(f'<sp id="0x{v}" chn="{k}"/>' for k, v in textures.items()) + '</mat>')


def part(ident, name, *materials, **values):
    lods = ''.join(f'<lod idx="{i}" id="0x{ident}{i}a" arenaid="0x{ident}{i}b"><matinst>'
                   + ''.join(f'<matvar id="0x{m}" n="m"/>' for m in materials) + '</matinst></lod>' for i in (0, 2, 1))
    return f'<mod id="0x{ident}" n="{name}">{fields(**values)}{lods}</mod>'


def catalog(torso_skin='', leg_tones=('3', '1')):
    plain = ('Feet', 'SkateBoard', 'SkateTruck', 'SkateWheel')
    materials = [material('01'), material('02', 'male'), material('03', 'male', '1'),
                 material('04', 'male', diffuse='hd', transparency='hd'), material('05', tone=leg_tones[0]),
                 material('06', tone=leg_tones[1])]
    parts = {slot: part('a', slot.lower(), '01', '02') for slot in plain}
    parts.update(Hair=part('b', 'under_hat', '04', IsInner='1') + part('c', 'hair', '01', '04', IsInner='0'),
                 Rostral=part('d', 'head', '03'), Arm=part('e', 'wrist', '05', '06'),
                 Leg=part('f', 'calf', '06') + part('10', 'thigh', '05', '06'),
                 OuterTorso=part('11', 'other', '01') + part('12', 'top', '02', skinModel1=torso_skin),
                 Pants=part('13', 'shorts', '02', skinModel1='thigh'))
    return ElementTree.fromstring('<compositeasset>' + ''.join(materials)
                                  + ''.join(f'<comp n="{k}">{v}</comp>' for k, v in parts.items())
                                  + '</compositeasset>')


class Catalog(unittest.TestCase):
    def test_takes_the_parts_marked_for_the_male_default(self):
        found = {c['slot']: c for c in skater.default_components(catalog())}
        self.assertEqual(list(found), sorted((*skater.SLOTS, 'Leg')))
        self.assertEqual((found['Feet']['material_id'], found['OuterTorso']['part_name']), ('02', 'top'))
        self.assertEqual((found['Feet']['model_id'], found['Feet']['low_model_id']), ('a0b', 'a2b'))

    def test_hair_is_the_version_without_a_hat_and_keeps_its_own_cutout(self):
        hair = next(c for c in skater.default_components(catalog()) if c['slot'] == 'Hair')
        self.assertEqual((hair['part_name'], hair['alpha_mode'], hair['textures']), ('hair', 'MASK', {'diffuse': 'hd'}))

    def test_bare_skin_follows_the_clothes_and_the_heads_tone(self):
        found = {c['slot']: c for c in skater.default_components(catalog(torso_skin='wrist'))}
        self.assertEqual([(found[s]['part_name'], found[s]['material_id']) for s in ('Arm', 'Leg')],
                         [('wrist', '06'), ('thigh', '06')])

    def test_a_missing_default_or_skin_is_an_error(self):
        root = catalog()
        root.remove(next(c for c in root.findall('comp') if c.get('n') == 'SkateWheel'))
        with self.assertRaisesRegex(ValueError, 'SkateWheel'):
            skater.default_components(root)
        with self.assertRaisesRegex(ValueError, 'thigh'):
            skater.default_components(catalog(leg_tones=('3', '4')))


def model(palette=(2, 0), slots=((0, 1), (1, 0), (0, 0)), faces=(0, 1, 2)):
    """(data, sections, offset of the mesh descriptor) of one triangle."""
    layout = struct.pack('>8xH6x', 3)
    for offset, form, usage in ((0, 0x001A215A, 0), (8, 0x001A2286, 2), (12, 0x001A2286, 1)):
        layout += struct.pack('>2HI4BI', 0, offset, form, 0, usage, 0, 0, 0)
    vertices = b''.join(struct.pack('>4h8B', 16384 * x, 0, 0, -1, *pair, 0, 0, 255, 0, 0, 0)
                        for x, pair in zip((0, 1, -1), slots))
    mesh = bytearray(96)
    struct.pack_into('>3f', mesh, 16, 2., .8, 0.)
    for offset, value in ((0x20, 0), (0x28, 4), (0x2C, 2), (0x38, 6), (0x40, len(palette))):
        struct.pack_into('>I', mesh, offset, value)
    index = lambda count: struct.pack('>7I2I', 2, 0, 0, 0, 0, 0, 0, 16, count)
    parts = [(RX2.TYPE_VTX_DESC, layout + bytes([16] * 3)), (RX2.TYPE_RAW_BUFFER, vertices),
             (RX2.TYPE_VB_DESC, struct.pack('>32xI', len(vertices))),
             (RX2.TYPE_RAW_BUFFER, struct.pack(f'>{len(faces)}H', *faces)), (RX2.TYPE_IB_DESC, index(len(faces))),
             (RX2.TYPE_RAW_BUFFER, struct.pack(f'>{len(palette)}H', *palette)), (RX2.TYPE_IB_DESC, index(len(palette))),
             (skater.MESH_DESCRIPTOR, bytes(mesh))]
    data, sections = b'', []
    for kind, content in parts:
        sections.append({'type_code': kind, 'file_offset': len(data), 'size': len(content)})
        data += content
    return data, sections, sections[-1]['file_offset']


class Mesh(unittest.TestCase):
    def test_reads_vertices_triangles_and_the_bone_palette(self):
        found = skater.mesh(RX2, *model(), 3)
        self.assertEqual(found['positions'], [(0., .8, 0.), (1., .8, 0.), (-1., .8, 0.)])
        self.assertEqual((found['indices'], found['used_bone_indices']), ([0, 1, 2], [2, 0]))
        self.assertEqual(found['skin_indices'][1], (1, 0, 0, 0))
        self.assertEqual(found['skin_weights'][0], (1., 0., 0., 0.))

    def test_refuses_numbers_outside_their_tables(self):
        for case, bones in ((model(), 2), (model(slots=((0, 2), (0, 0), (0, 0))), 3), (model(faces=(0, 1, 3)), 3)):
            with self.assertRaises(ValueError):
                skater.mesh(RX2, *case, bones)
        data, sections, base = model()
        sections[3]['type_code'] = RX2.TYPE_IB_DESC
        with self.assertRaisesRegex(ValueError, 'section 3'):
            skater.mesh(RX2, data, sections, base, 3)


def name_words(text):
    """`text` as the bank stores names: six letters a word."""
    words = []
    for i in range(0, 36, 6):
        value, seed = 0, ABIN._FS_SEED
        for letter in text[i:i + 6]:
            value += (ABIN._FS_CHARSET.index(letter) + 1) * seed
            seed //= 38
        words.append(value)
    return struct.pack('>6I', *words)


def pose_part(translations, size):
    """Rotations of half a turn about Z on every bone, and translations."""
    count = len(translations)
    mask = (1 << count) - 1
    body = b''.join(struct.pack('>I', 1023 << 11 | 2047) + t for t in translations)
    return struct.pack('>8I', 0, 0, mask, 0, mask, 0, 1 << 30 | size << 7 | count - 1 << 1, 32) + body


def bank(size=26):
    parts = [pose_part([struct.pack('>3f', 1, 2, 3), struct.pack('>3h', 8191, 0, -8191)], size),
             pose_part([struct.pack('>3h', 0, 8191, 0)], 10)]
    table = struct.pack('>3I', 2, 12, 12 + len(parts[0]))
    # The data of a block starts at the next 16-byte step after its 0x34-byte header.
    block = struct.pack('>4I', 0, 3, 3, 0) + name_words('RIG_TPOSE') + bytes(8) + table + b''.join(parts)
    block = struct.pack('>I', len(block)) + block[4:]
    other = struct.pack('>4I', 0x40, 3, 3, 0) + name_words('OTHER') + bytes(0x18)
    return bytes(0x30) + other + block + bytes(0x30)


class ReferencePose(unittest.TestCase):
    skeleton = SimpleNamespace(parts=[SimpleNamespace(sqt_offset=0, total_bone_count=2),
                                      SimpleNamespace(sqt_offset=2, total_bone_count=1)])

    def test_the_first_bone_has_floats_and_the_others_fixed_steps(self):
        pose = skater.reference_pose(ABIN, bank(), self.skeleton)
        self.assertEqual([pose[i].trans for i in range(3)], [(1., 2., 3.), (1., 0., -1.), (0., 1., 0.)])
        for bone in pose.values():
            self.assertAlmostEqual(sum(v * v for v in bone.quat), 1.)
            self.assertAlmostEqual(bone.quat[2], 1.)

    def test_a_pose_that_does_not_fit_is_an_error(self):
        with self.assertRaisesRegex(ValueError, 'bytes instead of'):
            skater.reference_pose(ABIN, bank(size=30), self.skeleton)
        with self.assertRaisesRegex(ValueError, 'parts'):
            skater.reference_pose(ABIN, bank(), SimpleNamespace(parts=self.skeleton.parts[:1]))
        with self.assertRaisesRegex(ValueError, 'RIG_TPOSE'):
            skater.reference_pose(ABIN, bytes(0x80), self.skeleton)

    def test_rotations_are_azimuth_elevation_and_half_angle(self):
        self.assertEqual(skater.rotation(0)[3], 1.)
        x, y, z, w = skater.rotation(2047 << 21 | 2047)
        self.assertAlmostEqual(z, -1.)
        self.assertAlmostEqual(math.hypot(x, y, w), 0.)


class Files(unittest.TestCase):
    def decoded(self, channel, slot):
        decoder = SimpleNamespace(decode_texture=lambda _parser, _source, destination:
                                  Image.new('RGBA', (2, 2), (200, 100, 50, 0)).save(destination))
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / 'a.png'
            skater.decode_texture(decoder, None, None, path, channel, slot)
            with Image.open(path) as image:
                return image.getpixel((0, 0))

    def test_normals_move_x_to_alpha_and_only_hair_keeps_its_holes(self):
        self.assertEqual(self.decoded('normal', 'Feet'), (200, 100, 50, 200))
        self.assertEqual(self.decoded('diffuse', 'Feet'), (200, 100, 50, 255))
        self.assertEqual(self.decoded('diffuse', 'Hair'), (200, 100, 50, 0))

    def test_lighting_has_the_shape_the_engine_reads(self):
        data = skater.lighting({'Hair': 'model_hair'})
        self.assertEqual(data['materials'], {'Retail_Hair': {'shader': 'model_hair', 'params': []}})
        self.assertEqual([len(row) for row in data['default_sh']], [3] * 9)


if __name__ == '__main__':
    unittest.main()
