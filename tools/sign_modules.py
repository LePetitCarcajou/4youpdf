#!/usr/bin/env python3
"""Sign modules with a minisign key, for fyp-host to check offline (ADR 0003).

    python tools/sign_modules.py --secret-key KEY [--public-key PUB] [FOLDER ...]

For each FOLDER, a module with its manifest.toml and its module.wasm (by
default, every module of plugins/, built by tools/build_modules.py), writes
FOLDER/module.minisig. One signature covers both files: minisign signs a
message made of

    "4youpdf-module-v1" and a line feed
    the length of manifest.toml in bytes (64 bits, little-endian), the file
    the length of module.wasm in bytes (64 bits, little-endian), the file

which crates/fyp-host/src/signature.rs rebuilds from the files it loads.
Changing either file afterwards, even an end of line, voids the signature:
sign last, and again after every build.

The key is an Ed25519 key of minisign (https://jedisct1.github.io/minisign/),
made with `minisign -G -E` (`minisign -G` up to version 0.12): since version
2, minisign makes a post-quantum key by default, whose signatures fyp-host
does not read. minisign asks for the password of the key itself; this script
never sees it. With --public-key, each signature is verified once written.

The secret key of the project stays on its owner's computer: this script
refuses one stored in the repository, but for the throwaway test key of
tests/fixtures/signed-modules/.
"""

import argparse
import os
import shutil
import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
TEST_KEY = ROOT / "tests/fixtures/signed-modules/throwaway-test-key.key"
HEADER = b"4youpdf-module-v1\n"


def signed_message(manifest, wasm):
    """What minisign signs, from the content of both files."""
    message = HEADER
    for content in (manifest, wasm):
        message += len(content).to_bytes(8, "little") + content
    return message


def belongs_elsewhere(key):
    """Whether `key` is a secret key kept where it could be published."""
    key = key.resolve()
    return key.is_relative_to(ROOT) and key != TEST_KEY


def described(folder):
    """The identifier and version of a module, for the signed comment."""
    try:
        about = tomllib.loads((folder / "manifest.toml").read_text(encoding="utf-8"))
        comment = f"{about['id']} {about['version']}"
    except (KeyError, ValueError) as error:
        sys.exit(f"{folder / 'manifest.toml'}: not a module's manifest ({error!r})")
    if not comment.isprintable():
        sys.exit(f"{folder / 'manifest.toml'}: control character in the id or the version")
    return comment


def built_modules():
    return sorted(p.parent for p in ROOT.glob("plugins/*/module.wasm"))


def run_minisign(command):
    try:
        done = subprocess.run(command, check=False)
    except FileNotFoundError:
        sys.exit(f"{command[0]} not found: install minisign, or name it with --minisign")
    if done.returncode != 0:
        sys.exit(f"minisign failed (code {done.returncode})")


def sign(folder, options):
    comment = described(folder)
    signature = folder / "module.minisig"
    with tempfile.TemporaryDirectory() as scratch:
        message = os.path.join(scratch, "module.signed-message")
        with open(message, "wb") as out:
            out.write(
                signed_message(
                    (folder / "manifest.toml").read_bytes(),
                    (folder / "module.wasm").read_bytes(),
                )
            )
        print(f"sign {comment} ({folder})", flush=True)
        # Verified where it is written, then copied: a signature that fails
        # leaves the previous one alone. -x is always given: the default name of
        # a signature differs between versions of minisign.
        written = os.path.join(scratch, "module.minisig")
        files = ["-x", written, "-m", message]
        run_minisign(
            [options.minisign, "-S", "-s", str(options.secret_key), "-t", comment, *files]
        )
        if not os.path.isfile(written):
            sys.exit("minisign wrote no signature")
        if options.public_key:
            run_minisign([options.minisign, "-V", "-p", str(options.public_key), *files])
        shutil.copyfile(written, signature)
    print(f"-> {signature}")


def main():
    parser = argparse.ArgumentParser(description="Sign modules with a minisign key.")
    parser.add_argument("--secret-key", type=Path, required=True)
    parser.add_argument("--public-key", type=Path, help="verify each signature with it")
    parser.add_argument("--minisign", default="minisign", help="the minisign program")
    parser.add_argument("folders", nargs="*", type=Path, metavar="FOLDER")
    options = parser.parse_args()

    key = options.secret_key
    if belongs_elsewhere(key):
        sys.exit(f"{key} is in the repository: a secret key must never be there. Move it out.")
    if not key.is_file():
        sys.exit(f"{key} not found")
    folders = options.folders or built_modules()
    if not folders:
        sys.exit("no plugins/*/module.wasm: run tools/build_modules.py first")
    for folder in folders:
        for name in ("manifest.toml", "module.wasm"):
            if not (folder / name).is_file():
                sys.exit(f"{folder / name} missing")
    for folder in folders:
        sign(folder, options)


if __name__ == "__main__":
    main()
