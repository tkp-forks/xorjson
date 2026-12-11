# Questions

## Will it deserialize to dataclasses, UUIDs, decimals, etc or support object_hook?

No. This requires a schema specifying what types are expected and how to handle
errors. Data validation libraries a level above this one address it.

## Will it serialize to `str`?

No. `bytes` is the correct type for a serialized blob.

## Will it support NDJSON or JSONL?

No. Split the input on newlines and call `loads()` on each line, or call `dumps()`
with `OPT_APPEND_NEWLINE` for each record when writing.

## Will it support JSON5 or RJSON?

No, it supports RFC 8259.

## How do I depend on xorjson in a Rust project?

xorjson is only shipped as a Python module. The project should depend on `xorjson`
in its own Python requirements and should obtain pointers to functions and objects
using the normal `PyImport_*` APIs.
