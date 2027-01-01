#!/usr/bin/env python3
"""Fake `gh` and `docker` for the tests, over a JSON file (`FAKE_STATE`).

Only the calls the scripts make are known; anything else fails. Each change is
counted: number `FAKE_STOP_AT` fails instead, like a job stopped there.
"""

import hashlib
import json
import os
import re
import sys
from pathlib import Path

STATE = Path(os.environ["FAKE_STATE"])
state = json.loads(STATE.read_text())


def save() -> None:
    STATE.write_text(json.dumps(state))


def change(description: str) -> None:
    """Called just before each change."""
    if len(state["log"]) + 1 == int(os.environ.get("FAKE_STOP_AT", "0")):
        sys.exit(f"stopped before: {description}")
    state["log"].append(description)


def new_asset(path: str) -> dict:
    content = Path(path).read_text()
    state["next_id"] += 1
    return {
        "id": state["next_id"], "name": Path(path).name, "state": "uploaded",
        "digest": "sha256:" + hashlib.sha256(content.encode()).hexdigest(),
        "content": content,
    }


def release_of(tag: str) -> dict:
    for release in state["releases"]:
        if release["tag_name"] == tag and not release["draft"]:
            return release
    sys.exit(f"release not found: {tag}")


def options(args: list) -> tuple:
    """Splits into positional arguments and options (`--x`, `--x=v`, `--x v`)."""
    alone = {"--prerelease", "--latest", "--clobber", "--verify-tag", "--generate-notes",
             "--paginate", "--slurp", "--silent"}
    positional, named, rest = [], {}, list(args)
    while rest:
        arg = rest.pop(0)
        if not arg.startswith("-"):
            positional.append(arg)
        elif "=" in arg:
            name, value = arg.split("=", 1)
            named[name] = value
        elif arg in alone:
            named[arg] = "true"
        elif arg in ("-f", "-F"):
            key, value = rest.pop(0).split("=", 1)
            named[key] = value
        else:
            named[arg] = rest.pop(0)
    return positional, named


def edit(release: dict, named: dict) -> None:
    if "--prerelease" in named:
        release["prerelease"] = named["--prerelease"] == "true"
    if "--title" in named:
        release["name"] = named["--title"]
    if "--notes" in named:
        release["body"] = named["--notes"]
    if named.get("--latest") == "true":
        assert not release["prerelease"], "a pre-release cannot be the latest"
        state["latest"] = release["tag_name"]


def gh_release(action: str, tag: str, files: list, named: dict) -> None:
    if action == "create":
        assert all(r["tag_name"] != tag for r in state["releases"]), f"{tag} exists"
        change(f"create {tag}")
        state["refs"].setdefault(tag, "head-of-main")
        release = {"tag_name": tag, "draft": False, "prerelease": False, "body": "",
                   "assets": [new_asset(f) for f in files],
                   "notes_start": named.get("--notes-start-tag"),
                   "generated": "--generate-notes" in named}
        edit(release, named)
        state["releases"].append(release)
    elif action == "edit":
        release = release_of(tag)
        change(f"edit {tag}")
        edit(release, named)
    elif action == "upload":
        release = release_of(tag)
        for path in files:
            name = Path(path).name
            if any(a["name"] == name for a in release["assets"]):
                assert "--clobber" in named, f"{name} exists"
                change(f"delete {name} of {tag}")
                release["assets"] = [a for a in release["assets"] if a["name"] != name]
                save()
            change(f"upload {name} to {tag}")
            release["assets"].append(new_asset(path))
    elif action == "download":
        name = named["--pattern"]
        found = [a for a in release_of(tag)["assets"] if a["name"] == name]
        Path(named["--dir"], name).write_text(found[0]["content"])
    else:
        sys.exit(f"unknown: gh release {action}")


def gh_asset(identifier: int, method: str, named: dict) -> None:
    for release in state["releases"]:
        for asset in release["assets"]:
            if asset["id"] != identifier:
                continue
            if method == "DELETE":
                change(f"delete {asset['name']} of {release['tag_name']}")
                release["assets"].remove(asset)
            else:
                assert all(a["name"] != named["name"] for a in release["assets"])
                change(f"rename {asset['name']} to {named['name']}")
                asset["name"] = named["name"]
            return
    sys.exit(f"asset not found: {identifier}")


def gh_api(path: str, named: dict) -> None:
    method = named.get("--method", "GET")
    path = path.removeprefix("repos/owner/repo/")
    if path.startswith("releases?"):
        half = len(state["releases"]) // 2  # two pages
        print(json.dumps([state["releases"][:half], state["releases"][half:]]))
    elif match := re.fullmatch(r"releases/tags/(.+)", path):
        print(json.dumps(release_of(match[1])))
    elif match := re.fullmatch(r"releases/assets/(\d+)", path):
        gh_asset(int(match[1]), method, named)
    elif match := re.fullmatch(r"commits/(.+)", path):
        print(json.dumps({"sha": state["refs"][match[1]]}))
    elif match := re.fullmatch(r"git/ref/tags/(.+)", path):
        print(json.dumps({"object": {"sha": state["refs"][match[1]]}}))
    elif (match := re.fullmatch(r"git/refs/tags/(.+)", path)) and method == "PATCH":
        if os.environ.get("FAKE_REFUSE_TAG"):
            sys.exit("HTTP 403: Resource not accessible by integration")
        assert named["force"] == "true" and match[1] in state["refs"]
        change(f"move tag {match[1]}")
        state["refs"][match[1]] = named["sha"]
    else:
        sys.exit(f"unknown: gh api {method} {path}")


def docker(args: list) -> None:
    assert args[:2] == ["buildx", "imagetools"], args
    action, rest = args[2], args[3:]
    if action == "inspect":
        ref, output = rest[0], rest[2]
        if os.environ.get("FAKE_DOCKER_DOWN"):
            sys.exit("ERROR: failed to do request: 503 Service Unavailable")
        if ref not in state["images"]:
            sys.exit(f"ERROR: {ref}: not found")
        version = state["images"][ref]
        if output == "{{.Manifest.Digest}}":
            print(f"sha256:{version}", end="")
        else:
            labels = {"config": {"Labels": {"org.opencontainers.image.version": version}}}
            print(json.dumps({"linux/amd64": labels, "linux/arm64": labels}))
        return
    assert action == "create", args
    name, version = rest[-1].split("@sha256:")
    assert state["images"][f"{name}:{version}"] == version
    for tag in rest[1:-1:2]:
        assert tag.startswith(f"{name}:")
        change(f"{tag} -> {version}")
        state["images"][tag] = version
        save()


if __name__ == "__main__":
    if Path(sys.argv[0]).name == "docker":
        docker(sys.argv[1:])
    else:
        positional, named = options(sys.argv[1:])
        if positional[0] == "api":
            gh_api(positional[1], named)
        else:
            gh_release(positional[1], positional[2], positional[3:], named)
    save()
