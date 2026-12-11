# Correctness

The test suite in `xorjson/tests` checks behavior against fixtures from the
[JSONTestSuite](https://github.com/nst/JSONTestSuite) and
[nativejson-benchmark](https://github.com/miloyip/nativejson-benchmark)
repositories. It checks that the library does not crash on the
[Big List of Naughty Strings](https://github.com/minimaxir/big-list-of-naughty-strings),
does not leak memory, and neither crashes on nor accepts invalid UTF-8.

Integration tests in `xorjson/tests/integration` exercise the library in a web
server (gunicorn with forked workers), from many threads, and when imported in
parallel. Run them with `make test-integration` on Linux or macOS.

## Fixes from meteorjson

xorjson includes the memory-safety and correctness fixes from
[meteorjson](https://github.com/trailofbits/meteorjson), with tests for each. They
fix reference-counting errors that could free objects still in use (enum values,
slotted dataclass attributes, timezone callbacks, cached numpy and `Fragment`
types), add bounds checks to the output writer, and handle errors raised during
serialization without crashing. They also parse deeply nested documents
iteratively so a small C stack does not overflow, reject released `memoryview`
input, apply the recursion limit to tuples, and correct numpy `datetime64`
output for unsupported units and for months before 1970.
