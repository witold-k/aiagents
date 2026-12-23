#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Compare archived IR publication and justify every additional owned source fact."""
import argparse
import json
from pathlib import Path

from reliable_ir_boundary import compare
from source_driven_checkpoints import compare_records

if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=Path)
    parser.add_argument("candidate", type=Path)
    args = parser.parse_args()
    print(json.dumps(compare(args.baseline, args.candidate, compare_records), indent=2))
