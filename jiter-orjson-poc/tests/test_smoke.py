import dataclasses
import json

import pytest

import jiter_orjson_poc as candidate


def test_options_and_duplicate_keys():
    option = candidate.OPT_NON_STR_KEYS | candidate.OPT_INDENT_2 | candidate.OPT_APPEND_NEWLINE
    assert candidate.dumps({"1": True, 1: False}, option=option) == (
        b'{\n  "1": true,\n  "1": false\n}\n'
    )


def test_round_trip_and_error_type():
    assert candidate.loads(memoryview(b'{"value": 42}')) == {"value": 42}
    with pytest.raises(json.JSONDecodeError):
        candidate.loads(b"{")


def test_fragment_and_default():
    assert candidate.dumps([object()], default=lambda _: candidate.Fragment(b'"a"')) == b'["a"]'


def test_deep_mixed_parse():
    depth = 220
    value = candidate.loads(b'[{"x":' * depth + b'42' + b'}]' * depth)
    for _ in range(depth):
        value = value[0]["x"]
    assert value == 42


def test_non_slotted_dataclass_uses_instance_attributes():
    @dataclasses.dataclass
    class Record:
        x: int
        unset: int = dataclasses.field(init=False)

        def __post_init__(self):
            self.extra = 2
            self._private = 3

    assert candidate.dumps(Record(1)) == b'{"x":1,"extra":2}'
