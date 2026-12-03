"""Tests of tools/bilan_vocal.py that need neither the voice nor ffmpeg."""

import contextlib
import io
import os
import subprocess
import sys
import tempfile
import unittest
import unittest.mock
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))

import bilan_vocal  # noqa: E402


class ForTheEarTest(unittest.TestCase):
    def test_markup_is_not_read_aloud(self):
        text = bilan_vocal.for_the_ear(
            "# Bilan de la session\n\n"
            "La session est **terminée**, voir [le rapport](docs/x.md).\n\n"
            "```powershell\ngit push\n```\n\n"
            "1. Première question : on garde la voix ?\n"
            "- `cargo test` est vert\n"
        )
        self.assertEqual(
            text,
            "Bilan de la session.\n"
            "La session est terminée, voir le rapport.\n"
            "1. Première question : on garde la voix ? cargo test est vert.",
        )

    def test_a_numbered_question_keeps_its_number(self):
        text = bilan_vocal.for_the_ear("1. On garde la voix ?\n2) On fusionne ?\n")
        self.assertEqual(text, "1. On garde la voix ? 2. On fusionne ?")

    def test_front_matter_and_byte_order_mark_are_not_read(self):
        text = bilan_vocal.for_the_ear("\ufeff---\ntitle: x\n---\nBonjour.\n")
        self.assertEqual(text, "Bonjour.")

    def test_english_words_are_respelled_for_the_french_voice(self):
        text = bilan_vocal.for_the_ear("La pull request de 4YouPDF est sur GitHub, Git dit oui.")
        self.assertEqual(text, "La poule-riquouest de Fore-iou pé dé èf est sur Guitt-heub, Guitt dit oui.")

    def test_only_whole_words_are_respelled(self):
        self.assertEqual(bilan_vocal.for_the_ear("Le digit, la cloudy pushup."), "Le digit, la cloudy pushup.")
        self.assertEqual(bilan_vocal.for_the_ear("Deux PDF, un fichier.pdf."), "Deux pé dé èf, un fichier.pdf.")

    def test_a_table_becomes_sentences(self):
        text = bilan_vocal.for_the_ear("| Étape | État |\n|---|---|\n| Tests | verts |\n")
        self.assertEqual(text, "Étape, État. Tests, verts.")

    def test_an_empty_or_markup_only_text_says_nothing(self):
        for markdown in ("", "\n\n", "```\ncode\n```", "<!-- note -->", "---\n"):
            with self.subTest(markdown=markdown):
                self.assertEqual(bilan_vocal.for_the_ear(markdown), "")


class CommandLineTest(unittest.TestCase):
    def run_script(self, *args):
        return subprocess.run(
            [sys.executable, str(ROOT / "tools" / "bilan_vocal.py"), *args],
            capture_output=True,
            text=True,
        )

    def test_an_empty_text_is_refused_before_any_download(self):
        with tempfile.TemporaryDirectory() as tmp:
            source = os.path.join(tmp, "vide.md")
            Path(source).write_text("```\nrien\n```\n", encoding="utf-8")
            result = self.run_script(source, os.path.join(tmp, "b.mp3"))
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("texte vide", result.stderr)

    def test_an_output_that_is_not_mp3_is_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            source = os.path.join(tmp, "b.md")
            Path(source).write_text("Bonjour.", encoding="utf-8")
            result = self.run_script(source, os.path.join(tmp, "b.wav"))
            self.assertNotEqual(result.returncode, 0)
            self.assertIn(".mp3", result.stderr)

    def test_a_text_too_long_for_a_phone_is_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            source = os.path.join(tmp, "long.md")
            Path(source).write_text("Phrase. " * 5000, encoding="utf-8")
            result = self.run_script(source, os.path.join(tmp, "b.mp3"))
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("caractères", result.stderr)

    def test_a_text_without_words_is_refused_before_any_download(self):
        with tempfile.TemporaryDirectory() as tmp:
            source = os.path.join(tmp, "points.md")
            Path(source).write_text("...\n- !\n", encoding="utf-8")
            result = self.run_script(source, os.path.join(tmp, "b.mp3"))
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("texte vide", result.stderr)


class WithoutFfmpegTest(unittest.TestCase):
    def test_without_ffmpeg_the_wav_is_kept_and_the_exit_code_says_so(self):
        def fake_synthesis(text, wav):
            Path(wav).write_bytes(b"RIFF fake")

        with tempfile.TemporaryDirectory() as tmp:
            source = os.path.join(tmp, "b.md")
            Path(source).write_text("Bonjour Martin.", encoding="utf-8")
            target = os.path.join(tmp, "b.mp3")
            Path(tmp, "b.wav").write_bytes(b"old")
            patches = [
                unittest.mock.patch.object(bilan_vocal, "synthesize", fake_synthesis),
                unittest.mock.patch.object(bilan_vocal.shutil, "which", lambda name: None),
                unittest.mock.patch.object(bilan_vocal.fetch_voice, "voice_present", lambda: True),
                unittest.mock.patch.object(bilan_vocal.fetch_voice, "piper_present", lambda: True),
            ]
            out, err = io.StringIO(), io.StringIO()
            with contextlib.ExitStack() as stack:
                for patch in patches:
                    stack.enter_context(patch)
                stack.enter_context(contextlib.redirect_stdout(out))
                stack.enter_context(contextlib.redirect_stderr(err))
                code = bilan_vocal.main(["bilan_vocal.py", source, target])
            self.assertEqual(code, bilan_vocal.NO_MP3)
            self.assertFalse(os.path.exists(target))
            self.assertEqual(Path(tmp, "b.wav").read_bytes(), b"RIFF fake")
            self.assertIn("remplace", out.getvalue())
            self.assertIn("aucun mp3", err.getvalue())


if __name__ == "__main__":
    unittest.main()
