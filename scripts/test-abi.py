"""Run after cargo build --release --manifest-path core/Cargo.toml."""
import ctypes as c
import json
from pathlib import Path
import sys
from tempfile import TemporaryDirectory
import unittest

binary = {"darwin": "libxopc_core.dylib", "win32": "xopc_core.dll"}.get(
    sys.platform, "libxopc_core.so"
)
lib = c.CDLL(str(Path(__file__).resolve().parents[1] / "core/target/release" / binary))
lib.xm_call.argtypes = [c.c_char_p]
lib.xm_call.restype = c.c_void_p
lib.xm_free.argtypes = [c.c_void_p]
lib.xm_free.restype = None


def raw(data):
    ptr = lib.xm_call(data)
    if not ptr:
        raise AssertionError("expected owned JSON response")
    try:
        return json.loads(c.string_at(ptr).decode("utf-8"))
    finally:
        lib.xm_free(ptr)


def call(**fields):
    return raw(json.dumps(fields, ensure_ascii=False).encode())


class MemoryABI(unittest.TestCase):
    def setUp(self):
        tmp = TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name).resolve() / "笔记 库"
        self.root.mkdir()

    def save(self, path, content, original=None):
        return call(op="save", root=str(self.root), path=path,
                    content=content, original=original)

    def load(self):
        return call(op="load", root=str(self.root))["notes"]

    def denied(self, response):
        self.assertEqual(set(response), {"error"})
        self.assertTrue(response["error"])

    def test_search(self):
        self.assertEqual(self.load(), [])
        files = {"根.md": "目标", "20-项目/A/记录.md": "目标 Alpha",
                 "20-项目/B/子目录/记录.MD": "目标 Beta"}
        for name, text in {**files, ".隐藏.md": "", "记录.txt": ""}.items():
            p = self.root / name
            p.parent.mkdir(parents=True, exist_ok=True)
            p.write_bytes(text.encode())
        notes = self.load()
        self.assertEqual({n["path"]: n["content"] for n in notes}, files)
        for query, project, expected in [
            ("目标", "A", ["目标 Alpha"]), ("alpha", None, ["目标 Alpha"]),
            ("", "B", ["目标 Beta"]), ("目标", "", ["目标"]),
            ("记录", None, ["目标 Alpha", "目标 Beta"]), ("Beta", "A", []),
        ]:
            hits = call(op="search", query=query, notes=notes, project=project)["notes"]
            self.assertCountEqual([n["content"] for n in hits], expected)

    def test_edit_and_conflicts(self):
        path = "子目录/记录.md"
        target = self.root / path
        self.assertEqual(self.save(path, "")["note"]["content"], "")
        self.denied(self.save(path, "同名"))
        self.denied(call(op="save", root=str(self.root), path=path, content="缺少原文"))
        text = "---\r\n项目: 示例\r\n---\r\n[[中文]] 🍃\n"
        self.assertEqual(self.save(path, text, "")["note"], self.load()[0])
        self.assertEqual(target.read_bytes(), text.encode())
        target.write_bytes(b"changed")
        self.denied(self.save(path, "我的修改", text))
        self.assertEqual(target.read_bytes(), b"changed")
        target.unlink()
        self.denied(self.save(path, "恢复", text))
        self.assertFalse(target.exists())

    def test_paths(self):
        outside = self.root.parent / "outside.md"
        for path in ["", "../outside.md", str(outside), "a/../../outside.md",
                     ".git/秘密.md", "a.md:other.md", "a.txt"]:
            with self.subTest(path=path):
                self.denied(self.save(path, "禁止"))
        self.assertFalse(outside.exists())
        self.assertEqual(self.load(), [])

    def test_symlink(self):
        outside = self.root.parent / "外部.md"
        outside.write_bytes(b"untouched")
        (self.root / "link.md").symlink_to(outside)
        (self.root / "dir").symlink_to(self.root.parent, target_is_directory=True)
        self.assertEqual(self.load(), [])
        self.denied(self.save("dir/new.md", "禁止"))
        self.denied(self.save("link.md", "禁止", "untouched"))
        self.assertEqual(outside.read_bytes(), b"untouched")
        self.assertFalse((self.root.parent / "new.md").exists())

    def test_errors(self):
        for data in [None, b"{", b"{}", b"\xff"]:
            self.denied(raw(data))
        self.denied(call(op="load", root=str(self.root / "不存在")))
        self.assertEqual(self.load(), [])


if __name__ == "__main__":
    unittest.main()
