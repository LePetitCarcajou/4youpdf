#!/usr/bin/env python3
"""Fetch the French voice that reads the spoken summary of a session aloud
(`/bilan-vocal`, tools/bilan_vocal.py). A development tool only: nothing of
it ships with 4YouPDF.

Two pieces land in target/voice/, ignored by Git:
- the Piper voice `fr-siwis-medium` (model trained on the SIWIS corpus,
  CC-BY 4.0, see MODEL_CARD), from the v0.0.2 release of rhasspy/piper on
  GitHub, pinned below by its SHA-256: an archive that changed stops the
  script. Hugging Face, where newer voices live, cannot be reached from a
  cloud session.
- the Piper engine (`piper-tts`, pinned by version), installed with pip in
  a virtual environment of its own, so that nothing is added to the Python
  of the machine.

Run it again at will: what is already there and intact is kept.
"""

import hashlib
import io
import os
import subprocess
import sys
import tarfile
import urllib.request
import venv

VOICE_URL = "https://github.com/rhasspy/piper/releases/download/v0.0.2/voice-fr-siwis-medium.tar.gz"
VOICE_SHA256 = "0c9ecdf9ecac6de4a46be85a162bffe0db7145bd3a4175831cea6cab4b41eefd"
VOICE_FILES = ("fr-siwis-medium.onnx", "fr-siwis-medium.onnx.json", "MODEL_CARD")
PIPER = "piper-tts==1.8.0"

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TARGET = os.path.join(ROOT, "target", "voice")
VENV = os.path.join(TARGET, "venv")
STAMP = os.path.join(TARGET, "VOICE_SHA256")


def venv_python():
    if os.name == "nt":
        return os.path.join(VENV, "Scripts", "python.exe")
    return os.path.join(VENV, "bin", "python")


def voice_present():
    try:
        with open(STAMP, encoding="utf-8") as f:
            stamped = f.read().strip()
    except OSError:
        return False
    return stamped == VOICE_SHA256 and all(
        os.path.isfile(os.path.join(TARGET, name)) for name in VOICE_FILES
    )


def fetch_voice():
    print(f"Voix fr-siwis-medium : {VOICE_URL}")
    data = urllib.request.urlopen(VOICE_URL, timeout=600).read()
    digest = hashlib.sha256(data).hexdigest()
    if digest != VOICE_SHA256:
        sys.exit(f"voix : SHA-256 {digest}, attendu {VOICE_SHA256}")
    os.makedirs(TARGET, exist_ok=True)
    with tarfile.open(fileobj=io.BytesIO(data)) as tar:
        for name in VOICE_FILES:
            try:
                entry = tar.getmember(name)
            except KeyError:
                sys.exit(f"voix : {name} absent de l'archive")
            if not entry.isfile():
                sys.exit(f"voix : {name} n'est pas un fichier")
            source = tar.extractfile(entry)
            with open(os.path.join(TARGET, name), "wb") as out:
                out.write(source.read())
    with open(STAMP, "w", encoding="utf-8") as f:
        f.write(VOICE_SHA256 + "\n")


def piper_present():
    if not os.path.isfile(venv_python()):
        return False
    check = subprocess.run(
        [venv_python(), "-c", "import importlib.metadata as m; print(m.version('piper-tts'))"],
        capture_output=True,
        text=True,
    )
    return check.returncode == 0 and check.stdout.strip() == PIPER.split("==")[1]


def install_piper():
    print(f"Moteur {PIPER} dans {VENV}")
    venv.create(VENV, with_pip=True, clear=True)
    subprocess.run(
        [venv_python(), "-m", "pip", "install", "--quiet", "--disable-pip-version-check", PIPER],
        check=True,
    )


def main():
    if not voice_present():
        fetch_voice()
    if not piper_present():
        install_piper()
    print(f"Prêt : {TARGET}")


if __name__ == "__main__":
    main()
