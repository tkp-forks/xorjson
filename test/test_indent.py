# SPDX-License-Identifier: MPL-2.0
# Copyright ijl (2020-2025)

import datetime
import json

import xorjson

from .util import needs_data, read_fixture_obj


@needs_data
class TestIndentedOutput:
    def test_equivalent(self):
        """
        OPT_INDENT_2 is equivalent to indent=2
        """
        obj = {"a": "b", "c": {"d": True}, "e": [1, 2]}
        assert xorjson.dumps(obj, option=xorjson.OPT_INDENT_2) == json.dumps(
            obj,
            indent=2,
        ).encode("utf-8")

    def test_sort(self):
        obj = {"b": 1, "a": 2}
        assert (
            xorjson.dumps(obj, option=xorjson.OPT_INDENT_2 | xorjson.OPT_SORT_KEYS)
            == b'{\n  "a": 2,\n  "b": 1\n}'
        )

    def test_non_str(self):
        obj = {1: 1, "a": 2}
        assert (
            xorjson.dumps(obj, option=xorjson.OPT_INDENT_2 | xorjson.OPT_NON_STR_KEYS)
            == b'{\n  "1": 1,\n  "a": 2\n}'
        )

    def test_options(self):
        obj = {
            1: 1,
            "b": True,
            "a": datetime.datetime(1970, 1, 1),
        }
        assert (
            xorjson.dumps(
                obj,
                option=xorjson.OPT_INDENT_2
                | xorjson.OPT_SORT_KEYS
                | xorjson.OPT_NON_STR_KEYS
                | xorjson.OPT_NAIVE_UTC,
            )
            == b'{\n  "1": 1,\n  "a": "1970-01-01T00:00:00+00:00",\n  "b": true\n}'
        )

    def test_empty(self):
        obj = [{}, [[[]]], {"key": []}]
        ref = b'[\n  {},\n  [\n    [\n      []\n    ]\n  ],\n  {\n    "key": []\n  }\n]'
        assert xorjson.dumps(obj, option=xorjson.OPT_INDENT_2) == ref

    def test_list_max(self):
        fixture = b"".join(
            (b"".join(b"[" for _ in range(254)), b"".join(b"]" for _ in range(254))),
        )
        obj = xorjson.loads(fixture)
        serialized = xorjson.dumps(
            obj,
            option=xorjson.OPT_INDENT_2,
        )
        assert xorjson.loads(serialized) == obj

    def test_dict_max(self):
        fixture = {"key": None}
        target = fixture
        for _ in range(253):
            target["key"] = {"key": None}  # type:ignore
            target = target["key"]  # type: ignore

        serialized = xorjson.dumps(
            fixture,
            option=xorjson.OPT_INDENT_2,
        )
        assert xorjson.loads(serialized) == fixture

    def test_twitter_pretty(self):
        """
        twitter.json pretty
        """
        obj = read_fixture_obj("twitter.json.xz")
        assert xorjson.dumps(obj, option=xorjson.OPT_INDENT_2) == json.dumps(
            obj,
            indent=2,
            ensure_ascii=False,
        ).encode("utf-8")

    def test_github_pretty(self):
        """
        github.json pretty
        """
        obj = read_fixture_obj("github.json.xz")
        assert xorjson.dumps(obj, option=xorjson.OPT_INDENT_2) == json.dumps(
            obj,
            indent=2,
            ensure_ascii=False,
        ).encode("utf-8")

    def test_canada_pretty(self):
        """
        canada.json pretty
        """
        obj = read_fixture_obj("canada.json.xz")
        assert xorjson.dumps(obj, option=xorjson.OPT_INDENT_2) == json.dumps(
            obj,
            indent=2,
            ensure_ascii=False,
        ).encode("utf-8")

    def test_citm_catalog_pretty(self):
        """
        citm_catalog.json pretty
        """
        obj = read_fixture_obj("citm_catalog.json.xz")
        assert xorjson.dumps(obj, option=xorjson.OPT_INDENT_2) == json.dumps(
            obj,
            indent=2,
            ensure_ascii=False,
        ).encode("utf-8")
