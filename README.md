# xorjson

Fast, correct Python JSON library supporting dataclasses, datetimes, and numpy

[![Build Status](https://github.com/tkp-forks/xorjson/actions/workflows/build.yaml/badge.svg?branch=main&event=push)](https://github.com/tkp-forks/xorjson/actions/workflows/build.yaml)
[![codecov](https://codecov.io/gh/tkp-forks/xorjson/branch/main/graph/badge.svg)](https://codecov.io/gh/tkp-forks/xorjson)
[![License](https://img.shields.io/github/license/tkp-forks/xorjson)](https://github.com/tkp-forks/xorjson)
[![PyPI](https://img.shields.io/pypi/v/xorjson.svg)](https://pypi.python.org/pypi/xorjson)

## Overview

`xorjson` is a hard fork of [`orjson`](https://github.com/ijl/orjson). It keeps the
`orjson` API under the `xorjson` module name, so most code can switch by changing
the import. The fork differs from `orjson` in these ways:

- `OPT_NON_STR_KEYS` serializes keys of unrecognized types with `str()` instead of
  raising `JSONEncodeError` ([ijl/orjson#454](https://github.com/ijl/orjson/pull/454)).
- It includes the memory-safety and correctness fixes from
  [`meteorjson`](https://github.com/trailofbits/meteorjson).
- Wheels cover fewer platforms: Linux x86_64 and aarch64, macOS arm64, and Windows
  x64, for CPython 3.11 through 3.14 and free-threaded 3.14t.

`xorjson.dumps()` serializes `dataclass`, `datetime`, `numpy`, and `UUID` instances
natively, has a `default` parameter for serializing arbitrary types, and has flags
that control the output. `xorjson.loads()` is strictly compliant with UTF-8 and
RFC 8259. Reading and writing files, line-delimited JSON, and similar formats are
not part of the library.

## Install

```bash
pip install xorjson
```

## Quickstart

```python
>>> import xorjson, datetime, numpy
>>> data = {
    "type": "job",
    "created_at": datetime.datetime(1970, 1, 1),
    "status": "🆗",
    "payload": numpy.array([[1, 2], [3, 4]]),
}
>>> xorjson.dumps(data, option=xorjson.OPT_NAIVE_UTC | xorjson.OPT_SERIALIZE_NUMPY)
b'{"type":"job","created_at":"1970-01-01T00:00:00+00:00","status":"\xf0\x9f\x86\x97","payload":[[1,2],[3,4]]}'
>>> xorjson.loads(_)
{'type': 'job', 'created_at': '1970-01-01T00:00:00+00:00', 'status': '🆗', 'payload': [[1, 2], [3, 4]]}
```

## Documentation

- [Serialize](docs/src/serialize.md): `dumps()`, `default`, options, and `Fragment`
- [Deserialize](docs/src/deserialize.md): `loads()`
- [Types](docs/src/types.md): how each supported type is serialized
- [Migrating](docs/src/migrating.md): moving from `json` or `orjson`
- [Performance](docs/src/performance.md): benchmarks against `json` and `orjson`
- [Correctness](docs/src/correctness.md): what the test suite covers
- [Building from source](docs/src/building.md)
- [Questions](docs/src/questions.md)

## License

`xorjson` is derived from `orjson`, which was written by ijl (<ijl@mailbox.org>),
copyright 2018 - 2026. Some source files are available under the Mozilla Public
License 2.0 ([LICENSE-MPL-2.0](LICENSE-MPL-2.0)) and others under your choice of
the Apache 2 license ([LICENSE-APACHE](LICENSE-APACHE)) or the MIT license
([LICENSE-MIT](LICENSE-MIT)). The [CHANGELOG](https://github.com/tkp-forks/xorjson/blob/main/CHANGELOG.md) covers `orjson`
releases up to the fork.

> [!NOTE]
> This library was generated using [copier](https://copier.readthedocs.io/en/stable/) from the [Base Python Project Template repository](https://github.com/python-project-templates/base).
