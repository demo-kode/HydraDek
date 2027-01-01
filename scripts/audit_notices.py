"""Compare Cargo.lock and both native dependency graphs to the bundled notices."""
import argparse
import hashlib
import json
import re
import subprocess
import tarfile
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]

# Exact expressions reviewed for this distribution. A new combination must
# be checked even when someone has updated the inventory and license texts.
REVIEWED = {
    "MIT", "Apache-2.0", "Zlib", "ISC", "BSD-3-Clause", "Unicode-3.0",
    "CDLA-Permissive-2.0", "Apache-2.0 AND ISC", "Apache-2.0 OR BSL-1.0",
    "(MIT OR Apache-2.0) AND Unicode-3.0", "0BSD OR MIT OR Apache-2.0",
    "Apache-2.0 OR ISC OR MIT", "Apache-2.0 OR MIT", "Apache-2.0/MIT",
    "Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT",
    "MIT / Apache-2.0", "MIT OR Apache-2.0", "MIT/Apache-2.0",
    "MIT OR Apache-2.0 OR LGPL-2.1-or-later", "MIT OR Zlib OR Apache-2.0",
    "Unlicense OR MIT",
}


def check_runtime():
    # Review non-Cargo runtimes again when either toolchain changes.
    rust = (ROOT / "packaging/rust-version").read_text().strip()
    cmake = (ROOT / "voice/CMakeLists.txt").read_text()
    if rust != "1.100.1" or "SHA256=7ab15dc88022d2425ad94dcffd8abbf1b6d7018089b4e48d6b40780738e0b445" not in cmake:
        raise ValueError("Review native component notices for the new toolchain or voice source")
    runtime = (ROOT / "packaging/RUNTIME-NOTICES.txt").read_text(encoding="utf8")
    if hashlib.sha256(runtime.encode()).hexdigest() != "c75d30aac2f2a485c45fa2b7b64feb66545c0e211ebf545b7a7757f8fea384a0":
        raise ValueError("Review changes to native runtime notices")
    return runtime


def check_voice(path, notices, runtime):
    with tarfile.open(path) as archive:
        def read(name):
            member = archive.getmember("whisper.cpp-1.9.6/" + name)
            if not member.isfile():
                raise ValueError(f"Invalid upstream file {name}")
            return archive.extractfile(member).read().decode("utf8")

        mit = read("LICENSE")
        audio = read("examples/miniaudio.h").split("ALTERNATIVE 2 - MIT No Attribution")[-1].split("*/")[0]
        attribution = "Copyright (c) 2023 Jeffrey Quesnelle and Bowen Peng."
        cpu = read("ggml/src/ggml-cpu/ops.cpp")
        if (normalized(mit) not in notices or "Copyright 2025 David Reid" not in audio
                or normalized(audio) not in notices or attribution not in cpu or attribution not in runtime):
            raise ValueError("Missing whisper.cpp, miniaudio or ggml CPU attribution")


def cargo(*args):
    return subprocess.check_output(["cargo", *args, "--locked", "--offline"], cwd=ROOT, text=True,
                                   encoding="utf8")


def normalized(s):
    return " ".join(s.split())


def audit(voice=None):
    if tomllib.loads((ROOT / "Cargo.toml").read_text())["package"]["license"] != "GPL-3.0-only":
        raise ValueError("Review the project license before distribution")
    runtime = check_runtime()
    lock = tomllib.loads((ROOT / "Cargo.lock").read_text(encoding="utf8"))
    locked = {(p["name"], p["version"]) for p in lock["package"] if "source" in p}
    info = json.loads(cargo("metadata", "--format-version", "1"))
    packages = {(p["name"], p["version"]): p for p in info["packages"] if p["source"]}
    report = (ROOT / "THIRD-PARTY.txt").read_text(encoding="utf8")
    table = report.split("\n\n", 1)[0].splitlines()
    notices = normalized(report)
    if voice:
        check_voice(voice, notices, runtime)
    active = set()
    for target in ("x86_64-pc-windows-msvc", "x86_64-unknown-linux-musl"):
        tree = cargo("tree", "--target", target, "-e", "normal,build", "--prefix", "none")
        names = set(re.findall(r"^([-\w]+) v([^\s]+)", tree, re.M)) & locked
        if not names:
            raise ValueError(f"No dependencies found for {target}")
        active.update(names)
        print(target, len(names), "dependencies including build tools")
    issues = []
    for key in sorted(locked):
        package = packages.get(key)
        name = " ".join(key)
        if not package or f"{name}   {package['license']}" not in table:
            issues.append(f"Check license entry for {name}")
        if package and package["license"] not in REVIEWED:
            issues.append(f"Unreviewed license for {name}: {package['license']}")
        if key not in active or not package:
            continue
        folder = Path(package["manifest_path"]).parent
        for file in folder.rglob("*"):
            if not file.name.upper().startswith(("COPYING", "LICENSE", "NOTICE")) or not file.is_file():
                continue
            relative = file.relative_to(folder).as_posix()
            # libsqlite3-sys uses bundled sqlite3. SQLCipher is a separate build option.
            if key[0] == "libsqlite3-sys" and relative == "sqlcipher/LICENSE":
                if any("sqlcipher" in f for node in info["resolve"]["nodes"]
                       if node["id"] == package["id"] for f in node["features"]):
                    issues.append("SQLCipher enabled. Review its license separately.")
                continue
            if normalized(file.read_text(encoding="utf8")) not in notices:
                issues.append(f"Check notice for {name} {relative}")
    for font in (ROOT / "fonts").iterdir():
        if font.suffix in (".otf", ".ttf"):
            terms = font.with_name(font.name.split("-")[0] + "-OFL.txt")
            if "SIL OPEN FONT LICENSE" not in terms.read_text(encoding="utf8").upper():
                issues.append(f"Check {font.name}")
    if issues:
        raise SystemExit("\n".join(issues))
    print(len(locked), "locked licenses and", len(active), "distinct active dependencies checked")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--voice", type=Path, help="Check notices against pinned whisper.cpp source")
    audit(parser.parse_args().voice)
