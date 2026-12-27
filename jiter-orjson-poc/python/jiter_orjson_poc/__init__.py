import dataclasses
import datetime as dt
import enum
import json
import math
import re
import uuid

from ._native import parse as _parse
from ._native import render as _render

__version__ = "0.1.0"

OPT_INDENT_2 = 1
OPT_NAIVE_UTC = 2
OPT_NON_STR_KEYS = 4
OPT_OMIT_MICROSECONDS = 8
OPT_SERIALIZE_NUMPY = 16
OPT_SORT_KEYS = 32
OPT_STRICT_INTEGER = 64
OPT_UTC_Z = 128
OPT_PASSTHROUGH_SUBCLASS = 256
OPT_PASSTHROUGH_DATETIME = 512
OPT_APPEND_NEWLINE = 1024
OPT_PASSTHROUGH_DATACLASS = 2048
OPT_SERIALIZE_DATACLASS = 0
OPT_SERIALIZE_UUID = 0

__all__ = [
    "__version__", "Fragment", "JSONDecodeError", "JSONEncodeError", "dumps", "loads",
    "OPT_INDENT_2", "OPT_NAIVE_UTC", "OPT_NON_STR_KEYS", "OPT_OMIT_MICROSECONDS",
    "OPT_SERIALIZE_NUMPY", "OPT_SORT_KEYS", "OPT_STRICT_INTEGER", "OPT_UTC_Z",
    "OPT_PASSTHROUGH_SUBCLASS", "OPT_PASSTHROUGH_DATETIME", "OPT_APPEND_NEWLINE",
    "OPT_PASSTHROUGH_DATACLASS", "OPT_SERIALIZE_DATACLASS", "OPT_SERIALIZE_UUID",
]


class JSONDecodeError(json.JSONDecodeError):
    pass


JSONEncodeError = TypeError


class Fragment:
    __slots__ = ("_value",)

    def __init__(self, value, /):
        object.__setattr__(self, "_value", value)

    def __setattr__(self, name, value):
        raise AttributeError(name)

    def __delattr__(self, name):
        raise AttributeError(name)


_DATETIME_TYPES = (dt.datetime, dt.date, dt.time)
_INT_MIN = -(1 << 63)
_INT_MAX = (1 << 64) - 1
_MAX_DEPTH = 255
_NUMERIC_CHECK = re.compile(rb"[0-9]{19}|[eE][+-]?[0-9]{3}")
_FROZENDICT = getattr(__import__("builtins"), "frozendict", None)
_EMPTY_OBJECT = ([], None)
_SUBNANOSECOND_UNITS = {"ps": "picoseconds", "fs": "femtoseconds", "as": "attoseconds"}


def _datetime(value, option):
    kind = type(value)
    if kind is dt.date:
        return value.isoformat()
    precision = "seconds" if option & OPT_OMIT_MICROSECONDS else "auto"
    if kind is dt.time:
        if value.tzinfo is not None:
            raise TypeError("datetime.time must not have tzinfo set")
        return value.isoformat(timespec=precision)
    local = value.replace(tzinfo=None).isoformat(timespec=precision)
    try:
        zone = value.tzinfo
        if hasattr(zone, "normalize"):
            offset = zone.normalize(value).utcoffset()
        else:
            offset = value.utcoffset()
    except Exception as exc:
        raise TypeError("unsupported datetime timezone") from exc
    if offset is None:
        if not option & OPT_NAIVE_UTC:
            return local
        offset = dt.timedelta(0)
    seconds = offset.total_seconds()
    if seconds == 0 and option & OPT_UTC_Z:
        return local + "Z"
    minutes = int((abs(seconds) + 30) // 60)
    return f"{local}{'-' if seconds < 0 else '+'}{minutes // 60:02}:{minutes % 60:02}"


def _integer(value, option):
    value = int.__int__(value)
    if not _INT_MIN <= value <= _INT_MAX:
        raise TypeError("Integer exceeds 64-bit range")
    if option & OPT_STRICT_INTEGER and abs(value) >= 1 << 53:
        raise TypeError("Integer exceeds 53-bit range")
    return value


def _key(value, option):
    if isinstance(value, str):
        return str.__str__(value)
    if not option & OPT_NON_STR_KEYS:
        raise TypeError("Dict key must be str")
    kind = type(value)
    if value is None:
        return "null"
    if kind is bool:
        return "true" if value else "false"
    if isinstance(value, enum.Enum):
        return _key(value.value, option)
    if isinstance(value, int):
        return str(_integer(value, 0))
    if kind is float:
        return _render(value, False, False).decode("ascii")
    if kind in _DATETIME_TYPES:
        return _datetime(value, option)
    if kind is uuid.UUID:
        return str(value)
    raise TypeError("Dict key must a type serializable with OPT_NON_STR_KEYS")


def _numpy_datetime(value, option, np):
    if np.isnat(value):
        raise TypeError("numpy.datetime64 NaT is not supported")
    unit, _ = np.datetime_data(value.dtype)
    if unit not in {"Y", "M", "W", "D", "h", "m", "s", "ms", "us", "ns"}:
        name = _SUBNANOSECOND_UNITS.get(unit, unit)
        raise TypeError(f"unsupported numpy.datetime64 unit: {name}")
    try:
        timestamp = dt.datetime.fromisoformat(np.datetime_as_string(value, unit="us"))
    except ValueError as exc:
        raise TypeError("unsupported numpy.datetime64 value") from exc
    return _datetime(timestamp, option)


class _Normalize:
    def __init__(self, option, default):
        self.option = option
        self.default = default
        self.np = None
        if option & OPT_SERIALIZE_NUMPY:
            try:
                import numpy
            except ImportError:
                pass
            else:
                self.np = numpy

    def numpy(self, value, depth):
        np = self.np
        if type(value) is np.ndarray:
            if not value.flags.c_contiguous or not value.ndim:
                raise TypeError("numpy array is not C contiguous; use ndarray.tolist() in default")
            if not value.dtype.isnative:
                raise TypeError("numpy array is not native-endianness")
            if value.dtype.kind not in "biufM" or value.dtype.kind == "f" and value.itemsize > 8:
                raise TypeError("unsupported datatype in numpy array")
            if depth + value.ndim >= _MAX_DEPTH:
                raise TypeError("Recursion limit reached")
            if value.dtype.kind != "M" and not (value.dtype.kind == "f" and value.itemsize < 8):
                return value.tolist()
            return [self.numpy(item, depth + 1) for item in value]
        if type(value) is np.datetime64:
            return _numpy_datetime(value, self.option, np)
        if type(value) in (np.float16, np.float32):
            return (float(value),)
        if isinstance(value, np.generic) and value.dtype.kind in "biuf" and value.itemsize <= 8:
            return value.item()
        raise TypeError(f"Type is not JSON serializable: {type(value).__name__}")

    def object(self, items, depth, defaults):
        entries = [(_key(key, self.option), value) for key, value in items]
        if self.option & OPT_SORT_KEYS:
            entries.sort(key=lambda entry: entry[0])
        return ([(key, self.value(value, depth + 1, defaults)) for key, value in entries], None)

    def dataclass(self, value, depth, defaults):
        if hasattr(type(value), "__slots__"):
            items = (
                (field.name, getattr(value, field.name))
                for field in dataclasses.fields(value)
                if not field.name.startswith("_")
            )
        else:
            items = [
                (key, item)
                for key, item in vars(value).items()
                if not key.startswith("_")
            ]
        return ([(key, self.value(item, depth + 1, defaults)) for key, item in items], None)

    def value(self, value, depth=0, defaults=0):
        if depth >= _MAX_DEPTH:
            raise TypeError("Recursion limit reached")
        kind = type(value)
        option = self.option
        if value is None or kind in (bool, float, str):
            return value
        if kind is int:
            return _integer(value, option)
        if kind is Fragment:
            data = value._value
            if type(data) is str:
                try:
                    return data.encode("utf-8")
                except UnicodeEncodeError:
                    raise TypeError("str is not valid UTF-8: surrogates not allowed") from None
            if type(data) is bytes:
                return data
            raise TypeError("orjson.Fragment's content is not of type bytes or str")
        if isinstance(value, enum.Enum):
            return self.value(value.value, depth + 1, defaults)
        subclasses = not option & OPT_PASSTHROUGH_SUBCLASS
        if subclasses and isinstance(value, str):
            return str.__str__(value)
        if subclasses and isinstance(value, int):
            return _integer(value, option)
        if kind is dict or subclasses and isinstance(value, dict):
            if not dict.__len__(value):
                return _EMPTY_OBJECT
            return self.object(dict.items(value), depth, defaults)
        if kind is _FROZENDICT:
            return self.object(value.items(), depth, defaults)
        if kind is list or subclasses and isinstance(value, list):
            return [self.value(item, depth + 1, defaults) for item in list.__iter__(value)]
        if kind is tuple:
            return [self.value(item, depth + 1, defaults) for item in value]
        if kind in _DATETIME_TYPES and not option & OPT_PASSTHROUGH_DATETIME:
            return _datetime(value, option)
        if kind is uuid.UUID:
            return str(value)
        if not option & OPT_PASSTHROUGH_DATACLASS and not isinstance(value, type) and dataclasses.is_dataclass(value):
            return self.dataclass(value, depth, defaults)
        if self.np is not None and isinstance(value, (self.np.ndarray, self.np.generic)):
            try:
                return self.numpy(value, depth)
            except TypeError:
                if self.default is None:
                    raise
        name = f"Type is not JSON serializable: {kind.__name__}"
        if self.default is None:
            raise TypeError(name)
        if defaults >= 255:
            raise TypeError("default serializer exceeds recursion limit")
        try:
            result = self.default(value)
        except BaseException as exc:
            raise TypeError(name) from exc
        return self.value(result, depth, defaults + 1)


def dumps(obj, /, default=None, option=None):
    if option is None:
        option = 0
    if type(option) is not int or not 0 <= option < 4096:
        raise TypeError("Invalid opts")
    try:
        value = _Normalize(option, default).value(obj)
        return _render(value, bool(option & OPT_INDENT_2), bool(option & OPT_APPEND_NEWLINE))
    except RecursionError:
        raise TypeError("Recursion limit reached") from None


def _number(value):
    kind = type(value)
    if kind is int and not _INT_MIN <= value <= _INT_MAX:
        value = float(value)
        kind = float
    if kind is float and not math.isfinite(value):
        raise ValueError("number is infinity when parsed as double")
    return value


def _numbers(value):
    stack = [value]
    while stack:
        node = stack.pop()
        if type(node) is list:
            items = enumerate(node)
        elif type(node) is dict:
            items = node.items()
        else:
            return _number(node)
        for key, item in items:
            if type(item) in (list, dict):
                stack.append(item)
            elif type(item) in (int, float):
                node[key] = _number(item)
    return value


def loads(obj, /):
    try:
        if isinstance(obj, str):
            data = str.encode(obj, "utf-8")
        elif type(obj) in (bytes, bytearray, memoryview):
            if type(obj) is memoryview and not obj.c_contiguous:
                raise JSONDecodeError("Input type memoryview must be a C contiguous buffer", "", 0)
            data = bytes(obj)
        else:
            raise JSONDecodeError("Input must be bytes, bytearray, memoryview, or str", "", 0)
    except UnicodeEncodeError:
        raise JSONDecodeError("str is not valid UTF-8: surrogates not allowed", "", 0) from None
    if not data:
        raise JSONDecodeError("Input is a zero-length, empty document", "", 0)
    try:
        doc = data.decode("utf-8")
    except UnicodeDecodeError:
        raise JSONDecodeError("str is not valid UTF-8: surrogates not allowed", "", 0) from None
    try:
        value = _parse(data)
    except ValueError as exc:
        message, index = exc.args
        pos = len(data[:index].decode("utf-8", errors="ignore"))
        raise JSONDecodeError(message, doc, pos) from None
    if _NUMERIC_CHECK.search(data):
        try:
            value = _numbers(value)
        except (ValueError, OverflowError):
            raise JSONDecodeError("number is infinity when parsed as double", doc, 0) from None
    return value


for _obj in (Fragment, JSONDecodeError, dumps, loads):
    _obj.__module__ = "orjson"
del _obj
