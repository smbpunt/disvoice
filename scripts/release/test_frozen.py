"""`check-frozen.sh` and `freeze.sh` on a real repository (F626, F632)."""

import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
MESSAGES = "crates/protocol/tests/frozen/0.17/messages.json"
FILE = "crates/server/tests/frozen/0.17/disvoice.toml"


class Frozen(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.repo = Path(folder.name)
        self.git("init", "--quiet", "--initial-branch", "main")
        self.write(MESSAGES, "messages")
        self.write(FILE, "file")
        self.commit("0.17.0")
        self.git("tag", "v0.17.0")

    def git(self, *args):
        identity = ["-c", "user.name=test", "-c", "user.email=test@localhost",
                    "-c", "commit.gpgsign=false", "-c", "tag.gpgsign=false",
                    "-c", "core.hooksPath=/dev/null"]
        subprocess.run(["git", *identity, *args], cwd=self.repo, check=True, capture_output=True)

    def write(self, path, text):
        path = self.repo / path
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)

    def commit(self, message):
        self.git("add", ".")
        self.git("commit", "--quiet", "--message", message)

    def refusal(self):
        """What the check says, or nothing if it accepts."""
        done = subprocess.run([HERE / "check-frozen.sh"], cwd=self.repo, capture_output=True,
                              text=True)
        return done.stderr if done.returncode else ""

    def test_a_published_file_never_changes(self):
        for path in (MESSAGES, FILE):
            self.assertEqual(self.refusal(), "")
            before = (self.repo / path).read_text()
            self.write(path, "other")
            self.assertIn(path, self.refusal())
            self.commit("changed")
            self.assertIn(path, self.refusal())
            (self.repo / path).unlink()
            self.assertIn(path, self.refusal())
            self.write(path, before)

    def test_a_file_moved_is_a_file_gone(self):
        self.git("mv", "crates/protocol/tests/frozen/0.17", "crates/protocol/tests/frozen/0.18")
        self.assertIn(MESSAGES, self.refusal())

    def test_what_is_added_changes_until_its_own_stable(self):
        added = MESSAGES.replace("0.17", "0.18")
        self.write(added, "messages")
        self.commit("0.18.0-beta.1")
        self.git("tag", "v0.18.0-beta.1")
        self.write(added, "other messages")
        self.assertEqual(self.refusal(), "")
        self.commit("0.18.0")
        self.git("tag", "v0.18.0")
        self.write(added, "messages")
        self.assertIn(added, self.refusal())

    def test_a_fix_does_not_have_the_files_of_a_later_version(self):
        self.git("checkout", "--quiet", "-b", "later")
        self.write(MESSAGES.replace("0.17", "0.18"), "messages")
        self.commit("0.18.0")
        self.git("tag", "v0.18.0")
        self.git("checkout", "--quiet", "main")
        self.assertEqual(self.refusal(), "")

    def test_a_short_history_is_refused(self):
        self.write("other", "text")
        self.commit("other")
        copy = self.repo / "copy"
        self.git("clone", "--quiet", "--depth", "1", f"file://{self.repo}", str(copy))
        done = subprocess.run([HERE / "check-frozen.sh"], cwd=copy, capture_output=True)
        self.assertNotEqual(done.returncode, 0)

    def test_only_an_unpublished_version_is_frozen(self):
        """With a `cargo` that only writes what it is asked."""
        scripts = self.repo / "scripts"
        scripts.mkdir()
        shutil.copy(HERE.parent / "freeze.sh", scripts)
        self.write("tools/cargo", '#!/bin/sh\necho "$FREEZE $*" >> asked\n')
        (self.repo / "tools/cargo").chmod(0o755)
        env = {**os.environ, "PATH": f"{self.repo}/tools:{os.environ['PATH']}"}

        def freeze(*args):
            done = subprocess.run([scripts / "freeze.sh", *args], cwd=self.repo, env=env,
                                  capture_output=True)
            return done.returncode == 0

        for refused in ("0.17", "0.17.0", "v0.18", "0.18.0-beta.1", "../0.18", ""):
            self.assertFalse(freeze(refused), refused)
        self.assertFalse(freeze())
        self.assertFalse((self.repo / "asked").exists())
        self.assertTrue(freeze("0.18"))
        self.assertTrue(freeze("0.17.1"))
        asked = (self.repo / "asked").read_text().splitlines()
        self.assertEqual([line.split()[0] for line in asked], ["0.18", "0.18", "0.17.1", "0.17.1"])


if __name__ == "__main__":
    unittest.main()
