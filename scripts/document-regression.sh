#!/usr/bin/env bash
set -euo pipefail

mode=$1
build_dir=$2
document=$3
binary=$4
[[ -x "$binary" ]] || { echo "Run just build-release first: $binary" >&2; exit 2; }
mkdir -p -- "$build_dir"
build_dir=$(realpath -- "$build_dir")
if [[ "$document" = /* ]]; then
    source=$document
else
    source=$build_dir/$document
fi
source=$(realpath -e -- "$source")
[[ -f "$source" && "$source" == *.md ]] || { echo "Expected a Markdown source file" >&2; exit 2; }
name=$(basename -- "$source")
stem=${name%.md}
workspace=$build_dir/$stem.aifix-test
env_file=$build_dir/replayenv.json
env_args=()
if [[ -f "$env_file" ]]; then
    # Validate before moving any workspace. NUL separators preserve literal values.
    env_data=$(mktemp)
    trap 'rm -f -- "$env_data"' EXIT
    jq -e -j '
        if type != "object" then error("Expected an object")
        elif any(to_entries[]; (.key | test("^AIFIX_[A-Z0-9_]+$") | not)
            or (.value | type | IN("string", "number", "boolean") | not)
            or (.value | tostring | explode | index(0) != null))
        then error("Expected AIFIX_* keys and scalar values without NUL")
        else (to_entries[] | .key + "=" + (.value | tostring) + "\u0000"), "" end
    ' "$env_file" >"$env_data"
    mapfile -d '' -t env_args <"$env_data"
    rm -f -- "$env_data"
    trap - EXIT
fi
case "$mode" in
    clean)
        if [[ -e "$workspace" ]]; then
            archive=$(mktemp -d "$build_dir/$stem.aifix-archive.XXXXXXXX")
            mv -- "$workspace" "$archive/workspace"
        fi
        mkdir -- "$workspace"
        cp -- "$source" "$workspace/$name"
        ;;
    replay)
        # Prefer an existing direct extraction; otherwise use the isolated clean workspace.
        if [[ -f "$source" && -f "$(dirname -- "$source")/${stem}_messages.v10.checkpoint.json" ]]; then
            workspace=$(dirname -- "$source")
        fi
        [[ -f "$workspace/$name" ]] && cmp -s -- "$source" "$workspace/$name" || {
            echo "Missing or changed replay source; run rcleantest first" >&2
            exit 1
        }
        [[ -f "$workspace/${stem}_messages.v10.checkpoint.json" ]] || {
            echo "Missing replay checkpoint; run rcleantest first" >&2
            exit 1
        }
        ;;
    *) echo "Unknown mode: $mode" >&2; exit 2 ;;
esac
cd -- "$workspace"
log=$(mktemp -d "$workspace/$mode-log.XXXXXXXX")
echo "Regression logs: $log"
export AIFIX_COVERAGE_AUDIT_JSON="$log/coverage-audit.json"
export AIFIX_EXPORT_PARAMETER_INVENTORY=0 AIFIX_STRUCTURE_LLM_REPLAY=0
export AIFIX_LLM_TABLE_ROLES=1 AIFIX_LLM_STRUCTURE=1
export AIFIX_SEMANTIC_VERIFY=1 AIFIX_ASSERTION_VERIFY=1 AIFIX_RELATION_EXTRACT=1
for assignment in "${env_args[@]}"; do
    export "$assignment"
done
if [[ "$mode" == replay ]]; then
    export AIFIX_IDENTITY_REPLAY=1
else
    export AIFIX_IDENTITY_REPLAY=0
fi
"$binary" -r default -t extract_message_tables -a "$name" 2>&1 | tee "$log/test.log"
