"""`promote.sh` and `github-release.sh` against fake `gh` and `docker` (F619, F621)."""

import json
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

from channels import FILES

HERE = Path(__file__).resolve().parent
WINDOWS, MACOS = FILES
IMAGES = [f"docker.io/smbpunt/disvoice-{name}" for name in ("server", "music")]


class Publication(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name)
        for tool in ("gh", "docker"):
            (self.folder / tool).symlink_to(HERE / "fake_tools.py")
        self.write({"images": {}, "releases": [], "refs": {}, "latest": None,
                    "next_id": 0, "log": []})

    def read(self):
        return json.loads((self.folder / "state.json").read_text())

    def write(self, state):
        (self.folder / "state.json").write_text(json.dumps(state))

    def run_script(self, script, *args, **fake):
        env = {**os.environ, **fake, "GITHUB_REPOSITORY": "owner/repo",
               "FAKE_STATE": str(self.folder / "state.json"),
               "PATH": f"{self.folder}:{os.environ['PATH']}"}
        env.pop("GITHUB_STEP_SUMMARY", None)
        return subprocess.run([HERE / script, *args], env=env, capture_output=True, text=True)

    def succeed(self, script, *args, **fake):
        done = self.run_script(script, *args, **fake)
        self.assertEqual(done.returncode, 0, done.stderr)
        return done.stdout

    def file(self, name, version):
        path = self.folder / "dist" / name
        path.parent.mkdir(exist_ok=True)
        path.write_text(f"{name} {version}")
        return path

    def publish(self, version, files=FILES):
        """What the jobs before `promote` do."""
        state = self.read()
        for image in IMAGES:
            state["images"][f"{image}:{version}"] = version
        state["refs"][f"v{version}"] = f"commit-{version}"
        self.write(state)
        windows = [self.file(WINDOWS, version)] if WINDOWS in files else []
        self.succeed("github-release.sh", "create", version, *windows)
        if MACOS in files:
            self.succeed("github-release.sh", "add", version, self.file(MACOS, version))

    def release(self, tag):
        return next(r for r in self.read()["releases"] if r["tag_name"] == tag)

    def assert_channels(self, stable, beta):
        state = self.read()
        for image in IMAGES:
            for tag, version in (("stable", stable), ("latest", stable), ("beta", beta)):
                self.assertEqual(state["images"].get(f"{image}:{tag}"), version, tag)
        self.assertEqual(state["latest"], stable and f"v{stable}")
        if stable:
            self.assertFalse(self.release(f"v{stable}")["prerelease"])
        moving = self.release("beta")
        self.assertTrue(moving["prerelease"])
        self.assertIn(beta, moving["name"])
        self.assertIn(f"/v{beta})", moving["body"])
        self.assertEqual({a["name"]: a["content"] for a in moving["assets"]},
                         {name: f"{name} {beta}" for name in FILES})
        self.assertEqual(state["refs"]["beta"], f"commit-{beta}")

    def test_a_beta_then_a_stable_then_the_next_beta(self):
        self.publish("0.17.0-beta.1")
        self.succeed("promote.sh", "0.17.0-beta.1")
        self.assert_channels(None, "0.17.0-beta.1")
        self.publish("0.17.0")
        self.assertTrue(self.release("v0.17.0")["prerelease"])
        self.succeed("promote.sh", "0.17.0")
        self.assert_channels("0.17.0", "0.17.0")
        self.publish("0.18.0-beta.1")
        self.succeed("promote.sh", "0.18.0-beta.1")
        self.assert_channels("0.17.0", "0.18.0-beta.1")
        # Fix of the stable version, then an old job run again.
        self.publish("0.17.1")
        self.succeed("promote.sh", "0.17.1")
        self.succeed("promote.sh", "0.17.0-beta.1")
        self.assert_channels("0.17.1", "0.18.0-beta.1")

    def test_a_late_fix_of_an_older_stable_version_is_not_the_latest(self):
        for version in ("0.18.0", "0.17.1"):
            self.publish(version)
            self.succeed("promote.sh", version)
        self.assert_channels("0.18.0", "0.18.0")
        self.assertFalse(self.release("v0.17.1")["prerelease"])

    def test_stopped_anywhere_then_run_again_it_ends_right(self):
        self.publish("0.17.0-beta.1")
        self.succeed("promote.sh", "0.17.0-beta.1")
        self.publish("0.17.0")
        before = self.read()
        before["log"] = []
        self.write(before)
        self.succeed("promote.sh", "0.17.0")
        changes = self.read()["log"]
        self.assertGreater(len(changes), 10)
        for step in range(1, len(changes) + 1):
            with self.subTest(stopped_before=changes[step - 1]):
                self.write(before)
                stopped = self.run_script("promote.sh", "0.17.0", FAKE_STOP_AT=str(step))
                self.assertNotEqual(stopped.returncode, 0)
                self.assertEqual(len(self.read()["log"]), step - 1)
                self.succeed("promote.sh", "0.17.0")
                self.assert_channels("0.17.0", "0.17.0")

    def test_a_file_of_beta_is_missing_only_between_two_requests(self):
        for version in ("0.17.0-beta.1", "0.17.0-beta.2"):
            self.publish(version)
            self.succeed("promote.sh", version)
        log = self.read()["log"]
        for name in FILES:
            deleted = log.index(f"delete {name} of beta")
            self.assertEqual(log[deleted + 1], f"rename next-{name} to {name}")

    def test_run_again_it_leaves_the_files_of_beta_alone(self):
        self.publish("0.17.0-beta.1")
        self.succeed("promote.sh", "0.17.0-beta.1")
        before = self.release("beta")["assets"]
        self.succeed("promote.sh", "0.17.0-beta.1")
        self.assertEqual(self.release("beta")["assets"], before)

    def test_a_version_without_its_dmg_moves_nothing(self):
        self.publish("0.17.0-beta.1", files=[WINDOWS])
        before = self.read()
        self.assertNotEqual(self.run_script("promote.sh", "0.17.0-beta.1").returncode, 0)
        self.assertEqual(self.read(), before)
        # The next one is not blocked.
        self.publish("0.17.0-beta.2")
        self.succeed("promote.sh", "0.17.0-beta.2")
        self.assert_channels(None, "0.17.0-beta.2")

    def test_a_missing_image_moves_nothing(self):
        self.publish("0.17.0")
        state = self.read()
        del state["images"][f"{IMAGES[1]}:0.17.0"]
        self.write(state)
        self.assertNotEqual(self.run_script("promote.sh", "0.17.0").returncode, 0)
        self.assertEqual(self.read(), state)

    def test_an_unreadable_channel_moves_nothing(self):
        self.publish("0.17.0")
        before = self.read()
        done = self.run_script("promote.sh", "0.17.0", FAKE_DOCKER_DOWN="1")
        self.assertNotEqual(done.returncode, 0)
        self.assertEqual(self.read(), before)

    def test_a_refused_git_tag_fails_with_the_command_and_the_right_files(self):
        self.publish("0.17.0-beta.1")
        done = self.run_script("promote.sh", "0.17.0-beta.1", FAKE_REFUSE_TAG="1")
        self.assertNotEqual(done.returncode, 0)
        self.assertIn("commit-0.17.0-beta.1:refs/tags/beta", done.stdout)
        self.assertEqual(len(self.release("beta")["assets"]), 2)

    def test_the_dry_run_says_what_it_would_do_and_moves_nothing(self):
        self.publish("0.17.0")
        self.succeed("promote.sh", "0.17.0")
        before = self.read()
        output = self.succeed("promote.sh", "--dry-run", "0.18.0-beta.1")
        self.assertIn("`stable, latest`: 0.17.0 → 0.17.0", output)
        self.assertIn("`beta`: 0.17.0 → 0.18.0-beta.1", output)
        self.assertEqual(self.read(), before)

    def test_a_release_run_again_only_gets_what_it_lacks(self):
        self.publish("0.17.0-beta.1", files=[])
        self.assertIn("Client Windows non disponible", self.release("v0.17.0-beta.1")["body"])
        self.publish("0.17.0-beta.1")
        release = self.release("v0.17.0-beta.1")
        self.assertNotIn("Client Windows", release["body"])
        self.assertEqual(len(release["assets"]), 2)
        self.succeed("github-release.sh", "add", "0.17.0-beta.1", self.file(MACOS, "rebuilt"))
        self.assertEqual(self.release("v0.17.0-beta.1"), release)

    def test_notes_never_start_from_the_moving_tag(self):
        self.publish("0.17.0-beta.1")
        self.succeed("promote.sh", "0.17.0-beta.1")
        self.publish("0.17.0-beta.2")
        self.publish("0.17.0")
        self.assertFalse(self.release("v0.17.0-beta.1")["generated"])
        self.assertEqual(self.release("v0.17.0-beta.2")["notes_start"], "v0.17.0-beta.1")
        self.assertFalse(self.release("v0.17.0")["generated"])

    def test_a_file_with_another_name_is_refused(self):
        self.publish("0.17.0")
        path = self.file("Disvoice-macos-arm64.dmg", "0.17.0")
        self.assertNotEqual(self.run_script("github-release.sh", "add", "0.17.0", path).returncode, 0)


if __name__ == "__main__":
    unittest.main()
