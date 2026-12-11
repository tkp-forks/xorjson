# Performance

The benchmarks in `benchmarks/test_json.py` serialize and deserialize four
documents with xorjson, `orjson`, and the standard library's `json`:

- `twitter.json` and `github.json`: API responses with many short strings
- `citm_catalog.json`: deeply nested objects
- `canada.json`: a GeoJSON document made mostly of floats

`json.dumps` is called through a wrapper that encodes its `str` output to UTF-8 so
that every library returns `bytes`.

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
