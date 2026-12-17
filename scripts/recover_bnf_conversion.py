#!/usr/bin/env python3
"""Recover verified dropped opening quotes in fenced BNF from its source PDF."""

import argparse
import hashlib
from io import BytesIO
import json
from collections import Counter, defaultdict
from pathlib import Path
import re

PRODUCTION = re.compile(r"^\s*(<[^<>\n]+>)\s*::=")
FENCE = re.compile(r"^ {0,3}(`{3,}|~{3,})([^\r\n]*)")


def label(line):
    match = PRODUCTION.match(line)
    return match[1] if match else None


def adjacent_rules(lines):
    for index in range(1, len(lines)):
        previous, current = lines[index - 1].strip(), lines[index].strip()
        if label(previous) and label(current):
            yield index, previous, current


def fenced_blocks(lines):
    marker = None
    for index, line in enumerate(lines):
        match = FENCE.match(line)
        if not match:
            continue
        fence, info = match.groups()
        if marker is None:
            marker, start = fence, index + 1
        elif fence[0] == marker[0] and len(fence) >= len(marker) and not info.strip():
            yield start, lines[start:index]
            marker = None


def opening_quote_offset(damaged, original):
    """Require one missing opening quote at the start of an alternative."""
    if len(original) != len(damaged) + 1:
        return None
    positions = [
        index for index, char in enumerate(original)
        if char in "\"'" and original[:index] + original[index + 1:] == damaged
    ]
    if len(positions) != 1:
        return None
    index = positions[0]
    prefix = original[:index].rstrip()
    if not prefix.endswith(("::=", "|")):
        return None
    # Match the entire literal alternative, including any escaped characters.
    literal = original[index]
    pattern = re.escape(literal) + r"(?:\\.|[^\\{}])*".format(literal) + re.escape(literal)
    if not re.match(pattern + r"\s*(?:\||$)", original[index:]):
        return None
    return index


def recover(markdown, pages):
    """Return a separate conversion and the mapping of all inserted bytes."""
    lines = markdown.splitlines(keepends=True)
    offsets = [0]
    for line in lines:
        offsets.append(offsets[-1] + len(line.encode("utf-8")))
    source_rules = defaultdict(list)
    for page, page_text in enumerate(pages, 1):
        for index, previous, current in adjacent_rules(page_text.splitlines()):
            source_rules[(previous, label(current))].append((page, index + 1, current))
    candidates = [
        (start + index, previous, current)
        for start, block in fenced_blocks(lines)
        for index, previous, current in adjacent_rules(block)
    ]
    occurrences = Counter((previous, label(current)) for _, previous, current in candidates)
    edits = []
    for index, previous, current in candidates:
        key = (previous, label(current))
        matches = source_rules[key]
        if len(matches) != 1 or occurrences[key] != 1:
            continue
        page, source_line, original = matches[0]
        insertion = opening_quote_offset(current, original)
        if insertion is None:
            continue
        line = lines[index]
        column = len(line) - len(line.lstrip()) + insertion
        byte = offsets[index] + len(line[:column].encode("utf-8"))
        edits.append({
            "markdown_line": index + 1,
            "original_byte_offset": byte,
            "recovered_byte_offset": byte + len(edits),
            "pdf_page": page,
            "pdf_extracted_line": source_line,
            "anchor": previous,
            "converted_production": current,
            "publisher_production": original,
        })
        lines[index] = line[:column] + original[insertion] + line[column:]
    return "".join(lines), edits


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("markdown", type=Path)
    parser.add_argument("pdf", type=Path)
    parser.add_argument("output_directory", type=Path)
    parser.add_argument("--source-url")
    args = parser.parse_args()
    from pypdf import PdfReader, __version__

    markdown = args.markdown.read_bytes()
    pdf = args.pdf.read_bytes()

    pages = (page.extract_text() for page in PdfReader(BytesIO(pdf)).pages)
    recovered, edits = recover(markdown.decode("utf-8"), pages)
    if not edits:
        parser.exit(1, "No uniquely mapped opening quote loss was established.\n")
    output = recovered.encode("utf-8")
    args.output_directory.mkdir()
    (args.output_directory / args.markdown.name).write_bytes(output)
    provenance = {
        "publisher_url": args.source_url,
        "pdf_sha256": hashlib.sha256(pdf).hexdigest(),
        "markdown_sha256": hashlib.sha256(markdown).hexdigest(),
        "recovered_sha256": hashlib.sha256(output).hexdigest(),
        "extractor": f"pypdf {__version__}",
        "edits": edits,
    }
    (args.output_directory / "conversion-provenance.json").write_text(
        json.dumps(provenance, indent=2) + "\n", encoding="utf-8"
    )


if __name__ == "__main__":
    main()
