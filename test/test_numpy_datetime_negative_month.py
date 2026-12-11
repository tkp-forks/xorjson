"""Negative NumPy month counts must map to the preceding year."""

import subprocess
import sys

import pytest

from .util import numpy


@pytest.mark.skipif(numpy is None, reason="numpy is not installed")
def test_numpy_datetime_negative_month():
    code = """
import xorjson
import numpy as np

option = xorjson.OPT_SERIALIZE_NUMPY
for month in ("1969-12", "1969-11"):
    expected = ('"' + month + '-01T00:00:00"').encode()
    assert xorjson.dumps(np.datetime64(month, "M"), option=option) == expected
    array = np.array([month], dtype="datetime64[M]")
    assert xorjson.dumps(array, option=option) == b"[" + expected + b"]"
"""
    result = subprocess.run(
        [sys.executable, "-c", code], check=False, capture_output=True, text=True
    )
    assert result.returncode == 0, result.stdout + result.stderr


if __name__ == "__main__":
    test_numpy_datetime_negative_month()
