"""Capture and restore private LapPhoto recovery inputs without upstream downloads.

Archives contain personal catalogues and separately licensed model weights. Keep
them outside the public source repository. SQLite's backup API snapshots live DBs.
"""
import argparse
import hashlib
import json
import shutil
import sqlite3
import subprocess
from contextlib import closing
from datetime import datetime, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
MODELS = ("det_500m.onnx", "w600k_r50.onnx", "text_model.onnx", "vision_model.onnx", "tokenizer.json")


def run(*args, cwd=None):
    return subprocess.check_output(args, cwd=cwd, text=True, encoding="utf-8").strip()


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def copy_tree(source, destination):
    if source.exists():
        shutil.copytree(source, destination, dirs_exist_ok=True)


def record(manifest, base, path):
    manifest["files"].append({"path": path.relative_to(base).as_posix(),
                              "bytes": path.stat().st_size, "sha256": digest(path)})


def catalogue_summary(conn):
    tables = {row[0] for row in conn.execute("SELECT name FROM sqlite_master WHERE type='table'")}
    summary = {"counts": {}, "face_state": {}}
    for table in ("afiles", "afolders", "persons", "faces"):
        if table in tables:
            summary["counts"][table] = conn.execute(f'SELECT count(*) FROM "{table}"').fetchone()[0]
    for table in sorted(tables):
        if table in ("persons", "faces") or table.startswith(("face_", "person_")):
            rows = list(conn.execute(f'SELECT * FROM "{table}" ORDER BY rowid'))
            value = hashlib.sha256(repr(rows).encode("utf-8")).hexdigest()
            summary["face_state"][table] = {"rows": len(rows), "sha256": value}
    return summary


def snapshot_data(source, output, manifest):
    config = json.loads((source / "app-config.json").read_text(encoding="utf-8"))
    database_root = Path(config.get("db_storage_dir") or source / "libraries")
    cache_root = Path(config.get("thumbnail_cache_dir") or source)
    target = output / "app-data"
    (target / "libraries").mkdir(parents=True)
    for library in config["libraries"]:
        db = database_root / (library["id"] + ".db")
        if not db.is_file():
            raise FileNotFoundError(db)
        dest = target / "libraries" / db.name
        with closing(sqlite3.connect(db.as_uri() + "?mode=ro", uri=True)) as src:
            with closing(sqlite3.connect(dest)) as dst:
                src.backup(dst)
                assert dst.execute("PRAGMA integrity_check").fetchone()[0] == "ok"
                manifest["libraries"].append({"id": library["id"], "name": library["name"],
                                               **catalogue_summary(dst)})
        record(manifest, output, dest)
        copy_tree(cache_root / library["id"], target / library["id"])
    # A restored archive must not point back to a development/custom location.
    config["db_storage_dir"] = None
    config["thumbnail_cache_dir"] = None
    (target / "app-config.json").write_text(json.dumps(config, indent=2), encoding="utf-8")
    record(manifest, output, target / "app-config.json")


def capture(args):
    output = args.output.resolve()
    output.mkdir(parents=True, exist_ok=False)
    manifest = {"created_utc": datetime.now(timezone.utc).isoformat(),
                "commit": run("git", "rev-parse", "HEAD", cwd=ROOT),
                "branch": run("git", "branch", "--show-current", cwd=ROOT),
                "files": [], "libraries": [], "submodules": []}
    bundle = output / "source.bundle"
    run("git", "bundle", "create", str(bundle), "--all", "HEAD", cwd=ROOT)
    record(manifest, output, bundle)
    for line in run("git", "submodule", "status", cwd=ROOT).splitlines():
        sha, path, *_ = line.strip().split()
        dest = output / "submodules" / (Path(path).name + ".bundle")
        dest.parent.mkdir(exist_ok=True)
        run("git", "bundle", "create", str(dest), "--all", "HEAD", cwd=ROOT / path)
        manifest["submodules"].append({"path": path, "commit": sha,
                                       "bundle": dest.relative_to(output).as_posix()})
        record(manifest, output, dest)
    for folder in ("models", "ffmpeg"):
        copy_tree(ROOT / "src-tauri/resources" / folder, output / "assets" / folder)
        for item in (output / "assets" / folder).rglob("*"):
            if item.is_file():
                record(manifest, output, item)
    snapshot_data(args.app_data.resolve(), output, manifest)
    if args.include_dependencies:
        user = args.user_home.resolve()
        for source, dest in [(user / ".cargo/registry", "cargo-home/registry"),
                             (user / ".cargo/bin", "cargo-home/bin"),
                             (user / ".rustup/toolchains", "rustup-home/toolchains"),
                             (ROOT / ".pnpm-store", "pnpm-store"),
                             (ROOT / ".pnpm-cache", "pnpm-cache"),
                             (user / "AppData/Local/ort.pyke.io", "onnx-cache")]:
            print("Preserving", source, flush=True)
            copy_tree(source, output / "build-inputs" / dest)
        settings = user / ".rustup/settings.toml"
        if settings.exists():
            shutil.copy2(settings, output / "build-inputs/rustup-home/settings.toml")
    (output / "manifest.json").write_text(json.dumps(manifest, indent=2), encoding="utf-8")
    print(json.dumps({"snapshot": str(output), "commit": manifest["commit"],
                      "libraries": [x["counts"] for x in manifest["libraries"]]}))


def stage(args):
    source = args.snapshot.resolve()
    output = args.output.resolve()
    if output.exists():
        raise FileExistsError(output)
    manifest = json.loads((source / "manifest.json").read_text(encoding="utf-8"))
    run("git", "clone", str(source / "source.bundle"), str(output))
    run("git", "checkout", manifest["commit"], cwd=output)
    for item in manifest["submodules"]:
        dest = output / item["path"]
        run("git", "clone", str(source / item["bundle"]), str(dest))
        run("git", "checkout", item["commit"], cwd=dest)
    for folder in ("models", "ffmpeg"):
        copy_tree(source / "assets" / folder, output / "src-tauri/resources" / folder)
    print("Restored source without contacting upstream:", output)


def package(args):
    output = args.output.resolve()
    output.mkdir(parents=True, exist_ok=False)
    shutil.copy2(args.binary, output / "LapPhoto.exe")
    models = output / "models"
    models.mkdir()
    for name in MODELS:
        shutil.copy2(ROOT / "src-tauri/resources/models" / name, models / name)
    copy_tree(ROOT / "src-tauri/resources/ffmpeg", output / "ffmpeg")
    (output / "licenses").mkdir()
    for name in ("LICENSE", "THIRD_PARTY_NOTICES.txt"):
        shutil.copy2(ROOT / name, output / "licenses" / name)
    if args.vc_runtime:
        for dll in args.vc_runtime.glob("*.dll"):
            shutil.copy2(dll, output / dll.name)
    manifest = {"commit": run("git", "rev-parse", "HEAD", cwd=ROOT), "files": []}
    for item in sorted(output.rglob("*")):
        if item.is_file():
            record(manifest, output, item)
    (output / "manifest.json").write_text(json.dumps(manifest, indent=2), encoding="utf-8")
    print("Packaged runtime:", output)


def verify(args):
    root = args.snapshot.resolve()
    manifest = json.loads((root / "manifest.json").read_text(encoding="utf-8"))
    for item in manifest["files"]:
        path = root / item["path"]
        assert path.is_file() and digest(path) == item["sha256"], str(path)
    for library in manifest.get("libraries", []):
        db = root / "app-data/libraries" / (library["id"] + ".db")
        with closing(sqlite3.connect(db.as_uri() + "?mode=ro", uri=True)) as conn:
            assert conn.execute("PRAGMA integrity_check").fetchone()[0] == "ok"
            assert catalogue_summary(conn) == {k: library[k] for k in ("counts", "face_state")}
    print("Verified", len(manifest["files"]), "files and", len(manifest.get("libraries", [])), "libraries")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    p = commands.add_parser("capture")
    p.add_argument("--output", type=Path, required=True)
    p.add_argument("--app-data", type=Path, required=True)
    p.add_argument("--include-dependencies", action="store_true")
    p.add_argument("--user-home", type=Path, default=Path.home())
    p.set_defaults(func=capture)
    p = commands.add_parser("stage")
    p.add_argument("--snapshot", type=Path, required=True)
    p.add_argument("--output", type=Path, required=True)
    p.set_defaults(func=stage)
    p = commands.add_parser("package")
    p.add_argument("--binary", type=Path, required=True)
    p.add_argument("--output", type=Path, required=True)
    p.add_argument("--vc-runtime", type=Path)
    p.set_defaults(func=package)
    p = commands.add_parser("verify")
    p.add_argument("--snapshot", type=Path, required=True)
    p.set_defaults(func=verify)
    args = parser.parse_args()
    args.func(args)
