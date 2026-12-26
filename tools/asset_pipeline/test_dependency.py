import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
from tools.asset_pipeline import install as core


class ToolDependency(unittest.TestCase):
    def test_non_windows_uses_path_tool_without_downloading(self):
        with tempfile.TemporaryDirectory() as temp:
            # Windows' PATH search needs an extension (PATHEXT); the test runs on every OS.
            tool=Path(temp)/('extract-xiso.exe' if os.name=='nt' else 'extract-xiso'); tool.write_text('#!/bin/sh\n'); tool.chmod(0o755)
            with patch.dict(os.environ,{'PATH':temp}),\
                 patch.object(core,'download',side_effect=AssertionError('downloaded')):
                found=core.dependency(Path(temp)/'cache','extract-xiso',core.XISO_URL,core.XISO_SHA,lambda _:None,windows=False)
            self.assertEqual(found.resolve(),tool.resolve())

    def test_non_windows_missing_tool_names_the_tool(self):
        with tempfile.TemporaryDirectory() as temp:
            with patch.dict(os.environ,{'PATH':temp}),patch.dict(core.PLATFORM_TOOLS,clear=True),\
                 patch.object(core,'download',side_effect=AssertionError('downloaded')):
                with self.assertRaisesRegex(RuntimeError,'extract-xiso is not on PATH'):
                    core.dependency(Path(temp)/'cache','extract-xiso',core.XISO_URL,core.XISO_SHA,lambda _:None,windows=False)

    def test_windows_uses_pinned_download_even_when_path_has_tool(self):
        with tempfile.TemporaryDirectory() as temp:
            cache=Path(temp)/'cache'
            def unpack(_archive,folder):
                (folder/'bin').mkdir(parents=True); (folder/'bin/extract-xiso.exe').write_bytes(b'')
            with patch.object(core.shutil,'which',return_value='/usr/bin/extract-xiso'),\
                 patch.object(core,'download',return_value=Path(temp)/'tool.zip') as download,\
                 patch.object(core,'unpack_zip',side_effect=unpack):
                found=core.dependency(cache,'extract-xiso',core.XISO_URL,core.XISO_SHA,lambda _:None,windows=True)
            download.assert_called_once()
            self.assertEqual(found,cache/'extract-xiso/bin/extract-xiso.exe')

    def test_bundled_archive_is_used_without_downloading(self):
        import hashlib
        with tempfile.TemporaryDirectory() as temp:
            bundled=Path(temp)/'bundled-tools'; bundled.mkdir()
            data=b'pinned tool archive'; sha=hashlib.sha256(data).hexdigest()
            (bundled/'tool.zip').write_bytes(data)
            with patch.object(core.urllib.request,'urlopen',side_effect=AssertionError('downloaded')):
                archive=core.download('https://example.invalid/tool.zip',sha,Path(temp)/'cache',lambda _:None,bundled=bundled)
            self.assertEqual(archive.read_bytes(),data)

    def test_bundled_archive_with_a_wrong_digest_is_ignored(self):
        with tempfile.TemporaryDirectory() as temp:
            bundled=Path(temp)/'bundled-tools'; bundled.mkdir(); (bundled/'tool.zip').write_bytes(b'other')
            with patch.object(core.urllib.request,'urlopen',side_effect=RuntimeError('would download')):
                with self.assertRaisesRegex(RuntimeError,'would download'):
                    core.download('https://example.invalid/tool.zip','0'*64,Path(temp)/'cache',lambda _:None,bundled=bundled)


if __name__=='__main__':unittest.main()
