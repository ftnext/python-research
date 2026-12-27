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


@pytest.mark.parametrize("number", [b"1e400", b"9" * 325])
def test_overflow_is_rejected_before_duplicate_key_overwrite(number):
    with pytest.raises(candidate.JSONDecodeError) as exc:
        candidate.loads(b'{"a":' + number + b',"a":1}')
    assert exc.value.msg == "number is infinity when parsed as double"
    assert exc.value.pos == 5


def test_finite_large_integer_can_be_overwritten():
    assert candidate.loads(b'{"a":' + b"9" * 21 + b',"a":1}') == {"a": 1}


@pytest.mark.parametrize("data", [1, [1]])
def test_non_native_numpy_byteorder_is_not_handled_by_default(data):
    np = pytest.importorskip("numpy")
    value = np.array(data, dtype=np.dtype(np.int32).newbyteorder("S"))
    with pytest.raises(candidate.JSONEncodeError, match="numpy array is not native-endianness"):
        candidate.dumps(
            value, option=candidate.OPT_SERIALIZE_NUMPY, default=lambda _: pytest.fail("default called"),
        )
