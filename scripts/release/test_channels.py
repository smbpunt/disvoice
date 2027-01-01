"""Rules of the channels (F619, F620): versions, decisions, origin of a tag."""

import os
import subprocess
import tempfile
import unittest
from pathlib import Path

from channels import FILES, parse, plan, previous

HERE = Path(__file__).resolve().parent


def release(version, files=FILES, prerelease=True, draft=False, state="uploaded"):
    return {"tag_name": f"v{version}", "draft": draft, "prerelease": prerelease,
            "assets": [{"name": name, "state": state} for name in files]}


def decide(releases, stable=None, beta=None, **options):
    result = plan(releases, stable and parse(stable), beta and parse(beta), **options)
    return result["stable"], result["beta"]


class Versions(unittest.TestCase):
    def test_semver_order(self):
        ordered = ["0.9.0", "0.17.0-beta.1", "0.17.0-beta.2", "0.17.0-beta.10", "0.17.0",
                   "0.17.1", "0.18.0-beta.1", "0.18.0", "1.0.0-beta.1", "1.0.0"]
        self.assertEqual(sorted(reversed(ordered), key=parse), ordered)
        self.assertEqual([str(parse(text)) for text in ordered], ordered)

    def test_only_beta_suffixes_are_versions(self):
        for text in ("0.17", "v0.17.0", "0.17.0-rc.1", "0.17.0-beta", "0.17.0-beta1",
                     "0.17.0-beta.01", "00.17.0", "0.17.0+1", "0.17.0-beta.1\n", "beta", ""):
            self.assertIsNone(parse(text), text)


class Decisions(unittest.TestCase):
    def test_each_channel_follows_its_highest_version(self):
        table = [
            # published, expected stable, expected beta
            ([], None, None),
            (["0.17.0-beta.1"], None, "0.17.0-beta.1"),
            (["0.17.0-beta.2", "0.17.0-beta.10"], None, "0.17.0-beta.10"),
            (["0.17.0-beta.2", "0.17.0"], "0.17.0", "0.17.0"),
            (["0.17.0", "0.18.0-beta.1"], "0.17.0", "0.18.0-beta.1"),
            (["0.17.0", "0.18.0-beta.1", "0.17.1"], "0.17.1", "0.18.0-beta.1"),
            (["0.17.0", "0.18.0", "0.17.1"], "0.18.0", "0.18.0"),
        ]
        for versions, stable, beta in table:
            releases = [release(version) for version in versions]
            self.assertEqual(decide(releases), (stable, beta), versions)
            # The same job again, once the channels have moved.
            self.assertEqual(decide(releases, stable, beta), (stable, beta), versions)

    def test_an_incomplete_version_neither_moves_nor_blocks_a_channel(self):
        incomplete = [
            release("0.17.1", files=FILES[:1]),
            release("0.18.0", files=FILES[1:]),
            release("0.18.1", state="starter"),
            release("0.18.2", draft=True),
            release("0.18.3", files=["Disvoice-0.18.3-macos-universal.dmg"]),
        ]
        self.assertEqual(decide(incomplete), (None, None))
        self.assertEqual(decide([release("0.17.0"), *incomplete]), ("0.17.0", "0.17.0"))
        self.assertEqual(decide([*incomplete, release("0.19.0")]), ("0.19.0", "0.19.0"))

    def test_a_channel_never_goes_back(self):
        # 0.18.0-beta.2 was withdrawn: `beta` stays there, `stable` still moves.
        releases = [release("0.17.1"), release("0.18.0-beta.1")]
        self.assertEqual(decide(releases, "0.17.0", "0.18.0-beta.2"), ("0.17.1", None))

    def test_other_tags_are_ignored(self):
        moving = {**release("x"), "tag_name": "beta"}
        other = release("9.0.0-rc.1")
        self.assertEqual(decide([moving, other, release("0.17.0")]), ("0.17.0", "0.17.0"))

    def test_a_late_lower_stable_version_is_finished(self):
        releases = [release("0.18.0", prerelease=False), release("0.17.1"),
                    release("0.17.0", prerelease=False), release("0.17.2", files=[]),
                    release("0.18.0-beta.1")]
        self.assertEqual(plan(releases, parse("0.18.0"), None)["finish"], ["0.17.1"])

    def test_dry_run_assumes_the_version_complete(self):
        releases = [release("0.17.0"), release("0.17.1", files=[])]
        self.assertEqual(decide(releases, assume=parse("0.17.1")), ("0.17.1", "0.17.1"))
        self.assertEqual(decide(releases, assume=parse("0.18.0-beta.1")), ("0.17.0", "0.18.0-beta.1"))

    def test_notes_start_from_the_previous_version_of_the_same_kind(self):
        versions = ["0.17.0-beta.1", "0.17.0-beta.2", "0.17.0", "0.17.1", "0.18.0-beta.1", "0.18.0"]
        releases = [{**release("x"), "tag_name": "beta"}, *map(release, versions)]
        table = {"0.17.0-beta.1": None, "0.17.0-beta.2": "0.17.0-beta.1", "0.17.0": None,
                 "0.17.1": "0.17.0", "0.18.0-beta.1": "0.17.1", "0.18.0": "0.17.1",
                 "0.17.2": "0.17.1", "0.18.1-beta.1": "0.18.0"}
        for version, expected in table.items():
            found = previous(parse(version), releases)
            self.assertEqual(found and str(found), expected, version)


class Origin(unittest.TestCase):
    """`check-origin.sh` on a real repository."""

    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.repo = folder.name
        self.git("init", "--quiet")
        self.released = self.commit("released")
        self.git("update-ref", "refs/remotes/origin/stable", self.released)
        self.ahead = self.commit("ahead")
        self.git("update-ref", "refs/remotes/origin/main", self.ahead)
        self.elsewhere = self.commit("elsewhere")

    def git(self, *args):
        identity = ["-c", "user.name=test", "-c", "user.email=test@localhost",
                    "-c", "commit.gpgsign=false", "-c", "core.hooksPath=/dev/null"]
        done = subprocess.run(["git", *identity, *args], cwd=self.repo, check=True,
                              capture_output=True, text=True)
        return done.stdout.strip()

    def commit(self, message):
        self.git("commit", "--quiet", "--allow-empty", "--message", message)
        return self.git("rev-parse", "HEAD")

    def accepted(self, version, commit):
        done = subprocess.run([HERE / "check-origin.sh", version, commit], cwd=self.repo,
                              capture_output=True, env=dict(os.environ))
        return done.returncode == 0

    def test_a_stable_version_comes_from_stable(self):
        self.assertTrue(self.accepted("0.17.0", self.released))
        self.assertFalse(self.accepted("0.17.0", self.ahead))
        self.git("update-ref", "-d", "refs/remotes/origin/stable")
        self.assertFalse(self.accepted("0.17.0", self.released))

    def test_a_beta_comes_from_main(self):
        self.assertTrue(self.accepted("0.17.0-beta.1", self.ahead))
        self.assertFalse(self.accepted("0.17.0-beta.1", self.elsewhere))

    def test_another_suffix_is_refused(self):
        self.assertFalse(self.accepted("0.17.0-rc.1", self.ahead))


if __name__ == "__main__":
    unittest.main()
