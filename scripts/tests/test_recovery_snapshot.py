import importlib.util
import json
import sqlite3
import tempfile
import unittest
from contextlib import closing
from pathlib import Path

spec = importlib.util.spec_from_file_location("recovery_snapshot", Path(__file__).parents[1] / "recovery_snapshot.py")
recovery = importlib.util.module_from_spec(spec)
spec.loader.exec_module(recovery)


class RecoverySnapshotTests(unittest.TestCase):
    def test_dependency_folders_named_lock_are_preserved(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            (root / "source/src/lock").mkdir(parents=True)
            (root / "source/src/lock/mod.rs").write_text("pub struct Lock;", encoding="utf-8")
            (root / "source/data").mkdir()
            (root / "source/data/LOCK").write_bytes(b"required content")
            recovery.copy_tree(root / "source", root / "copy")
            self.assertEqual((root / "copy/src/lock/mod.rs").read_text(), "pub struct Lock;")
            self.assertEqual((root / "copy/data/LOCK").read_bytes(), b"required content")

    def test_live_database_snapshot_includes_committed_wal_data(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            source = root / "live"
            (source / "libraries").mkdir(parents=True)
            config = {"libraries": [{"id": "test", "name": "Test"}], "current_library_id": "test"}
            (source / "app-config.json").write_text(json.dumps(config), encoding="utf-8")
            conn = sqlite3.connect(source / "libraries/test.db")
            try:
                conn.execute("PRAGMA journal_mode=WAL")
                conn.execute("CREATE TABLE persons(id INTEGER PRIMARY KEY, name TEXT)")
                conn.execute("INSERT INTO persons VALUES(7, 'Preserved person')")
                conn.commit()
                manifest = {"files": [], "libraries": []}
                output = root / "snapshot"
                recovery.snapshot_data(source, output, manifest)
                with closing(sqlite3.connect(output / "app-data/libraries/test.db")) as restored:
                    self.assertEqual(restored.execute("SELECT * FROM persons").fetchall(), [(7, "Preserved person")])
                saved = json.loads((output / "app-data/app-config.json").read_text())
                self.assertIsNone(saved["db_storage_dir"])
                self.assertIsNone(saved["thumbnail_cache_dir"])
                self.assertEqual(manifest["libraries"][0]["counts"]["persons"], 1)
            finally:
                conn.close()


if __name__ == "__main__":
    unittest.main()
