#!/usr/bin/env python3
"""Read a session summary aloud: text (Markdown allowed) in, MP3 out.

    python tools/bilan_vocal.py docs/sessions/<id>-bilan.md <sortie.mp3>

The voice and the engine come from tools/fetch_voice.py (target/voice/),
which this script runs first when they are missing. Piper writes a WAV
file, that ffmpeg turns into a mono MP3 light enough to send to a phone;
without ffmpeg, the WAV file is kept next to where the MP3 was asked for,
and the script says so and exits with 3. A development tool: nothing of it ships with
4YouPDF.
"""

import os
import re
import shutil
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(ROOT, "tools"))

import fetch_voice  # noqa: E402

# Exit code when only the WAV file could be made (ffmpeg missing).
NO_MP3 = 3
MODEL = os.path.join(fetch_voice.TARGET, "fr-siwis-medium.onnx")
# About six minutes: a summary is two to three (`/bilan-vocal`); beyond
# this, a report was probably given in its place.
MAX_CHARACTERS = 6_000


# English words the French voice reads as French, spelled the way a French
# reader would say them. The longest come first, so that "GitHub" is not
# read as "Git" + "Hub". Add a word when Martin hears it mangled.
PRONUNCIATIONS = [
    ("pull requests", "poule-riquouests"),
    ("pull request", "poule-riquouest"),
    ("Claude Code", "Claude Côde"),
    ("4YouPDF", "Fore-iou pé dé èf"),
    ("WebAssembly", "Ouèbe-assemblé"),
    ("PowerShell", "Paoueur-chèle"),
    ("GitHub", "Guitt-heub"),
    ("Windows", "Ouinne-doze"),
    ("backlog", "baque-logue"),
    ("commits", "comites"),
    ("commit", "comite"),
    ("squash", "scouache"),
    ("iPhone", "aïe-faune"),
    ("merge", "meurdje"),
    ("cloud", "claoude"),
    ("push", "pouche"),
    ("hook", "houk"),
    ("Rust", "Reust"),
    ("Git", "Guitt"),
    # Read as one word with weak stresses, the letters run together.
    ("PDF", "pé dé èf"),
    ("CI", "cé i"),
]


def pronounced(text: str) -> str:
    """Respell the English words of PRONUNCIATIONS, whole words only."""
    for word, spoken in PRONUNCIATIONS:
        text = re.sub(rf"(?<![\w./-]){re.escape(word)}(?![\w/-])", spoken, text, flags=re.IGNORECASE)
    return text


def for_the_ear(markdown: str) -> str:
    """Turn Markdown into plain sentences, one paragraph per line.

    The written summary is meant to be read aloud already; this only takes
    away what a voice would spell out (markup, code fences, link targets).
    """
    text = markdown.lstrip("\ufeff").replace("\r\n", "\n")
    # The front matter or an HTML comment is not part of the summary.
    text = re.sub(r"\A---\n.*?\n---(\n|\Z)", "", text, flags=re.S)
    text = re.sub(r"<!--.*?-->", " ", text, flags=re.S)
    # A code block is not read: the written version keeps it.
    text = re.sub(r"```.*?```", " ", text, flags=re.S)
    paragraphs = []
    for block in re.split(r"\n\s*\n", text):
        lines = []
        for line in block.split("\n"):
            line = line.strip()
            if not line or set(line) <= set("|-: "):
                continue
            line = re.sub(r"^#{1,6}\s*", "", line)
            line = re.sub(r"^[-*+]\s+", "", line)
            # Martin answers by number (« oui pour la deux ») : keep it.
            line = re.sub(r"^(\d+)[.)]\s+", r"\1. ", line)
            line = re.sub(r"^>\s?", "", line)
            line = re.sub(r"!?\[([^\]]*)\]\([^)]*\)", r"\1", line)
            line = line.replace("|", ", ")
            line = re.sub(r"[*_`~#]+", "", line)
            line = re.sub(r"\s+", " ", line).strip(" ,")
            line = line.replace(" ,", ",")
            if line:
                # A heading or a list item becomes a sentence of its own.
                if line[-1] not in ".!?:;…":
                    line += "."
                lines.append(line)
        if lines:
            paragraphs.append(" ".join(lines))
    return pronounced("\n".join(paragraphs))


def synthesize(text: str, wav: str):
    result = subprocess.run(
        [
            fetch_voice.venv_python(),
            "-m",
            "piper",
            "-m",
            MODEL,
            "-f",
            wav,
            "--sentence-silence",
            "0.35",
        ],
        input=text,
        text=True,
        capture_output=True,
    )
    if result.returncode != 0 or not os.path.isfile(wav):
        last = (result.stderr or "").strip().splitlines()[-1:] or ["sans message"]
        sys.exit(f"la synthèse a échoué : {last[0]}")


def main(argv):
    if len(argv) != 3:
        sys.exit("usage : python tools/bilan_vocal.py <texte.md> <sortie.mp3>")
    source, target = argv[1], argv[2]
    try:
        with open(source, encoding="utf-8-sig") as f:
            text = for_the_ear(f.read())
    except (OSError, UnicodeDecodeError) as error:
        sys.exit(f"texte illisible : {error}")
    if not re.search(r"\w", text):
        sys.exit("texte vide : rien à lire")
    if len(text) > MAX_CHARACTERS:
        sys.exit(f"texte de {len(text)} caractères : un bilan parlé tient en {MAX_CHARACTERS} au plus")
    if not target.lower().endswith(".mp3"):
        sys.exit("la sortie doit être un fichier .mp3")

    if not (fetch_voice.voice_present() and fetch_voice.piper_present()):
        fetch_voice.main()

    os.makedirs(os.path.dirname(os.path.abspath(target)), exist_ok=True)
    with tempfile.TemporaryDirectory() as tmp:
        wav = os.path.join(tmp, "bilan.wav")
        synthesize(text, wav)
        ffmpeg = shutil.which("ffmpeg")
        if ffmpeg is None:
            kept = target[:-4] + ".wav"
            if os.path.exists(kept):
                print(f"remplace {kept}")
            shutil.copyfile(wav, kept)
            print(f"ffmpeg absent : aucun mp3, bilan gardé en WAV, {kept}", file=sys.stderr)
            return NO_MP3
        if os.path.exists(target):
            print(f"remplace {target}")
        subprocess.run(
            [ffmpeg, "-hide_banner", "-loglevel", "error", "-y", "-i", wav, "-ac", "1", "-b:a", "64k", target],
            check=True,
        )
    print(f"Bilan parlé : {target}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
