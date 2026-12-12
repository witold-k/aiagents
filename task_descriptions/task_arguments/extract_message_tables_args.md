-a <input.md|input.txt>
    Required: one UTF-8 document path inside the current project.
    Writes JSON specifications to <input_stem>_messages-json/ beside the input.
    Uses the sibling -unverified directory when review findings remain.
    By default completes document semantics and generates ready Rust scopes in generated/.
    --document-wide DIRECTORY: override the output directory.
    --extract-only: run extraction only.
    --no-codegen: complete semantics without publishing Rust.
    --reviewed-only: restrict generation to reviewed facts.
