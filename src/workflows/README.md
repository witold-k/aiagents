# Workflow ownership

Each task-specific workflow owns its implementation in a separate directory.

- `build/`, `build_lint_test/`, `doc/`, `endless/`, `release_doc/`, `setupbuild/`, and `workspace/` own their respective task implementations.
- `chunked_transform/` owns `ExtractMessageTables`: document/source extraction, message identity and discovery, semantic IR, message formalization, and packet/code generation. Its internal modules remain private where possible.
- `workflow.rs` defines the common workflow interface and result type; `select_workflow.rs` chooses task implementations. Neither is a task workflow.
- `message_semantics` is physically owned by `chunked_transform/`; the root declaration retains its existing public Rust module path for compatibility.

Do **not** import implementation details from another task-specific workflow directory. Put truly generic, task-neutral code in `crate::utils` or the appropriate runtime component. Small one-off helpers can remain local, even when duplicated. The selector may refer to all workflows to instantiate and dispatch them. Keep behavior unchanged during purely structural refactors.
