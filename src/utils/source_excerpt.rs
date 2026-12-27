// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 Witold Kaminski

use std::fmt::Write as _;
use std::path::Path;

/// Render a bounded excerpt around a zero-based line index.
pub(crate) fn source_excerpt(path: &Path, source: &str, center: usize) -> String {
    const MAX_LINES: usize = 48;
    const MAX_LINE_BYTES: usize = 150;

    let total = source.lines().count();
    let start = center
        .min(total.saturating_sub(1))
        .saturating_sub(MAX_LINES / 2);
    let end = (start + MAX_LINES).min(total);
    let mut output = format!(
        "=== SOURCE EXCERPT: {} (lines {}..{}, total {total}) ===\n",
        path.display(),
        if total == 0 { 0 } else { start + 1 },
        end,
    );
    for (index, line) in source.lines().enumerate().take(end).skip(start) {
        let boundary = line.floor_char_boundary(MAX_LINE_BYTES.min(line.len()));
        let omitted = if boundary < line.len() {
            " [line truncated]"
        } else {
            ""
        };
        let _ = writeln!(output, "{:>6}: {}{omitted}", index + 1, &line[..boundary]);
    }
    if start > 0 || end < total {
        output.push_str("Excerpt truncated. Use load_file_part to read a specific range.\n");
    }
    output
}
