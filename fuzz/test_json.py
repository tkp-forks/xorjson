# SPDX-License-Identifier: MPL-2.0

import json
import sysconfig
from dataclasses import dataclass
from datetime import datetime, timedelta, timezone
from decimal import Decimal
from pathlib import Path
from uuid import UUID

import numpy as np
import pytest
from hypothesis import given, settings, strategies as st
from hypothesis.extra.numpy import array_shapes, arrays

import xorjson

scalars = st.none() | st.booleans() | st.integers(-(2**63), 2**64 - 1) | st.floats(allow_nan=False, allow_infinity=False) | st.text()
documents = st.recursive(scalars, lambda children: st.lists(children) | st.dictionaries(st.text(), children), max_leaves=30)
parsing = Path(__file__).resolve().parents[1] / "xorjson/tests/data/parsing"


@settings(max_examples=1000, deadline=None)
@given(documents, st.booleans(), st.booleans(), st.booleans())
def test_dumps(value, ascii_only, indent, newline):
    option = (xorjson.OPT_ENSURE_ASCII if ascii_only else 0) | (xorjson.OPT_INDENT_2 if indent else 0)
    if newline:
        option |= xorjson.OPT_APPEND_NEWLINE
    encoded = xorjson.dumps(value, option=option)
    assert encoded.endswith(b"\n") == newline
    if ascii_only:
        assert encoded.isascii()
    assert json.loads(encoded) == value
    assert xorjson.loads(encoded) == value


@settings(max_examples=1000, deadline=None)
@given(st.dictionaries(st.text(), documents, max_size=6), st.booleans())
def test_sorted_fragments(value, indent):
    fragments = {key: xorjson.Fragment(json.dumps(item)) for key, item in value.items()}
    option = xorjson.OPT_SORT_KEYS | (xorjson.OPT_INDENT_2 if indent else 0)
    encoded = xorjson.dumps(fragments, option=option)
    assert list(json.loads(encoded)) == sorted(value)
    assert xorjson.loads(encoded) == value


@pytest.mark.parametrize("path", sorted(parsing.glob("[yn]_*.json")), ids=lambda path: path.name)
def test_json_conformance(path):
    # JSONTestSuite labels y_ and n_ are mandatory; i_ is implementation-defined.
    data = path.read_bytes()
    if path.name.startswith("n_"):
        with pytest.raises(xorjson.JSONDecodeError):
            xorjson.loads(data)
    else:
        assert xorjson.loads(data) == json.loads(data)


@settings(max_examples=1000, deadline=None)
@given(documents, st.booleans())
def test_loads_buffers(value, ascii_only):
    text = json.dumps(value, ensure_ascii=ascii_only)
    data = text.encode()
    expected = json.loads(text)
    assert xorjson.loads(text) == expected
    assert xorjson.loads(data) == expected
    with pytest.raises(xorjson.JSONDecodeError):
        xorjson.loads(data + b" null")
    for source in (bytearray(data), memoryview(data)):
        if sysconfig.get_config_var("Py_GIL_DISABLED"):
            with pytest.raises(xorjson.JSONDecodeError):
                xorjson.loads(source)
        else:
            assert xorjson.loads(source) == expected


@settings(max_examples=1000, deadline=None)
@given(st.dictionaries(st.decimals(allow_nan=False, allow_infinity=False, places=3), scalars))
def test_decimal_keys(value: dict[Decimal, object]):
    encoded = xorjson.dumps(value, option=xorjson.OPT_NON_STR_KEYS | xorjson.OPT_ENSURE_ASCII)
    assert encoded.isascii()
    assert json.loads(encoded) == {str(key): item for key, item in value.items()}


@settings(max_examples=1000, deadline=None)
@given(st.sampled_from(["?", "i1", "i2", "i4", "i8", "u1", "u2", "u4", "u8", "f2", "f4", "f8"]), st.data(), st.booleans())
def test_numpy_array(dtype, data, indent):
    dtype = np.dtype(dtype)
    elements = st.floats(width=dtype.itemsize * 8, allow_nan=False, allow_infinity=False) if dtype.kind == "f" else None
    value = data.draw(arrays(dtype, array_shapes(max_dims=3, max_side=5), elements=elements))
    option = xorjson.OPT_SERIALIZE_NUMPY | (xorjson.OPT_INDENT_2 if indent else 0)
    encoded = xorjson.dumps((value, value.flat[0]), option=option)
    array, scalar = json.loads(encoded)
    # Shortest float16/32 decimals round-trip at the original precision.
    if dtype.kind == "f":
        np.testing.assert_array_equal(np.asarray(array, dtype=dtype), value)
        assert dtype.type(scalar) == value.flat[0]
    else:
        assert array == value.tolist()
        assert scalar == value.flat[0].item()


@dataclass
class Event:
    id: UUID
    timestamp: datetime


@settings(max_examples=1000, deadline=None)
@given(st.uuids(), st.datetimes(), st.integers(-720, 840), st.booleans())
def test_event(identifier, timestamp, minutes, indent):
    timestamp = timestamp.replace(tzinfo=timezone(timedelta(minutes=minutes)))
    event = Event(identifier, timestamp)
    option = xorjson.OPT_INDENT_2 if indent else 0
    expected = {"id": str(identifier), "timestamp": timestamp.isoformat()}
    assert json.loads(xorjson.dumps(event, option=option)) == expected
    passthrough = option | xorjson.OPT_PASSTHROUGH_DATACLASS
    assert json.loads(xorjson.dumps(event, default=vars, option=passthrough)) == expected
    keyed = {identifier: (timestamp.date(), timestamp.time()), timestamp: event}
    encoded = xorjson.dumps(keyed, option=option | xorjson.OPT_NON_STR_KEYS | xorjson.OPT_SORT_KEYS)
    assert json.loads(encoded) == {str(identifier): [timestamp.date().isoformat(), timestamp.time().isoformat()], timestamp.isoformat(): expected}


@settings(max_examples=1000, deadline=None)
@given(st.datetimes(), st.sampled_from(["s", "ms", "us"]))
def test_numpy_datetime(timestamp, unit):
    value = np.datetime64(timestamp, unit)
    encoded = xorjson.dumps([value, np.array([value])], option=xorjson.OPT_SERIALIZE_NUMPY)
    expected = value.item().isoformat()
    assert json.loads(encoded) == [expected, [expected]]
