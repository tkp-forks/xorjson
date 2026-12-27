# Performance

The benchmarks in `benchmarks/test_json.py` serialize and deserialize four
documents with xorjson, `orjson`, and the standard library's `json`:

- `twitter.json` and `github.json`: API responses with many short strings
- `citm_catalog.json`: deeply nested objects
- `canada.json`: a GeoJSON document made mostly of floats

`json.dumps` is called through a wrapper that encodes its `str` output to UTF-8 so
that every library returns `bytes`.

The container benchmarks cover integer lists, mixed values, small records,
and calls to `default` before or after 5,000 ordinary list or dictionary
entries. Batches of 1,000 rows exercise repeated callbacks with different
numbers of remaining items. These cases use compact UTF-8 output and check
byte equality before timing. The callback returns 42 and leaves the input
unchanged.

## Latest results

The documentation build runs the benchmarks on a GitHub Actions Linux runner.
The table compares each library with `json` on the same document. A ratio below 1
means the library took less time than `json`.

```{benched-comparison} ../../benchmark-results
---
baseline: library=json
metric: median
---
```

Shared CI runners are noisy, so treat small differences between xorjson and
`orjson` as measurement error.

## Running the benchmarks

The benchmarks are ordinary [pytest-benchmark](https://pytest-benchmark.readthedocs.io)
tests run through [benched](https://github.com/1kbgz/benched), which records each
run with the commit, machine, and Python version. From a development install:

```bash
make develop-benchmark
make benchmark
benched compare latest --baseline library=json
```

`make benchmark-quick` runs a shorter pass for smoke testing, and
`make benchmark-report` writes an HTML report for the latest two runs to
`build/benchmarks`. Results are stored in `.benched/results`, which is ignored
by Git.

## Checking for regressions

Run `make benchmark-check` with a release build to compare container dumps
against standard library `json`. CI runs this check on Ubuntu x86-64 with
CPython 3.14. Each sample times 50 calls per library, splitting the `json`
calls evenly before and after the xorjson calls.

The check fails if the median speedup over seven samples falls below the
minimum for any case in `benchmarks/check_dumps.py`. The minimums range from
2× to 4× to allow for variation on shared runners. Free-threaded builds
snapshot containers even without callbacks, so their minimums are capped at
2.5×. Use the benchmark history to investigate smaller changes that stay above
these limits.
