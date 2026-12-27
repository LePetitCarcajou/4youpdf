#!/usr/bin/env python3
"""Fetch the standalone binaries that build and test the interface, without
Node.

- esbuild (MIT): bundles app/ui/src/main.ts into app/dist/main.js, and each
  test of app/ui/tests/.
- tsgo, the native TypeScript compiler preview (Apache-2.0): type-checks
  the sources (`tsc --noEmit` equivalent).
- QuickJS-ng (MIT): a small JavaScript engine that runs the tests of the
  interface logic, which need no DOM (tools/build_ui.py).

esbuild and tsgo come from the npm registry as platform packages that hold a
single executable; QuickJS-ng from its GitHub release. Each download is
checked against the SHA-256 pinned below before anything of it is unpacked:
an archive that changed on the registry stops the script. They land in
app/.tools/ (ignored by Git) with their licences. Versions are pinned below;
bump a version and its SHA-256 together, deliberately.
"""

import hashlib
import io
import os
import platform
import sys
import tarfile
import urllib.request

ESBUILD_VERSION = "0.28.2"
TSGO_VERSION = "7.0.0-dev.20260707.2"
QUICKJS_VERSION = "0.16.2"
# SHA-256 of the npm archives of those versions, as downloaded when they
# were pinned; each matched the `dist.integrity` the registry publishes.
NPM_SHA256 = {
    "win32-x64-0.28.2.tgz": "7286c3611b6f1f4c4d9ec90adcbc478407ff0d28ead96567f361d53e67613e19",
    "win32-arm64-0.28.2.tgz": "b3cffeaa165134f7da679c8619266953afd5f41641a254615a57e757f67c7336",
    "linux-x64-0.28.2.tgz": "9573bb2233aab0f9ea7647d5cca9726113cc1768de61d66b17267f4db84488f6",
    "linux-arm64-0.28.2.tgz": "a96dbfa41d3ef5dbd1ef22b1c10d5187be9267e86093a870f06402a7ec931596",
    "darwin-x64-0.28.2.tgz": "abb6a7a895aaf2cc0df36fecc3bf0042479ffec51a643a056d54e9109f27db55",
    "darwin-arm64-0.28.2.tgz": "1980cde09749094452b20d36ff267585ccb3f72749c7bc97291cd9996ccf5a2a",
    "native-preview-win32-x64-7.0.0-dev.20260707.2.tgz": "d46d4a1c2990f81c92953eddcbb66ca38c6532d30ca6b96769888e2e453afe56",
    "native-preview-win32-arm64-7.0.0-dev.20260707.2.tgz": "def601bf4a9ec3fcda5d943a7a8635069355e09c5dfe9b8e4228c825ed5fd1f7",
    "native-preview-linux-x64-7.0.0-dev.20260707.2.tgz": "5e6ee1052190526ae0ac277b2fb52ba0c7e880619201493bd5342976a0b33eb6",
    "native-preview-linux-arm64-7.0.0-dev.20260707.2.tgz": "ebd9e2f6d7483151ad856faefac5d796de65bda5bdbcbda4cabc3e911910b638",
    "native-preview-darwin-x64-7.0.0-dev.20260707.2.tgz": "caa4135832fa9d6b321d7c6d48b8726054af3e3cdda5de461c43f33d49f1dfd4",
    "native-preview-darwin-arm64-7.0.0-dev.20260707.2.tgz": "a6d0b46d71358db2d602324c553366a58fa1d031f5dfa12c09a35b6be17fe503",
}
# SHA-256 of the executables of the QuickJS-ng release, as published with it.
QUICKJS_SHA256 = {
    "qjs-windows-x86_64.exe": "7b27412de844403545bd151fbe49191b4d5b91a9e15b5db7c863fea54639a82b",
    "qjs-linux-x86_64": "c5e1b16adfa36def7ac523d6ba54edc77ef66a4dfd65d73e6eae19025f9b7b0a",
    "qjs-linux-aarch64": "5fb05fd4e81f26c0039f7166ed9af1050968a0e252c981c461a6aa3376244e6b",
    "qjs-darwin-x86_64": "4448991c0500dbe40c7b2f91ba39275995413aa4ee59db3b513b68350908a413",
    "qjs-darwin-arm64": "f6200e9856c45578a5d42ac873a32f3f994b421e29df9f63b452d9c7145015fc",
}

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TOOLS = os.path.join(ROOT, "app", ".tools")


def platform_suffix():
    system = platform.system()
    machine = platform.machine().lower()
    arch = "arm64" if machine in ("arm64", "aarch64") else "x64"
    if system == "Windows":
        return "win32-" + arch, ".exe"
    if system == "Darwin":
        return "darwin-" + arch, ""
    return "linux-" + arch, ""


def download(package, version):
    name = package.split("/")[1]
    archive = f"{name}-{version}.tgz"
    url = f"https://registry.npmjs.org/{package}/-/{archive}"
    print(f"{package} {version}: {url}")
    expected = NPM_SHA256.get(archive)
    if expected is None:
        sys.exit(f"{archive}: no SHA-256 pinned in NPM_SHA256")
    data = urllib.request.urlopen(url, timeout=300).read()
    digest = hashlib.sha256(data).hexdigest()
    if digest != expected:
        sys.exit(f"{archive}: SHA-256 {digest}, expected {expected}")
    return data


def fetch_esbuild(suffix, exe):
    """The esbuild package holds one executable: keep it and its licence."""
    data = download(f"@esbuild/{suffix}", ESBUILD_VERSION)
    with tarfile.open(fileobj=io.BytesIO(data)) as tar:
        found = False
        for member in tar.getmembers():
            base = os.path.basename(member.name)
            if base == "esbuild" + exe:
                member.name = base
                tar.extract(member, TOOLS)
                found = True
            elif base.upper().startswith("LICENSE"):
                member.name = "LICENSE-esbuild.txt"
                tar.extract(member, TOOLS)
        if not found:
            sys.exit("esbuild: no executable in the archive")
    path = os.path.join(TOOLS, "esbuild" + exe)
    if platform.system() != "Windows":
        os.chmod(path, 0o755)
    print(f"  -> {path}")


def fetch_tsgo(suffix, exe):
    """tsgo reads its `lib.*.d.ts` next to its executable: keep the whole
    package under app/.tools/tsgo/ (the executable is lib/tsgo)."""
    data = download(f"@typescript/native-preview-{suffix}", TSGO_VERSION)
    target = os.path.join(TOOLS, "tsgo")
    with tarfile.open(fileobj=io.BytesIO(data)) as tar:
        members = []
        for member in tar.getmembers():
            if member.name.startswith("package/") and len(member.name) > len("package/"):
                member.name = member.name[len("package/") :]
                members.append(member)
        tar.extractall(target, members=members)
    path = os.path.join(target, "lib", "tsgo" + exe)
    if not os.path.exists(path):
        sys.exit("tsgo: no lib/tsgo executable in the archive")
    if platform.system() != "Windows":
        os.chmod(path, 0o755)
    print(f"  -> {path}")


def fetch_quickjs():
    """One executable per platform, checked against its pinned SHA-256, and
    the licence of the tagged sources. Windows on ARM runs the x86-64 one."""
    system = platform.system()
    arm = platform.machine().lower() in ("arm64", "aarch64")
    if system == "Windows":
        asset, exe = "qjs-windows-x86_64.exe", ".exe"
    elif system == "Darwin":
        asset, exe = ("qjs-darwin-arm64" if arm else "qjs-darwin-x86_64"), ""
    else:
        asset, exe = ("qjs-linux-aarch64" if arm else "qjs-linux-x86_64"), ""
    tag = f"v{QUICKJS_VERSION}"
    url = f"https://github.com/quickjs-ng/quickjs/releases/download/{tag}/{asset}"
    print(f"quickjs-ng {QUICKJS_VERSION}: {url}")
    data = urllib.request.urlopen(url, timeout=300).read()
    digest = hashlib.sha256(data).hexdigest()
    if digest != QUICKJS_SHA256[asset]:
        sys.exit(f"{asset}: SHA-256 {digest}, expected {QUICKJS_SHA256[asset]}")
    path = os.path.join(TOOLS, "qjs" + exe)
    with open(path, "wb") as f:
        f.write(data)
    if system != "Windows":
        os.chmod(path, 0o755)
    licence = f"https://raw.githubusercontent.com/quickjs-ng/quickjs/{tag}/LICENSE"
    with open(os.path.join(TOOLS, "LICENSE-quickjs.txt"), "wb") as f:
        f.write(urllib.request.urlopen(licence, timeout=60).read())
    print(f"  -> {path}")


def main():
    os.makedirs(TOOLS, exist_ok=True)
    suffix, exe = platform_suffix()
    fetch_esbuild(suffix, exe)
    fetch_tsgo(suffix, exe)
    fetch_quickjs()


if __name__ == "__main__":
    main()
