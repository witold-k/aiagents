#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Check the historical OpenAMIP interval signature and cross-scope type identity."""

import argparse
import json
from pathlib import Path
import subprocess
import tempfile
import tomllib


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("batch", type=Path)
    parser.add_argument("--expect-old-api", action="store_true")
    args = parser.parse_args()
    report = json.loads((args.batch / "manifest.json").read_bytes())
    library = (args.batch / report["cargo_crate"]["path"]).resolve()
    cargo = tomllib.loads((library / "Cargo.toml").read_text())
    key, entry = next((key, entry) for key, entry in report["messages"].items()
                      if entry["names"] == ["a"] and entry["scopes"]["wire"]["artifact"])
    if (library / "generation.json").is_file():
        scopes = json.loads((library / "generation.json").read_bytes())["scopes"]
        names = {scope["scope"]: name for name, scope in scopes.items() if scope["entity"] == key}
    else:
        names = {scope: "messages::" + item["artifact"]["module"]
                 for scope, item in entry["scopes"].items() if item["artifact"]}

    with tempfile.TemporaryDirectory(dir=Path.cwd()) as temp:
        consumer = Path(temp)
        (consumer / "src").mkdir()
        (consumer / "Cargo.toml").write_text(
            '[workspace]\n[package]\nname = "interval_api_check"\nversion = "0.0.0"\nedition = "2024"\n'
            f'[dependencies]\nprotocol = {{ package = {json.dumps(cargo["package"]["name"])}, '
            f'path = {json.dumps(str(library))} }}\n'
        )
        source = consumer / "src/lib.rs"
        frame = "protocol::" + names["text_frame_codec"]
        behavior = "protocol::" + names["wire"]
        checks = [
            ("required outgoing field", f"pub fn interval(m: &{frame}::Message) -> &{frame}::Integer {{ m.alive_interval() }}"),
            ("directional type identity", f"pub fn same(m: {frame}::Message) -> {behavior}::Message {{ m }}"),
        ]
        for label, check in checks:
            source.write_text(check + "\n")
            result = subprocess.run(["cargo", "check", "--offline"], cwd=consumer, capture_output=True, text=True)
            if args.expect_old_api:
                assert result.returncode and "error[E0308]" in result.stderr, result.stderr
                print(f"{label} rejected by baseline with a type mismatch")
            else:
                assert result.returncode == 0, result.stderr
                print(f"{label} passed")


if __name__ == "__main__":
    main()
