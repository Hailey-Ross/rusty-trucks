import contextlib
import io
import json
import tempfile
import unittest
from pathlib import Path

from PIL import Image

import modkit


class ModKit(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.dir = Path(folder.name)

    def test_grid_fits_every_frame_inside_the_limits(self):
        for count, size in ((1, (100, 100)), (110, (1024, 254)), (7, (5000, 40)), (4096, (64, 64)), (128, (254, 1024))):
            columns, rows, cell = modkit.grid(count, size, 4096)
            self.assertGreaterEqual(columns * rows, count)
            self.assertLessEqual(max(columns, rows), 64)
            self.assertLessEqual(max(columns * cell[0], rows * cell[1]), 4096)

    def test_gif_becomes_a_sheet_in_order(self):
        colors = [(250, 0, 0), (0, 250, 0), (0, 0, 250), (250, 250, 0), (0, 250, 250)]
        frames = [Image.new("RGB", (40, 20), c) for c in colors]
        gif = self.dir / "a.gif"
        frames[0].save(gif, save_all=True, append_images=frames[1:], duration=50, loop=0)
        out = self.dir / "a_sheet.png"
        size, lua = modkit.make_sheet(gif, out)
        columns, rows, cell = modkit.grid(5, (40, 20), 4096)
        self.assertEqual(size, (columns * cell[0], rows * cell[1]))
        self.assertIn(f"columns = {columns}, rows = {rows}, frames = 5, fps = 20 ", lua)
        with Image.open(out) as sheet:
            for i, color in enumerate(colors):
                pixel = sheet.getpixel((i % columns * cell[0] + 5, i // columns * cell[1] + 5))
                self.assertTrue(all(abs(a - b) < 12 for a, b in zip(pixel, color)), (i, pixel))

    def test_long_animation_is_thinned_and_keeps_its_length(self):
        frames = [Image.new("RGB", (8, 8), (i * 12, 0, 0)) for i in range(20)]
        gif = self.dir / "b.gif"
        frames[0].save(gif, save_all=True, append_images=frames[1:], duration=100, loop=0)
        _, lua = modkit.make_sheet(gif, self.dir / "b.png", limit=10)
        self.assertIn("frames = 10, fps = 5 ", lua)

    def test_deck_art_points_the_nose_the_right_way(self):
        art = Image.new("RGB", (100, 400), (0, 0, 200))
        art.paste((200, 0, 0), (0, 0, 100, 60))
        art.save(self.dir / "art.png")
        for area, nose in (("graphic", 0.03), ("grip", 0.97)):
            out = self.dir / f"{area}.png"
            modkit.make_deck(self.dir / "art.png", out, area)
            with Image.open(out) as deck:
                self.assertGreater(deck.width, deck.height * 3.9)
                self.assertGreater(deck.getpixel((int(deck.width * nose), deck.height // 2))[0], 150)
                self.assertGreater(deck.getpixel((int(deck.width * (1 - nose)), deck.height // 2))[2], 150)

    def test_picture_on_the_deck_leaves_the_rest_clear(self):
        deck = modkit.on_deck(Image.new("RGBA", (50, 50), (9, 9, 9, 255)), "graphic", 0.5, 0.0, 1000)
        self.assertEqual(deck.getpixel((5, deck.height // 2))[3], 255)
        self.assertEqual(deck.getpixel((900, deck.height // 2))[3], 0)

    def test_starter_mod(self):
        folder = self.dir / "My Mod"
        modkit.make_mod(folder)
        manifest = json.loads((folder / "mod.json").read_text(encoding="utf-8"))
        self.assertEqual((manifest["id"], manifest["api"], manifest["entry"]), ("mymods.mymod", 2, "main.lua"))
        self.assertIn("on_load", (folder / "main.lua").read_text(encoding="utf-8"))
        with self.assertRaises(modkit.KitError):
            modkit.make_mod(folder)

    def test_mistakes_are_one_plain_line(self):
        for argv in (["sheet", str(self.dir / "none.gif")], ["sheet", str(self.dir)], ["sheet", "x.gif", "--size", "3"], ["new", str(self.dir / "123")]):
            err = io.StringIO()
            with contextlib.redirect_stderr(err):
                self.assertEqual(modkit.main(argv), 1)
            self.assertEqual(err.getvalue().count("\n"), 1)


if __name__ == "__main__":
    unittest.main()
