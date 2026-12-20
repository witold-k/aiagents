#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Exercise concurrent standalone crate publication and ownership using a saved master."""

import argparse
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import subprocess

from typed_rust_codegen import inventory, manifest


def qualify(tool, master, message, work):
    work.mkdir(parents=True, exist_ok=False)
    project = work / "existing-project"
    (project / "src").mkdir(parents=True)
    (project / "Cargo.toml").write_text(
        '[workspace]\n[package]\nname = "owner_fixture"\nversion = "1.0.0"\nedition = "2024"\n'
    )
    (project / "src/lib.rs").write_text("pub const RETAINED: bool = true;\n")
    (project / "notes.txt").write_text("user-owned notes\n")
    original = inventory(project)

    def publish(name, directory=project):
        command = [tool, "--generate-from-json", master, "--message", message, "--output", directory]
        with (work / f"{name}.log").open("wb") as log:
            return subprocess.run(command, stdout=log, stderr=subprocess.STDOUT).returncode

    with ThreadPoolExecutor(max_workers=2) as pool:
        assert list(pool.map(publish, ["writer-one", "writer-two"])) == [0, 0]
    report = manifest(project)
    assert report["cargo_crate"]["status"] == "integration_tests_passed", report["cargo_crate"]
    crate = project / report["cargo_crate"]["path"]
    assert list(project.glob("crate_*")) == [crate]
    before = inventory(project)
    assert publish("repeat") == 0 and before == inventory(project)

    # A user edit to an already published package cannot become active under
    # the old package identity. The real Cargo input must survive regeneration.
    cargo = crate / "Cargo.toml"
    edited = cargo.read_bytes() + b"\n# local edit\n"
    cargo.write_bytes(edited)
    edited_exit = publish("edited")
    failed = manifest(project)
    assert failed["cargo_crate"]["status"] == "qualification_failed"
    assert failed["counts"]["generated_artifacts"] == 0 and "path" not in failed["cargo_crate"]
    assert cargo.read_bytes() == edited
    after = inventory(project)
    assert all(after.get(name) == digest for name, digest in original.items())

    foreign = work / "foreign"
    foreign.mkdir()
    (foreign / "manifest.json").write_text('{"kind":"user-data"}\n')
    retained = inventory(foreign)
    assert publish("foreign", foreign) != 0 and inventory(foreign) == retained
    return {"package": crate.name, "verified_scopes": report["counts"]["independently_verified_scopes"],
            "repeated_file_count": len(before), "preserved_user_files": sorted(original),
            "edited_package": failed["cargo_crate"]["status"], "edited_exit": edited_exit, "active_after_edit": 0}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("tool", type=Path)
    parser.add_argument("master", type=Path)
    parser.add_argument("message", help="Case-sensitive name or ID with at least one verified scope")
    parser.add_argument("output", type=Path, help="New directory for the isolated fixtures and logs")
    args = parser.parse_args()
    print(json.dumps(qualify(args.tool.resolve(), args.master.resolve(), args.message, args.output), indent=2))
