# SPDX-License-Identifier: MPL-2.0

import subprocess
import sys

import pytest

# Each scenario runs in a child process so that a crash fails the test instead of
# killing the test runner. The child serializes a container whose re-entrant callback
# (default, tzinfo.utcoffset, a property, or a type-classification probe) mutates or
# clears the very container being serialized. Before the fix this read freed memory.


def _run(code):
    result = subprocess.run(
        [sys.executable, "-c", code],
        capture_output=True,
        text=True,
        timeout=60,
        check=False,
    )
    assert result.returncode == 0, result.stdout + result.stderr
    return result.stdout


def test_default_clears_outer_list():
    stdout = _run(
        """
import xorjson

a = [object(), 1, 2, 3]

def default(obj):
    a.clear()
    return 1

print(xorjson.dumps(a, default=default), flush=True)
"""
    )
    assert stdout == "b'[1,1,2,3]'\n"


def test_default_clears_outer_list_nested():
    stdout = _run(
        """
import xorjson

outer = [[object(), 1, 2, 3]]

def default(obj):
    outer.clear()
    return 1

print(xorjson.dumps(outer, default=default), flush=True)
"""
    )
    assert stdout == "b'[[1,1,2,3]]'\n"


def test_default_clears_dict():
    stdout = _run(
        """
import xorjson

d = {"a": [object(), 1], "b": 2}

def default(obj):
    d.clear()
    return 1

print(xorjson.dumps(d, default=default), flush=True)
"""
    )
    assert stdout == 'b\'{"a":[1,1],"b":2}\'\n'


def test_default_deletes_sorted_dict_value():
    stdout = _run(
        """
import xorjson

items = {"a": object(), "b": int("12345678901234567890")}

def default(obj):
    items.pop("b")
    return None

print(xorjson.dumps(items, default=default, option=xorjson.OPT_SORT_KEYS), flush=True)
"""
    )
    assert stdout == 'b\'{"a":null,"b":12345678901234567890}\'\n'


def test_default_clears_list_subclass():
    stdout = _run(
        """
import xorjson

class L(list):
    pass

a = L([object(), 1, 2, 3])

def default(obj):
    a.clear()
    return 1

print(xorjson.dumps(a, default=default), flush=True)
"""
    )
    assert stdout == "b'[1,1,2,3]'\n"


def test_default_clears_dict_subclass():
    stdout = _run(
        """
import xorjson

class D(dict):
    pass

d = D({"a": [object(), 1], "b": 2})

def default(obj):
    d.clear()
    return 1

print(xorjson.dumps(d, default=default), flush=True)
"""
    )
    assert stdout == 'b\'{"a":[1,1],"b":2}\'\n'


def test_default_clears_then_raises():
    stdout = _run(
        """
import xorjson

outer = [object()]

def default(obj):
    outer.clear()
    raise ValueError("boom")

try:
    xorjson.dumps(outer, default=default)
except xorjson.JSONEncodeError:
    print("ok", flush=True)
else:
    raise AssertionError("expected JSONEncodeError")
"""
    )
    assert stdout == "ok\n"


def test_default_drops_last_reference_and_raises():
    stdout = _run(
        """
import xorjson

class Victim:
    pass

items = [Victim()]

def default(obj):
    items.clear()
    del obj
    raise ValueError("boom")

try:
    xorjson.dumps(items, default=default)
except xorjson.JSONEncodeError:
    print("ok", flush=True)
else:
    raise AssertionError("expected JSONEncodeError")
"""
    )
    assert stdout == "ok\n"


def test_tzinfo_utcoffset_clears_outer_list():
    stdout = _run(
        """
import datetime

import xorjson

outer = []

class TZ(datetime.tzinfo):
    def utcoffset(self, dt):
        outer.clear()
        return datetime.timedelta(0)
    def dst(self, dt):
        return None
    def tzname(self, dt):
        return "X"

dt = datetime.datetime(2020, 1, 1, tzinfo=TZ())
outer[:] = [dt, 1, 2, 3]
print(xorjson.dumps(outer), flush=True)
"""
    )
    assert stdout == "b'[\"2020-01-01T00:00:00+00:00\",1,2,3]'\n"


def test_typedict_eq_collision_clears_outer_list():
    stdout = _run(
        """
import xorjson

outer = []

class K:
    def __hash__(self):
        return hash("__dataclass_fields__")
    def __eq__(self, other):
        outer.clear()
        return False

X = type("X", (), {K(): 1})
outer.append(X())
try:
    xorjson.dumps(outer)
except xorjson.JSONEncodeError:
    print("ok", flush=True)
else:
    raise AssertionError("expected JSONEncodeError")
"""
    )
    assert stdout == "ok\n"


def test_default_clears_dict_with_enum_key():
    stdout = _run(
        """
import enum

import xorjson

d = {}

class E(enum.Enum):
    A = "a"

def default(obj):
    d.clear()
    return 1

d[E.A] = [object(), 1]
print(xorjson.dumps(d, option=xorjson.OPT_NON_STR_KEYS, default=default), flush=True)
"""
    )
    assert stdout == "b'{\"a\":[1,1]}'\n"


def test_dataclass_field_getter_clears_fields():
    stdout = _run(
        """
import dataclasses

import xorjson

fields = {}

@dataclasses.dataclass(slots=True)
class Item:
    value: int = 42

    def __getattr__(self, name):
        if name.startswith("field_"):
            fields.clear()
            return 42
        raise AttributeError(name)

Item.__dataclass_fields__ = fields
field = dataclasses.field()
field._field_type = dataclasses._FIELD
fields["field_x"] = field

print(xorjson.dumps(Item()), flush=True)
"""
    )
    assert stdout == "b'{\"field_x\":42}'\n"


@pytest.mark.skipif(sys.implementation.name != "cpython", reason="requires CPython dataclass internals")
def test_dataclass_field_name_stays_alive():
    stdout = _run(
        """
import dataclasses
import weakref

import xorjson

class Key(str):
    pass

fields = {}
seen = []
sentinel = object()

@dataclasses.dataclass(slots=True)
class Item:
    value: int = 42

    def __getattr__(self, name):
        if name.startswith("field_"):
            fields.clear()
            return sentinel
        raise AttributeError(name)

Item.__dataclass_fields__ = fields
key = Key("field_" + "x" * 200)
weak = weakref.ref(key)
field = dataclasses.field()
field._field_type = dataclasses._FIELD
fields[key] = field
del key

def default(obj):
    seen.append(weak() is not None)
    return 42

result = xorjson.dumps(Item(), default=default)
assert seen == [True], seen
assert result == b'{"field_' + b"x" * 200 + b'":42}'
print("ok", flush=True)
"""
    )
    assert stdout == "ok\n"


def test_nested_callback_preserves_unwritten_siblings():
    _run(
        """
import xorjson

for option in (0, xorjson.OPT_INDENT_2, xorjson.OPT_ENSURE_ASCII | xorjson.OPT_INDENT_2):
    row = {"before": 1, "value": object(), "after": "ü"}
    outer = {"data": [0, row, 2], "end": 3}
    expected = xorjson.dumps({"data": [0, {"before": 1, "value": [42], "after": "ü"}, 2], "end": 3}, option=option)
    calls = []

    def default(obj):
        calls.append(1)
        row.clear()
        outer["data"].clear()
        outer.clear()
        return [42]

    assert xorjson.dumps(outer, default=default, option=option) == expected
    assert calls == [1]
"""
    )


def test_dataclass_getter_clears_multiple_fields():
    _run(
        """
import dataclasses
import xorjson

@dataclasses.dataclass(slots=True)
class Item:
    a: int
    b: int

    def __getattribute__(self, name):
        if name == "a":
            Item.__dataclass_fields__.clear()
        return object.__getattribute__(self, name)

assert xorjson.dumps(Item(1, 2)) == b'{"a":1,"b":2}'
"""
    )


def test_dataclass_getter_returns_fresh_fields():
    _run(
        """
import dataclasses
import xorjson

@dataclasses.dataclass(slots=True)
class Item:
    a: int

    def __getattribute__(self, name):
        if name == "__dataclass_fields__":
            return Item.__dataclass_fields__.copy()
        return object.__getattribute__(self, name)

assert xorjson.dumps(Item(1)) == b'{"a":1}'
"""
    )


def test_dataclass_invalid_fields_raise_encode_error():
    _run(
        """
import dataclasses
import xorjson

@dataclasses.dataclass(slots=True)
class Item:
    a: int

    def __getattribute__(self, name):
        if name == "__dataclass_fields__":
            if fields is None:
                raise ValueError("missing fields")
            return fields
        return object.__getattribute__(self, name)

for fields in (None, [], {"a": object()}):
    try:
        xorjson.dumps(Item(1))
    except xorjson.JSONEncodeError:
        pass
    else:
        raise AssertionError("expected JSONEncodeError")
"""
    )


def test_non_str_key_getter_clears_dict():
    _run(
        """
import enum
import xorjson

class Key(enum.Enum):
    A = 1

    @property
    def value(self):
        data.clear()
        return "a"

data = {Key.A: 1, 2: 3}
assert xorjson.dumps(data, option=xorjson.OPT_NON_STR_KEYS) == b'{"a":1,"2":3}'
"""
    )


def test_dataclass_default_clears_attributes():
    _run(
        """
import dataclasses
import xorjson

@dataclasses.dataclass
class Item:
    a: object
    _private: int
    b: str

item = Item(object(), 0, "item" * 10)

def default(obj):
    item.__dict__.clear()
    return None

assert xorjson.dumps(item, default=default) == b'{"a":null,"b":"' + b'item' * 10 + b'"}'
"""
    )


def test_default_shrinks_list_and_returns_another_mutating_container():
    _run(
        """
import xorjson

first, second = object(), object()
outer = [0, first] + [str(i) for i in range(1000)]
inner = [second, 2]
expected = xorjson.dumps([0, [1, 2], *outer[2:]])

def default(obj):
    if obj is first:
        del outer[2:]
        return inner
    assert obj is second
    inner.clear()
    return 1

assert xorjson.dumps(outer, default=default) == expected
assert outer == [0, first] and inner == []
"""
    )


def test_callback_releases_pending_items_on_error():
    _run(
        """
import gc
import weakref
import xorjson

class Item:
    pass

outer = [(0, object(), Item()), {"later": Item()}]
refs = [weakref.ref(outer[0][2]), weakref.ref(outer[1]["later"])]

def default(obj):
    outer.clear()
    raise ValueError("stop")

try:
    xorjson.dumps(outer, default=default)
except xorjson.JSONEncodeError as exc:
    assert isinstance(exc.__cause__, ValueError)
else:
    raise AssertionError("expected JSONEncodeError")
gc.collect()
assert all(ref() is None for ref in refs)
"""
    )


def test_repeated_callbacks_resume_sibling_containers():
    _run(
        """
import xorjson

for option in (0, xorjson.OPT_INDENT_2, xorjson.OPT_ENSURE_ASCII | xorjson.OPT_INDENT_2):
    rows = [{"key": [object(), "ü" * i], "tail": i} for i in range(128)]
    expected = [{"key": [i, "ü" * i], "tail": i} for i in range(len(rows))]
    remaining = iter(rows)

    def default(obj):
        row = next(remaining)
        index = row["tail"]
        row["key"].clear()
        row.clear()
        return index

    assert xorjson.dumps(rows, default=default, option=option) == xorjson.dumps(expected, option=option)
    assert not any(rows)
"""
    )
