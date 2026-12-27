# SPDX-License-Identifier: MPL-2.0

"""Compare container serialization with compact UTF-8 output from stdlib json."""

import json
import sysconfig
from statistics import median
from timeit import Timer

import xorjson


def _default(_):
    return 42


_marker = object()
_callback = {"default": _default}
_numbers = list(range(5000))
_mapping = {str(i): i for i in _numbers}

# Each entry supplies the input, dumps keyword arguments and minimum speedup.
CASES = {
    "integers": (_numbers, {}, 4.0),
    "negative_integers": ([-i for i in _numbers], {}, 4.0),
    "mixed": ([123, True, "å", 1.2, False, None, {"x": 1}, [0, 2]] * 500, {}, 3.0),
    "records": ([{"a": i, "b": True, "c": "test"} for i in range(1000)], {}, 4.0),
    "list_default_first": ([_marker, *_numbers], _callback, 3.0),
    "list_default_last": ([*_numbers, _marker], _callback, 4.0),
    "dict_default_first": ({"x": _marker, **_mapping}, _callback, 3.0),
    "dict_default_last": ({**_mapping, "x": _marker}, _callback, 3.0),
    "list_pairs": ([[_marker, i] for i in range(1000)], _callback, 2.0),
    "one_field_left": ([{"a": _marker, "b": i} for i in range(1000)], _callback, 2.0),
    "two_fields_left": ([{"a": _marker, "b": i, "c": i} for i in range(1000)], _callback, 2.0),
    "nested_callbacks": ([{"a": [_marker, i], "b": i} for i in range(1000)], _callback, 2.0),
}


def json_dumps(data, **kwargs):
    return json.dumps(data, ensure_ascii=False, separators=(",", ":"), **kwargs).encode("utf-8")


def speedup(data, kwargs):
    stdlib = Timer(lambda: json_dumps(data, **kwargs))
    native = Timer(lambda: xorjson.dumps(data, **kwargs))
    ratios = []
    for _ in range(7):
        # Balance the order within each sample to reduce clock drift.
        reference = stdlib.timeit(number=25)
        elapsed = native.timeit(number=50)
        reference += stdlib.timeit(number=25)
        ratios.append(reference / elapsed)
    return median(ratios)


def main():
    failed = []
    for name, (data, kwargs, minimum) in CASES.items():
        # Free-threaded builds snapshot even the containers without callbacks.
        if sysconfig.get_config_var("Py_GIL_DISABLED"):
            minimum = min(minimum, 2.5)
        if xorjson.dumps(data, **kwargs) != json_dumps(data, **kwargs):
            raise ValueError(f"{name} produced different JSON bytes")
        ratio = speedup(data, kwargs)
        print(f"{name:20} {ratio:.2f}x vs json (minimum {minimum:.1f}x)")
        if ratio < minimum:
            failed.append(name)
    if failed:
        raise SystemExit("Below minimum speedup for " + ", ".join(failed))


if __name__ == "__main__":
    main()
