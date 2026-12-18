-a <input.md|input.txt>
    Required: one UTF-8 document path inside the current project.
    By default completes document semantics, publishes the self-contained JSON master
    beside the input in <input_stem>_messages-json-ir/, and generates ready Rust scopes
    from that master in generated/.
    --document-wide DIRECTORY: override the Rust output directory.
    --no-codegen: complete semantics and publish the JSON master without Rust.
    --reviewed-only: restrict generation to reviewed facts.
    --extract-only: use legacy extraction and assertion publication in
    <input_stem>_messages-json/, with the sibling -unverified directory for drafts.
