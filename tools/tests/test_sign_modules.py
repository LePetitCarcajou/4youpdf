"""Tests of tools/sign_modules.py that do not need minisign."""

import argparse
import contextlib
import io
import subprocess
import sys
import tempfile
import unittest
import unittest.mock
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))

import sign_modules  # noqa: E402


class SignModulesTest(unittest.TestCase):
    def test_the_message_is_the_one_the_host_rebuilds(self):
        # The same bytes as `the_signed_message_frames_both_files` in
        # crates/fyp-host/src/signature.rs.
        self.assertEqual(
            sign_modules.signed_message(b"abc", b"\0asm"),
            b"4youpdf-module-v1\n\x03\0\0\0\0\0\0\0abc\x04\0\0\0\0\0\0\0\0asm",
        )

    def test_a_secret_key_in_the_repository_is_refused(self):
        with tempfile.TemporaryDirectory(dir=ROOT / "tools" / "tests") as inside:
            key = Path(inside) / "some.key"
            key.write_text("not a key")
            done = subprocess.run(
                [sys.executable, str(ROOT / "tools/sign_modules.py"), "--secret-key", str(key)],
                capture_output=True,
                text=True,
            )
        self.assertNotEqual(done.returncode, 0)
        self.assertIn("in the repository", done.stderr)

    def test_only_the_throwaway_key_is_accepted_in_the_repository(self):
        keys = ROOT / "tests/fixtures/signed-modules"
        self.assertFalse(sign_modules.belongs_elsewhere(keys / "throwaway-test-key.key"))
        self.assertTrue(sign_modules.belongs_elsewhere(keys / "4youpdf.key"))
        self.assertFalse(sign_modules.belongs_elsewhere(Path(tempfile.gettempdir()) / "a.key"))

    def attempt(self, scratch, minisign, manifest='id = "org.example.x"\nversion = "1.0.0"\n'):
        """Signs a module of `scratch` that has a signature already, with a
        stand-in for minisign; returns the exit message and what is left."""
        folder = Path(scratch)
        (folder / "manifest.toml").write_text(manifest, encoding="utf-8")
        (folder / "module.wasm").write_bytes(b"\0asm")
        (folder / "module.minisig").write_text("previous")
        options = argparse.Namespace(minisign="minisign", secret_key="k", public_key="p")
        with unittest.mock.patch.object(sign_modules, "run_minisign", minisign):
            with contextlib.redirect_stdout(io.StringIO()):
                with self.assertRaises(SystemExit) as stopped:
                    sign_modules.sign(folder, options)
        return str(stopped.exception), (folder / "module.minisig").read_text()

    def test_a_failed_verification_keeps_the_previous_signature(self):
        def minisign(command):
            if "-V" in command:
                sys.exit("not the right key")
            Path(command[command.index("-x") + 1]).write_text("new")

        with tempfile.TemporaryDirectory() as scratch:
            message, left = self.attempt(scratch, minisign)
        self.assertEqual((message, left), ("not the right key", "previous"))

    def test_a_silent_minisign_is_not_a_success(self):
        with tempfile.TemporaryDirectory() as scratch:
            message, left = self.attempt(scratch, lambda command: None)
        self.assertEqual((message, left), ("minisign wrote no signature", "previous"))

    def test_a_manifest_that_names_nothing_is_refused_plainly(self):
        for manifest in ['id = "a"\n', "not toml", 'id = "a\\nb"\nversion = "1"\n']:
            with tempfile.TemporaryDirectory() as scratch:
                message, _ = self.attempt(scratch, lambda command: None, manifest)
            self.assertIn("manifest.toml", message)


if __name__ == "__main__":
    unittest.main()
