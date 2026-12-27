use std::{borrow::Cow, collections::TryReserveError};

use jiter::{Jiter, JiterError, JsonErrorType, JsonFormat, JsonWriter, Peek, PythonParse};
use pyo3::exceptions::{PyMemoryError, PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyBool, PyBytes, PyDict, PyFloat, PyInt, PyList, PyString, PyTuple, PyType};

const MAX_PARSE_DEPTH: usize = 1024;
const MAX_WRITE_DEPTH: usize = 255;
const OPT_INDENT_2: u16 = 1;
const OPT_NON_STR_KEYS: u16 = 4;
const OPT_SORT_KEYS: u16 = 32;
const OPT_STRICT_INTEGER: u16 = 64;
const OPT_PASSTHROUGH_SUBCLASS: u16 = 256;
const OPT_APPEND_NEWLINE: u16 = 1024;

fn written(result: Result<(), TryReserveError>) -> PyResult<()> {
    result.map_err(|_| PyMemoryError::new_err("Unable to allocate JSON output"))
}

#[pyfunction]
fn parse<'py>(py: Python<'py>, data: &[u8], check_numbers: bool) -> PyResult<Bound<'py, PyAny>> {
    if check_numbers {
        return parse_iterative(py, data);
    }
    match PythonParse::default().python_parse(py, data) {
        Ok(value) => Ok(value),
        Err(err) if err.error_type == JsonErrorType::RecursionLimitExceeded => {
            parse_iterative(py, data)
        }
        Err(err) => Err(PyValueError::new_err((
            err.error_type.to_string(),
            err.index,
        ))),
    }
}

enum Container<'py> {
    Array(Bound<'py, PyList>),
    Object(Bound<'py, PyDict>, Bound<'py, PyString>),
}

fn parse_error(err: JiterError) -> PyErr {
    PyValueError::new_err((err.error_type.to_string(), err.index))
}

fn parse_number<'py>(
    py: Python<'py>,
    parser: &mut Jiter<'_>,
    peek: Peek,
) -> PyResult<Bound<'py, PyAny>> {
    let index = parser.current_index();
    let overflow = || PyValueError::new_err(("number is infinity when parsed as double", index));
    let value = parser
        .known_number(peek)
        .map_err(parse_error)?
        .into_pyobject(py)?
        .into_any();
    if value.is_instance_of::<PyInt>()
        && (value.extract::<i64>().is_ok() || value.extract::<u64>().is_ok())
    {
        return Ok(value);
    }
    let number: f64 = value.extract().map_err(|_| overflow())?;
    if !number.is_finite() {
        return Err(overflow());
    }
    Ok(PyFloat::new(py, number).into_any())
}

fn parse_iterative<'py>(py: Python<'py>, data: &[u8]) -> PyResult<Bound<'py, PyAny>> {
    let mut parser = Jiter::new(data);
    let mut stack = Vec::new();
    let mut peek = parser.peek().map_err(parse_error)?;
    loop {
        if matches!(peek, Peek::Array | Peek::Object) && stack.len() >= MAX_PARSE_DEPTH {
            return Err(PyValueError::new_err((
                "recursion limit exceeded",
                parser.current_index(),
            )));
        }
        let mut value = match peek {
            Peek::Array => {
                let arr = PyList::empty(py);
                if let Some(next) = parser.known_array().map_err(parse_error)? {
                    stack.push(Container::Array(arr));
                    peek = next;
                    continue;
                }
                arr.into_any()
            }
            Peek::Object => {
                let obj = PyDict::new(py);
                if let Some(key) = parser.known_object().map_err(parse_error)? {
                    stack.push(Container::Object(obj, PyString::new(py, key)));
                    peek = parser.peek().map_err(parse_error)?;
                    continue;
                }
                obj.into_any()
            }
            Peek::Null => {
                parser.known_null().map_err(parse_error)?;
                py.None().into_bound(py)
            }
            Peek::True | Peek::False => {
                let b = parser.known_bool(peek).map_err(parse_error)?;
                PyBool::new(py, b).to_owned().into_any()
            }
            Peek::String => PyString::new(py, parser.known_str().map_err(parse_error)?).into_any(),
            _ if peek.is_num() => parse_number(py, &mut parser, peek)?,
            _ => {
                return Err(PyValueError::new_err((
                    "expected value",
                    parser.current_index(),
                )));
            }
        };

        loop {
            match stack.last_mut() {
                Some(Container::Array(arr)) => {
                    arr.append(value)?;
                    if let Some(next) = parser.array_step().map_err(parse_error)? {
                        peek = next;
                        break;
                    }
                }
                Some(Container::Object(obj, key)) => {
                    obj.set_item(&*key, value)?;
                    if let Some(next_key) = parser.next_key().map_err(parse_error)? {
                        *key = PyString::new(py, next_key);
                        peek = parser.peek().map_err(parse_error)?;
                        break;
                    }
                }
                None => {
                    parser.finish().map_err(parse_error)?;
                    return Ok(value);
                }
            }
            value = match stack.pop().expect("current container exists") {
                Container::Array(arr) => arr.into_any(),
                Container::Object(obj, _) => obj.into_any(),
            };
        }
    }
}

fn utf8<'a>(value: &'a Bound<'_, PyString>) -> PyResult<&'a str> {
    value
        .to_str()
        .map_err(|_| PyTypeError::new_err("str is not valid UTF-8: surrogates not allowed"))
}

enum Integer {
    Unsigned(u64),
    Signed(i64),
}

impl Integer {
    fn read(value: &Bound<'_, PyInt>, strict: bool) -> PyResult<Self> {
        let range_error = || PyTypeError::new_err("Integer exceeds 64-bit range");
        let (integer, magnitude) = if let Ok(n) = value.extract::<u64>() {
            (Self::Unsigned(n), n)
        } else {
            let n = value.extract::<i64>().map_err(|_| range_error())?;
            (Self::Signed(n), n.unsigned_abs())
        };
        if strict && magnitude >= 1 << 53 {
            return Err(PyTypeError::new_err("Integer exceeds 53-bit range"));
        }
        Ok(integer)
    }

    fn write<F: JsonFormat>(self, writer: &mut JsonWriter<'_, F>) -> PyResult<()> {
        written(match self {
            Self::Unsigned(n) => writer.write_u64(n),
            Self::Signed(n) => writer.write_i64(n),
        })
    }
}

struct Direct<'a, 'py> {
    option: u16,
    normalize: &'a Bound<'py, PyAny>,
    special_key: &'a Bound<'py, PyAny>,
    enum_type: &'a Bound<'py, PyType>,
}

impl<'py> Direct<'_, 'py> {
    fn has(&self, flag: u16) -> bool {
        self.option & flag != 0
    }

    fn key<'a>(&self, key: &'a Bound<'py, PyAny>) -> PyResult<Cow<'a, str>> {
        if let Ok(key) = key.cast::<PyString>() {
            return Ok(Cow::Borrowed(utf8(key)?));
        }
        if !self.has(OPT_NON_STR_KEYS) {
            return Err(PyTypeError::new_err("Dict key must be str"));
        }
        if key.is_none() {
            return Ok(Cow::Borrowed("null"));
        }
        if let Ok(key) = key.cast_exact::<PyBool>() {
            return Ok(Cow::Borrowed(if key.is_true() { "true" } else { "false" }));
        }
        if let Ok(key) = key.cast_exact::<PyFloat>() {
            let mut bytes = Vec::new();
            let mut writer = JsonWriter::new(&mut bytes);
            written(writer.write_f64(key.value()))?;
            writer.finish();
            return Ok(Cow::Owned(
                String::from_utf8(bytes).expect("JSON number is ASCII"),
            ));
        }
        if let Ok(integer) = key.cast::<PyInt>()
            && (key.is_exact_instance_of::<PyInt>() || !key.is_instance(self.enum_type)?)
        {
            return Ok(Cow::Owned(match Integer::read(integer, false)? {
                Integer::Unsigned(n) => n.to_string(),
                Integer::Signed(n) => n.to_string(),
            }));
        }
        let key = self
            .special_key
            .call1((key, self.option))?
            .cast_into::<PyString>()?;
        Ok(Cow::Owned(utf8(&key)?.to_owned()))
    }

    fn write_dict<F: JsonFormat>(
        &self,
        writer: &mut JsonWriter<'_, F>,
        dict: &Bound<'py, PyDict>,
        fragments: &mut Vec<(usize, Vec<u8>)>,
        depth: usize,
    ) -> PyResult<()> {
        let items: Vec<_> = dict.iter().collect();
        let mut entries = Vec::with_capacity(items.len());
        for (key, value) in &items {
            entries.push((self.key(key)?, value));
        }
        if self.has(OPT_SORT_KEYS) {
            entries.sort_by(|(left, _), (right, _)| left.cmp(right));
        }
        written(writer.start_object())?;
        let empty = entries.is_empty();
        for (key, value) in entries {
            written(writer.write_key(&key))?;
            write_value(writer, value, fragments, depth + 1, Some(self))?;
        }
        written(writer.end_object_of(empty))
    }

    fn write_list<F: JsonFormat>(
        &self,
        writer: &mut JsonWriter<'_, F>,
        list: &Bound<'py, PyList>,
        fragments: &mut Vec<(usize, Vec<u8>)>,
        depth: usize,
    ) -> PyResult<()> {
        written(writer.start_array())?;
        let mut index = 0;
        while index < list.len() {
            let item = list.get_item(index)?;
            write_value(writer, &item, fragments, depth + 1, Some(self))?;
            index += 1;
        }
        written(writer.end_array_of(index == 0))
    }

    fn write_other<F: JsonFormat>(
        &self,
        writer: &mut JsonWriter<'_, F>,
        value: &Bound<'py, PyAny>,
        fragments: &mut Vec<(usize, Vec<u8>)>,
        depth: usize,
    ) -> PyResult<()> {
        if let Ok(dict) = value.cast_exact::<PyDict>() {
            return self.write_dict(writer, dict, fragments, depth);
        }
        if let Ok(list) = value.cast_exact::<PyList>() {
            return self.write_list(writer, list, fragments, depth);
        }
        if let Ok(tuple) = value.cast_exact::<PyTuple>() {
            written(writer.start_array())?;
            for item in tuple.iter() {
                write_value(writer, &item, fragments, depth + 1, Some(self))?;
            }
            return written(writer.end_array_of(tuple.is_empty()));
        }
        if !self.has(OPT_PASSTHROUGH_SUBCLASS) {
            if let Ok(string) = value.cast::<PyString>()
                && !value.is_instance(self.enum_type)?
            {
                return written(writer.write_str(utf8(string)?));
            }
            if let Ok(integer) = value.cast::<PyInt>()
                && !value.is_instance(self.enum_type)?
            {
                return Integer::read(integer, self.has(OPT_STRICT_INTEGER))?.write(writer);
            }
            if let Ok(dict) = value.cast::<PyDict>()
                && !value.is_instance(self.enum_type)?
            {
                return self.write_dict(writer, dict, fragments, depth);
            }
            if let Ok(list) = value.cast::<PyList>()
                && !value.is_instance(self.enum_type)?
            {
                return self.write_list(writer, list, fragments, depth);
            }
        }
        let normalized = self.normalize.call1((value, depth))?;
        write_value(writer, &normalized, fragments, depth, None)
    }
}

fn write_value<'py, F: JsonFormat>(
    writer: &mut JsonWriter<'_, F>,
    value: &Bound<'py, PyAny>,
    fragments: &mut Vec<(usize, Vec<u8>)>,
    depth: usize,
    direct: Option<&Direct<'_, 'py>>,
) -> PyResult<()> {
    if depth >= MAX_WRITE_DEPTH {
        return Err(PyTypeError::new_err("Recursion limit reached"));
    }
    if value.is_none() {
        written(writer.write_null())?;
    } else if let Ok(value) = value.cast_exact::<PyBool>() {
        written(writer.write_bool(value.is_true()))?;
    } else if let Ok(value) = value.cast_exact::<PyInt>() {
        Integer::read(
            value,
            direct.is_some_and(|direct| direct.has(OPT_STRICT_INTEGER)),
        )?
        .write(writer)?;
    } else if let Ok(value) = value.cast_exact::<PyFloat>() {
        written(writer.write_f64(value.value()))?;
    } else if let Ok(value) = value.cast_exact::<PyString>() {
        written(writer.write_str(utf8(value)?))?;
    } else if let Some(direct) = direct {
        direct.write_other(writer, value, fragments, depth)?;
    } else if let Ok(value) = value.cast_exact::<PyBytes>() {
        let data = value.as_bytes();
        if let Ok(s) = std::str::from_utf8(data) {
            written(writer.write_raw(s))?;
        } else {
            fragments.push((writer.position(), data.to_vec()));
            written(writer.write_raw("null"))?;
        }
    } else if let Ok(value) = value.cast_exact::<PyList>() {
        written(writer.start_array())?;
        for item in value.iter() {
            write_value(writer, &item, fragments, depth + 1, None)?;
        }
        written(writer.end_array_of(value.is_empty()))?;
    } else if let Ok(value) = value.cast_exact::<PyTuple>() {
        if value.len() == 1 {
            written(writer.write_f32(value.get_item(0)?.extract()?))?;
        } else {
            let entries = value.get_item(0)?;
            let entries = entries.cast_exact::<PyList>()?;
            written(writer.start_object())?;
            for entry in entries.iter() {
                let entry = entry.cast_exact::<PyTuple>()?;
                let key = entry.get_item(0)?;
                let key = utf8(key.cast_exact::<PyString>()?)?;
                written(writer.write_key(key))?;
                write_value(writer, &entry.get_item(1)?, fragments, depth + 1, None)?;
            }
            written(writer.end_object_of(entries.is_empty()))?;
        }
    } else {
        return Err(PyTypeError::new_err("Unexpected normalized value"));
    }
    Ok(())
}

fn encode<'py>(
    py: Python<'py>,
    value: &Bound<'py, PyAny>,
    indent: bool,
    newline: bool,
    direct: Option<&Direct<'_, 'py>>,
) -> PyResult<Bound<'py, PyBytes>> {
    let mut buf = Vec::new();
    let mut fragments = Vec::new();
    if indent {
        let mut writer = JsonWriter::pretty(&mut buf, 2);
        write_value(&mut writer, value, &mut fragments, 0, direct)?;
        writer.finish();
    } else {
        let mut writer = JsonWriter::new(&mut buf);
        write_value(&mut writer, value, &mut fragments, 0, direct)?;
        writer.finish();
    }
    for (offset, fragment) in fragments.into_iter().rev() {
        buf.splice(offset..offset + 4, fragment);
    }
    if newline {
        buf.push(b'\n');
    }
    Ok(PyBytes::new(py, &buf))
}

#[pyfunction]
fn render<'py>(
    py: Python<'py>,
    value: &Bound<'py, PyAny>,
    indent: bool,
    newline: bool,
) -> PyResult<Bound<'py, PyBytes>> {
    encode(py, value, indent, newline, None)
}

#[pyfunction]
fn serialize<'py>(
    py: Python<'py>,
    value: &Bound<'py, PyAny>,
    option: u16,
    normalize: &Bound<'py, PyAny>,
    special_key: &Bound<'py, PyAny>,
    enum_type: &Bound<'py, PyType>,
) -> PyResult<Bound<'py, PyBytes>> {
    let direct = Direct {
        option,
        normalize,
        special_key,
        enum_type,
    };
    encode(
        py,
        value,
        direct.has(OPT_INDENT_2),
        direct.has(OPT_APPEND_NEWLINE),
        Some(&direct),
    )
}

#[pymodule]
fn _native(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(parse, m)?)?;
    m.add_function(wrap_pyfunction!(render, m)?)?;
    m.add_function(wrap_pyfunction!(serialize, m)?)?;
    Ok(())
}
