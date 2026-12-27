use std::collections::TryReserveError;

use jiter::{Jiter, JiterError, JsonErrorType, JsonFormat, JsonWriter, Peek, PythonParse};
use pyo3::exceptions::{PyMemoryError, PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyBool, PyBytes, PyDict, PyFloat, PyInt, PyList, PyString, PyTuple};

const MAX_PARSE_DEPTH: usize = 1024;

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

fn write_value<F: JsonFormat>(
    writer: &mut JsonWriter<'_, F>,
    value: &Bound<'_, PyAny>,
    fragments: &mut Vec<(usize, Vec<u8>)>,
    depth: usize,
) -> PyResult<()> {
    if depth >= 255 {
        return Err(PyTypeError::new_err("Recursion limit reached"));
    }
    if value.is_none() {
        written(writer.write_null())?;
    } else if let Ok(value) = value.cast_exact::<PyBool>() {
        written(writer.write_bool(value.is_true()))?;
    } else if let Ok(value) = value.cast_exact::<PyInt>() {
        if let Ok(unsigned) = value.extract::<u64>() {
            written(writer.write_u64(unsigned))?;
        } else {
            written(writer.write_i64(value.extract()?))?;
        }
    } else if let Ok(value) = value.cast_exact::<PyFloat>() {
        written(writer.write_f64(value.value()))?;
    } else if let Ok(value) = value.cast_exact::<PyString>() {
        let value = value
            .to_str()
            .map_err(|_| PyTypeError::new_err("str is not valid UTF-8: surrogates not allowed"))?;
        written(writer.write_str(value))?;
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
            write_value(writer, &item, fragments, depth + 1)?;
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
                let key = key.cast_exact::<PyString>()?.to_str().map_err(|_| {
                    PyTypeError::new_err("str is not valid UTF-8: surrogates not allowed")
                })?;
                written(writer.write_key(key))?;
                write_value(writer, &entry.get_item(1)?, fragments, depth + 1)?;
            }
            written(writer.end_object_of(entries.is_empty()))?;
        }
    } else {
        return Err(PyTypeError::new_err("Unexpected normalized value"));
    }
    Ok(())
}

#[pyfunction]
fn render<'py>(
    py: Python<'py>,
    value: &Bound<'py, PyAny>,
    indent: bool,
    newline: bool,
) -> PyResult<Bound<'py, PyBytes>> {
    let mut buf = Vec::new();
    let mut fragments = Vec::new();
    if indent {
        let mut writer = JsonWriter::pretty(&mut buf, 2);
        write_value(&mut writer, value, &mut fragments, 0)?;
        writer.finish();
    } else {
        let mut writer = JsonWriter::new(&mut buf);
        write_value(&mut writer, value, &mut fragments, 0)?;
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

#[pymodule]
fn _native(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(parse, m)?)?;
    m.add_function(wrap_pyfunction!(render, m)?)?;
    Ok(())
}
