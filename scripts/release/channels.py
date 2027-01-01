#!/usr/bin/env python3
"""Rules of the releases (F619 to F621): which version each channel points to.

    channels.py branch <version>      branch the version comes from
    channels.py files                 files a complete version has
    channels.py previous <version>    tag its notes start from, or nothing
    channels.py plan ...              what `promote` has to move, as JSON

The last two read the GitHub releases on the standard input (one JSON array).
No network here: `promote.sh` and `github-release.sh` do the work.
"""

import argparse
import json
import re
import sys
from typing import NamedTuple, Optional

FILES = ("Disvoice-windows-x86_64.zip", "Disvoice-macos-universal.dmg")

NUMBER = r"(0|[1-9][0-9]*)"
VERSION = re.compile(rf"{NUMBER}\.{NUMBER}\.{NUMBER}(?:-beta\.{NUMBER})?")


class Version(NamedTuple):
    """Compares in SemVer order: a beta comes before its stable version."""

    major: int
    minor: int
    patch: int
    is_stable: bool
    beta: int

    def __str__(self) -> str:
        suffix = "" if self.is_stable else f"-beta.{self.beta}"
        return f"{self.major}.{self.minor}.{self.patch}{suffix}"


def parse(text: str) -> Optional[Version]:
    """`X.Y.Z` or `X.Y.Z-beta.N`; nothing else is a version of Disvoice."""
    match = VERSION.fullmatch(text)
    if match is None:
        return None
    major, minor, patch, beta = match.groups()
    return Version(int(major), int(minor), int(patch), beta is None, int(beta or 0))


def published(releases: list) -> dict:
    """Published releases by version. The moving `beta` one is not a version."""
    found = {}
    for release in releases:
        tag = release["tag_name"]
        version = parse(tag[1:]) if tag.startswith("v") else None
        if version is not None and not release["draft"]:
            found[version] = release
    return found


def is_complete(release: dict) -> bool:
    uploaded = {a["name"] for a in release["assets"] if a["state"] == "uploaded"}
    return uploaded.issuperset(FILES)


def previous(version: Version, releases: list) -> Optional[Version]:
    """Previous stable version for a stable one, previous version for a beta."""
    lower = [
        v for v in published(releases)
        if v < version and (v.is_stable or not version.is_stable)
    ]
    return max(lower, default=None)


def target(versions: list, current: Optional[Version]) -> Optional[Version]:
    """Highest version, or nothing when the channel would go back."""
    highest = max(versions, default=None)
    if highest is None or (current is not None and highest < current):
        return None
    return highest


def plan(releases, current_stable, current_beta, assume=None) -> dict:
    """Versions to point `stable` and `beta` to; `None` leaves a channel as is.

    `finish`: the other complete stable versions still marked "pre-release",
    such as a 0.17.1 published after the 0.18.0.
    """
    found = published(releases)
    complete = {v for v, release in found.items() if is_complete(release)}
    if assume is not None:
        complete.add(assume)
    stable = target([v for v in complete if v.is_stable], current_stable)
    finish = [
        v for v in sorted(complete)
        if v.is_stable and v != stable and v in found and found[v]["prerelease"]
    ]
    return {
        "stable": stable and str(stable),
        "beta": (beta := target(list(complete), current_beta)) and str(beta),
        "finish": [str(v) for v in finish],
        "complete": [str(v) for v in sorted(complete)],
    }


def version_argument(text: str) -> Version:
    version = parse(text)
    if version is None:
        raise argparse.ArgumentTypeError(f"not X.Y.Z nor X.Y.Z-beta.N: {text!r}")
    return version


def current_argument(text: str) -> Optional[Version]:
    return version_argument(text) if text else None


def main() -> None:
    parser = argparse.ArgumentParser()
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("files")
    for name in ("branch", "previous"):
        commands.add_parser(name).add_argument("version", type=version_argument)
    planner = commands.add_parser("plan")
    planner.add_argument("--current-stable", type=current_argument, required=True)
    planner.add_argument("--current-beta", type=current_argument, required=True)
    which = planner.add_mutually_exclusive_group(required=True)
    which.add_argument("--expect", type=version_argument)
    which.add_argument("--assume", type=version_argument)
    args = parser.parse_args()

    if args.command == "files":
        print("\n".join(FILES))
    elif args.command == "branch":
        print("stable" if args.version.is_stable else "main")
    elif args.command == "previous":
        found = previous(args.version, json.load(sys.stdin))
        if found is not None:
            print(f"v{found}")
    else:
        result = plan(
            json.load(sys.stdin), args.current_stable, args.current_beta, args.assume
        )
        # Its jobs have succeeded: if it is not there, the list is not up to
        # date or the release was touched, and nothing can be decided.
        if args.expect is not None and str(args.expect) not in result["complete"]:
            sys.exit(f"v{args.expect} is not published with its files: {', '.join(FILES)}")
        print(json.dumps(result))


if __name__ == "__main__":
    main()
