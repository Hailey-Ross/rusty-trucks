import struct
import unittest

from vendor.skate3_ui.language import character_table, decode_text, language_by_label


def histogram(entries: dict[int, int], count: int = 271) -> bytes:
    codes = [entries.get(i, 0) for i in range(count)]
    return struct.pack('<III', 0x39001, 4 + count * 2, count) + struct.pack(f'<{count}H', *codes)


class LanguageCharsetTests(unittest.TestCase):
    # The disc's English table: 0x81 = U+2019, 0xF7 = U+0164, 0x100 = U+0165, 0x10E = U+20AC.
    table = character_table(histogram({0x80: 0x0002, 0x81: 0x2019, 0x83: 0x201D, 0x84: 0x201C, 0xE9: 0x00E9,
                                       0xF7: 0x0164, 0x100: 0x0165, 0x10E: 0x20AC}))

    def test_a_byte_maps_through_the_table(self):
        self.assertEqual(decode_text(b"don\x81t", self.table), "don’t")
        self.assertEqual(decode_text(b"\x84Hi\x83 caf\xe9", self.table), "“Hi” café")

    def test_0x80_escapes_into_the_upper_entries(self):
        self.assertEqual(decode_text(b"Tt\xf7\x80\x80", self.table), "TtŤť")
        self.assertEqual(decode_text(b"\x80\x8e", self.table), "€")

    def test_no_table_or_no_entry_keeps_latin1(self):
        self.assertEqual(decode_text(b"caf\xe9\x81", None), "café\u0081")
        self.assertEqual(decode_text(b"\xa1", self.table), "¡")
        self.assertEqual(decode_text(b"plain ASCII", self.table), "plain ASCII")

    def test_a_bad_header_is_refused(self):
        with self.assertRaises(Exception):
            character_table(b"\0" * 20)


def table(records: list[tuple[int, bytes]], pool_extra: bytes = b'') -> bytes:
    """A language table: 28-byte header (count at +8, pool at +16), {hash, offset} records, then the pool (8 bytes of
    its own header, then the strings; offsets count from there)."""
    strings = pool_extra
    entries = []
    for key, text in records:
        entries.append((key, len(strings)))
        strings += text + b'\0'
    pool = 28 + len(entries) * 8
    header = struct.pack('<IIIIIII', 0, 0, len(entries), 0, pool, 0, 0)
    return header + b''.join(struct.pack('<II', k, o) for k, o in entries) + b'\0' * 8 + strings


class LanguageRecordTests(unittest.TestCase):
    def test_labels_and_values_pair_by_hash_even_with_extra_separators_in_the_pool(self):
        labels = table([(7, b'ID_YES'), (9, b'ID_NO'), (11, b'')])
        values = table([(9, b'Non'), (7, b'Oui'), (11, b'x')], pool_extra=b'\0\0junk\0')
        self.assertEqual(language_by_label(labels, values), {'ID_YES': 'Oui', 'ID_NO': 'Non'})

    def test_values_go_through_the_character_table(self):
        labels = table([(1, b'ID_A')])
        values = table([(1, b'caf\xe9 \x81')])
        hist = histogram({0x81: 0x2019, 0xE9: 0x00E9})
        self.assertEqual(language_by_label(labels, values, hist), {'ID_A': 'caf\u00e9 \u2019'})


if __name__ == '__main__':
    unittest.main()
