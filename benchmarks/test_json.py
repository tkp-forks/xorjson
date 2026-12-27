# SPDX-License-Identifier: (Apache-2.0 OR MIT)
# Copyright ijl (2019-2026), Aarni Koskela (2021)

import json
import lzma
from pathlib import Path

import orjson
import pytest

import xorjson
from benchmarks.check_dumps import CASES, json_dumps

DATA_DIR = Path(__file__).parent.parent / "xorjson" / "tests" / "data"

FIXTURES = ("canada.json", "citm_catalog.json", "github.json", "twitter.json")


def _json_dumps(obj):
    return json.dumps(obj).encode("utf-8")


LIBRARIES = {
    "xorjson": (xorjson.dumps, xorjson.loads),
    "orjson": (orjson.dumps, orjson.loads),
    "json": (_json_dumps, json.loads),
}

FIXTURE_BYTES = {name: lzma.decompress((DATA_DIR / f"{name}.xz").read_bytes()) for name in FIXTURES}
FIXTURE_OBJECTS = {name: json.loads(contents) for name, contents in FIXTURE_BYTES.items()}


@pytest.mark.parametrize("library", LIBRARIES)
@pytest.mark.parametrize("fixture", FIXTURES)
def test_dumps(benchmark, fixture, library):
    dumps, _ = LIBRARIES[library]
    data = FIXTURE_OBJECTS[fixture]
    assert json.loads(dumps(data)) == data
    benchmark(dumps, data)


@pytest.mark.parametrize("library", LIBRARIES)
@pytest.mark.parametrize("fixture", CASES)
def test_dumps_containers(benchmark, fixture, library):
    data, kwargs, _ = CASES[fixture]
    dumps = json_dumps if library == "json" else LIBRARIES[library][0]
    assert dumps(data, **kwargs) == json_dumps(data, **kwargs)
    benchmark(dumps, data, **kwargs)


@pytest.mark.parametrize("library", LIBRARIES)
@pytest.mark.parametrize("fixture", FIXTURES)
def test_loads(benchmark, fixture, library):
    _, loads = LIBRARIES[library]
    data = FIXTURE_BYTES[fixture]
    assert loads(data) == json.loads(data)
    benchmark(loads, data)
