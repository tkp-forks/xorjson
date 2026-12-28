#!/usr/bin/env bash
set -euo pipefail

host=$(rustc -vV | awk '/^host:/ {print $2}')
tools="$(rustc --print sysroot)/lib/rustlib/$host/bin"
extension=$(LLVM_PROFILE_FILE=/dev/null python -I -c 'import xorjson.xorjson as ext; print(ext.__file__)')
profile="$RUNNER_TEMP/xorjson.profdata"
"$tools/llvm-profdata" merge -sparse "$RUNNER_TEMP/xorjson.profraw" -o "$profile"
for source in rust/src/serialize rust/src/deserialize; do
    echo "$source"
    "$tools/llvm-cov" report "$extension" -instr-profile="$profile" -sources "$source" |
        awk '/^TOTAL/ {print "Line coverage:", $10; covered = $8 > $9} END {exit !covered}'
done

counters=$(find target -name '*-yyjson.gcda' -print -quit)
gcov -n "$counters" | awk '
    /yyjson\.c/ {parser = 1; next}
    parser && /^Lines executed:/ {print "yyjson.c", $0; sub(/^Lines executed:/, ""); covered = $0 + 0 > 0; exit}
    END {exit !covered}'
