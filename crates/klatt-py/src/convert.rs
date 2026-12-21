//! Zero-dependency Python <-> `serde_json` & PEP 3118 buffer conversion utilities.

use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};

use klatt_types::{SynthesisCurves, VoicePrint, VoicePrintSetting, VoiceSliceInput};
use pyo3::buffer::PyBuffer;
use pyo3::exceptions::{PyMemoryError, PyTypeError, PyValueError};
use pyo3::ffi;
use pyo3::gc::PyVisit;
use pyo3::prelude::*;
use pyo3::types::{
    PyBool, PyByteArray, PyBytes, PyDict, PyFloat, PyInt, PyList, PyString, PyTuple,
};
use pyo3::PyTraverseError;
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{Map, Number, Value};

use crate::AudioSamples;

/// Convert a Python `snake_case` identifier to `camelCase` to match `#[serde(rename_all = "camelCase")]`
/// structs in `klatt-core` / `klatt-singing` / `klatt-types`, while leaving existing `camelCase` keys untouched.
pub fn snake_to_camel(s: &str) -> String {
    if !s.contains('_') || s.starts_with('_') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut upper_next = false;
    for ch in s.chars() {
        if ch == '_' {
            upper_next = true;
        } else if upper_next {
            out.push(ch.to_ascii_uppercase());
            upper_next = false;
        } else {
            out.push(ch);
        }
    }
    out
}

const MAX_PCM_INITIAL_CAPACITY: usize = 65_536;
const MAX_PY_JSON_DEPTH: usize = 64;

fn ensure_1d_buffer<T: pyo3::buffer::Element>(buf: &PyBuffer<T>) -> PyResult<()> {
    let ndim = buf.dimensions();
    if ndim != 1 {
        return Err(PyValueError::new_err(format!(
            "pcm buffer must be 1-D (mono), got {ndim}-D buffer"
        )));
    }
    Ok(())
}

/// Extract mono `f32` PCM samples from `AudioSamples`, any PEP 3118 buffer object
/// (`memoryview`, `bytes`, `bytearray`, `array('f')`, `array('d')`, `np.ndarray`),
/// or any Python iterable of numbers (`list[float]`, `tuple[float, ...]`, etc.).
pub fn extract_f32_pcm(py: Python<'_>, obj: &Bound<'_, PyAny>) -> PyResult<Vec<f32>> {
    if let Ok(samples) = obj.downcast::<AudioSamples>() {
        return Ok(samples.get().as_slice().to_vec());
    }
    if obj.is_instance_of::<PyString>() {
        return Err(PyTypeError::new_err(
            "pcm cannot be a str; expected AudioSamples, buffer, or sequence of floats",
        ));
    }
    if let Ok(b) = obj.downcast::<PyBytes>() {
        return raw_bytes_to_f32_vec(b.as_bytes());
    }
    if let Ok(ba) = obj.downcast::<PyByteArray>() {
        // Safety: GIL is held and we immediately copy into an owned Vec<f32>.
        let bytes = unsafe { ba.as_bytes() };
        return raw_bytes_to_f32_vec(bytes);
    }

    if unsafe { ffi::PyObject_CheckBuffer(obj.as_ptr()) != 0 } {
        if let Ok(buf) = PyBuffer::<f32>::get(obj) {
            ensure_1d_buffer(&buf)?;
            return buf.to_vec(py);
        }
        if let Ok(buf) = PyBuffer::<f64>::get(obj) {
            ensure_1d_buffer(&buf)?;
            let v64 = buf.to_vec(py)?;
            return Ok(v64.into_iter().map(|x| x as f32).collect());
        }
        if let Ok(buf) = PyBuffer::<i16>::get(obj) {
            ensure_1d_buffer(&buf)?;
            let v16 = buf.to_vec(py)?;
            return Ok(v16.into_iter().map(|x| (x as f32) / 32768.0).collect());
        }
        if let Ok(buf) = PyBuffer::<u8>::get(obj) {
            ensure_1d_buffer(&buf)?;
            let raw = buf.to_vec(py)?;
            return raw_bytes_to_f32_vec(&raw);
        }
    }

    let iter = obj.try_iter().map_err(|_| {
        PyTypeError::new_err(
            "pcm must implement the buffer protocol (AudioSamples, memoryview, bytes, array, ndarray) or be an iterable of floats",
        )
    })?;
    let hint = obj.len().unwrap_or(0).min(MAX_PCM_INITIAL_CAPACITY);
    let mut out = Vec::new();
    out.try_reserve(hint)
        .map_err(|e| PyMemoryError::new_err(format!("Failed to allocate PCM buffer: {e}")))?;
    for item in iter {
        let v: f32 = item?.extract()?;
        if out.len() == out.capacity() {
            out.try_reserve(1)
                .map_err(|e| PyMemoryError::new_err(format!("Failed to grow PCM buffer: {e}")))?;
        }
        out.push(v);
    }
    Ok(out)
}

#[inline]
fn raw_bytes_to_f32_vec(bytes: &[u8]) -> PyResult<Vec<f32>> {
    if bytes.len() % 4 != 0 {
        return Err(PyValueError::new_err(format!(
            "byte buffer length ({}) must be a multiple of 4 bytes for float32 PCM",
            bytes.len()
        )));
    }
    let mut out = Vec::with_capacity(bytes.len() / 4);
    for chunk in bytes.chunks_exact(4) {
        out.push(f32::from_ne_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
    }
    Ok(out)
}

#[inline]
fn f64_to_json_number(v: f64) -> PyResult<Number> {
    Number::from_f64(v).ok_or_else(|| {
        PyValueError::new_err(format!("Non-finite float value ({v}) is not supported"))
    })
}

/// Convert an arbitrary Python value (`dict`, `list`, `tuple`, `str`, `bool`, `int`, `float`,
/// `None`, `AudioSamples`, or buffer) into `serde_json::Value`.
pub fn py_to_json_value(
    py: Python<'_>,
    obj: &Bound<'_, PyAny>,
    camelize_keys: bool,
) -> PyResult<Value> {
    let mut active = HashSet::new();
    py_to_json_value_inner(py, obj, camelize_keys, 0, &mut active)
}

fn py_to_json_value_inner(
    py: Python<'_>,
    obj: &Bound<'_, PyAny>,
    camelize_keys: bool,
    depth: usize,
    active: &mut HashSet<usize>,
) -> PyResult<Value> {
    if depth > MAX_PY_JSON_DEPTH {
        return Err(PyValueError::new_err(format!(
            "Maximum nesting depth ({MAX_PY_JSON_DEPTH}) exceeded while converting Python object"
        )));
    }
    if obj.is_none() {
        return Ok(Value::Null);
    }
    // Must check PyBool before PyInt because Python `bool` is a subclass of `int`.
    if let Ok(b) = obj.downcast::<PyBool>() {
        return Ok(Value::Bool(b.is_true()));
    }
    if obj.is_instance_of::<PyInt>() {
        if let Ok(i) = obj.extract::<i64>() {
            return Ok(Value::Number(Number::from(i)));
        }
        if let Ok(u) = obj.extract::<u64>() {
            return Ok(Value::Number(Number::from(u)));
        }
    }
    if obj.is_instance_of::<PyFloat>() {
        let f: f64 = obj.extract()?;
        return Ok(Value::Number(f64_to_json_number(f)?));
    }
    if let Ok(s) = obj.downcast::<PyString>() {
        return Ok(Value::String(s.to_str()?.to_owned()));
    }
    if let Ok(samples) = obj.downcast::<AudioSamples>() {
        let slice = samples.get().as_slice();
        let mut arr = Vec::with_capacity(slice.len());
        for &x in slice {
            let xf = if x.is_finite() { x as f64 } else { 0.0 };
            arr.push(Value::Number(f64_to_json_number(xf)?));
        }
        return Ok(Value::Array(arr));
    }
    if let Ok(dict) = obj.downcast::<PyDict>() {
        let ptr = obj.as_ptr() as usize;
        if !active.insert(ptr) {
            return Err(PyValueError::new_err(
                "Circular reference detected while converting Python dictionary",
            ));
        }
        let res = (|| -> PyResult<Value> {
            let mut map = Map::with_capacity(dict.len());
            for (k, v) in dict.iter() {
                let raw_key: String = k
                    .extract()
                    .map_err(|_| PyTypeError::new_err("dictionary option keys must be strings"))?;
                let key = if camelize_keys {
                    snake_to_camel(&raw_key)
                } else {
                    raw_key
                };
                let json_v = py_to_json_value_inner(py, &v, camelize_keys, depth + 1, active)?;
                map.insert(key, json_v);
            }
            Ok(Value::Object(map))
        })();
        active.remove(&ptr);
        return res;
    }
    if let Ok(list) = obj.downcast::<PyList>() {
        let ptr = obj.as_ptr() as usize;
        if !active.insert(ptr) {
            return Err(PyValueError::new_err(
                "Circular reference detected while converting Python list",
            ));
        }
        let res = (|| -> PyResult<Value> {
            let mut arr = Vec::with_capacity(list.len());
            for item in list.iter() {
                arr.push(py_to_json_value_inner(
                    py,
                    &item,
                    camelize_keys,
                    depth + 1,
                    active,
                )?);
            }
            Ok(Value::Array(arr))
        })();
        active.remove(&ptr);
        return res;
    }
    if let Ok(tup) = obj.downcast::<PyTuple>() {
        let ptr = obj.as_ptr() as usize;
        if !active.insert(ptr) {
            return Err(PyValueError::new_err(
                "Circular reference detected while converting Python tuple",
            ));
        }
        let res = (|| -> PyResult<Value> {
            let mut arr = Vec::with_capacity(tup.len());
            for item in tup.iter() {
                arr.push(py_to_json_value_inner(
                    py,
                    &item,
                    camelize_keys,
                    depth + 1,
                    active,
                )?);
            }
            Ok(Value::Array(arr))
        })();
        active.remove(&ptr);
        return res;
    }
    if unsafe { ffi::PyObject_CheckBuffer(obj.as_ptr()) != 0 } {
        let pcm = extract_f32_pcm(py, obj)?;
        let mut arr = Vec::with_capacity(pcm.len());
        for x in pcm {
            let xf = if x.is_finite() { x as f64 } else { 0.0 };
            arr.push(Value::Number(f64_to_json_number(xf)?));
        }
        return Ok(Value::Array(arr));
    }
    // Support NumPy scalar numbers (e.g. np.int64, np.float32) via extract fallback.
    if let Ok(i) = obj.extract::<i64>() {
        return Ok(Value::Number(Number::from(i)));
    }
    if let Ok(f) = obj.extract::<f64>() {
        return Ok(Value::Number(f64_to_json_number(f)?));
    }
    if let Ok(iter) = obj.try_iter() {
        let ptr = obj.as_ptr() as usize;
        if !active.insert(ptr) {
            return Err(PyValueError::new_err(
                "Circular reference detected while converting Python iterable",
            ));
        }
        let res = (|| -> PyResult<Value> {
            let mut arr = Vec::new();
            for item in iter {
                arr.push(py_to_json_value_inner(
                    py,
                    &item?,
                    camelize_keys,
                    depth + 1,
                    active,
                )?);
            }
            Ok(Value::Array(arr))
        })();
        active.remove(&ptr);
        return res;
    }

    Err(PyTypeError::new_err(format!(
        "Unsupported value type in options/score: {}",
        obj.get_type()
            .name()
            .map(|n| n.to_string())
            .unwrap_or_else(|_| "<unknown>".to_string())
    )))
}

fn dict_get_any<'py>(
    dict: &Bound<'py, PyDict>,
    keys: &[&str],
) -> PyResult<Option<Bound<'py, PyAny>>> {
    for &k in keys {
        if let Some(v) = dict.get_item(k)? {
            if !v.is_none() {
                return Ok(Some(v));
            }
        }
    }
    Ok(None)
}

fn parse_positive_sample_rate(obj: &Bound<'_, PyAny>, field_label: &str) -> PyResult<u32> {
    let sr_f: f64 = obj.extract().map_err(|_| {
        PyValueError::new_err(format!("{field_label} must be a positive finite number"))
    })?;
    if !sr_f.is_finite() {
        return Err(PyValueError::new_err(format!(
            "Invalid {field_label}: {sr_f}"
        )));
    }
    let rounded = sr_f.round();
    if !rounded.is_finite() || rounded < 1.0 || rounded > (u32::MAX as f64) {
        return Err(PyValueError::new_err(format!(
            "Invalid {field_label}: {sr_f} (must round to 1..={})",
            u32::MAX
        )));
    }
    Ok(rounded as u32)
}

fn extract_finite_f64(obj: &Bound<'_, PyAny>, field_name: &str) -> PyResult<f64> {
    let val: f64 = obj
        .extract()
        .map_err(|e| PyValueError::new_err(format!("Invalid voice_print '{field_name}': {e}")))?;
    if !val.is_finite() {
        return Err(PyValueError::new_err(format!(
            "Non-finite voice_print '{field_name}': {val}"
        )));
    }
    Ok(val)
}

/// Fast zero-JSON extractor for a Python `VoiceSliceInput` dict (`{"pcm": AudioSamples|ndarray|..., "sample_rate": 24000}`).
pub fn extract_voice_slice_fast(
    py: Python<'_>,
    obj: &Bound<'_, PyAny>,
) -> PyResult<VoiceSliceInput> {
    let dict = obj.downcast::<PyDict>().map_err(|_| {
        PyTypeError::new_err("voice_slice must be a dict with keys 'pcm' and 'sample_rate'")
    })?;
    let pcm_obj = dict_get_any(dict, &["pcm"])?.ok_or_else(|| {
        PyValueError::new_err("voice_slice dictionary is missing required key 'pcm'")
    })?;
    let pcm = extract_f32_pcm(py, &pcm_obj)?;
    let sample_rate = match dict_get_any(dict, &["sampleRate", "sample_rate"])? {
        Some(sr_obj) => parse_positive_sample_rate(&sr_obj, "voice_slice sample_rate")?,
        None => 24000,
    };
    Ok(VoiceSliceInput { pcm, sample_rate })
}

/// Fast zero-JSON extractor for Python `voice_print` (`VoicePrint` dict, `bool`, or `None`).
pub fn extract_voice_print_setting_fast(
    py: Python<'_>,
    obj: &Bound<'_, PyAny>,
) -> PyResult<Option<VoicePrintSetting>> {
    if obj.is_none() {
        return Ok(None);
    }
    if let Ok(b) = obj.downcast::<PyBool>() {
        return if b.is_true() {
            Ok(None)
        } else {
            Ok(Some(VoicePrintSetting::Disabled(false)))
        };
    }
    let dict = obj.downcast::<PyDict>().map_err(|_| {
        PyTypeError::new_err("voice_print must be a VoicePrint dict, bool, or None")
    })?;

    let id: String = match dict_get_any(dict, &["id"])? {
        Some(v) => v
            .extract()
            .map_err(|e| PyValueError::new_err(format!("Invalid voice_print 'id': {e}")))?,
        None => "custom".to_string(),
    };
    let sample_rate: u32 = match dict_get_any(dict, &["sampleRate", "sample_rate"])? {
        Some(v) => parse_positive_sample_rate(&v, "voice_print 'sampleRate'")?,
        None => 24000,
    };
    let f0_median_hz: f64 = match dict_get_any(dict, &["f0MedianHz", "f0_median_hz"])? {
        Some(v) => extract_finite_f64(&v, "f0MedianHz")?,
        None => {
            return Err(PyValueError::new_err(
                "Invalid voice_print dictionary: missing required field 'f0MedianHz'",
            ));
        }
    };
    let glottal_obj = dict_get_any(
        dict,
        &[
            "glottalResidual256",
            "glottal_residual256",
            "glottal_residual_256",
        ],
    )?
    .ok_or_else(|| {
        PyValueError::new_err(
            "Invalid voice_print dictionary: missing required field 'glottalResidual256'",
        )
    })?;
    let glottal_residual256 = extract_f32_pcm(py, &glottal_obj)?;
    let cavity_obj = dict_get_any(dict, &["cavityFir64", "cavity_fir64", "cavity_fir_64"])?
        .ok_or_else(|| {
            PyValueError::new_err(
                "Invalid voice_print dictionary: missing required field 'cavityFir64'",
            )
        })?;
    let cavity_fir64 = extract_f32_pcm(py, &cavity_obj)?;
    let residual_mix: f64 = match dict_get_any(dict, &["residualMix", "residual_mix"])? {
        Some(v) => extract_finite_f64(&v, "residualMix")?,
        None => 0.15,
    };
    let cavity_mix: f64 = match dict_get_any(dict, &["cavityMix", "cavity_mix"])? {
        Some(v) => extract_finite_f64(&v, "cavityMix")?,
        None => 1.0,
    };
    let flutter_cents: f64 = match dict_get_any(dict, &["flutterCents", "flutter_cents"])? {
        Some(v) => extract_finite_f64(&v, "flutterCents")?,
        None => 3.8,
    };

    Ok(Some(VoicePrintSetting::Custom(VoicePrint {
        id,
        sample_rate,
        f0_median_hz,
        glottal_residual256,
        cavity_fir64,
        residual_mix,
        cavity_mix,
        flutter_cents,
    })))
}

/// Sentinel wrapper distinguishing an omitted Python keyword argument from an explicit `None`.
pub enum OptionalArg<'py> {
    Omitted,
    Present(Bound<'py, PyAny>),
}

impl<'py> FromPyObject<'py> for OptionalArg<'py> {
    fn extract_bound(ob: &Bound<'py, PyAny>) -> PyResult<Self> {
        Ok(Self::Present(ob.clone()))
    }
}

/// Merge optional `options` dict, explicit named keyword arguments, and `**kwargs` into a target
/// Rust options struct `T`, while extracting `voice_print` and `voice_slice` via zero-JSON fast paths.
pub fn deserialize_merged_options_with_vp<T: DeserializeOwned + Default>(
    py: Python<'_>,
    options: Option<&Bound<'_, PyDict>>,
    explicit_pairs: &[(&str, Option<&Bound<'_, PyAny>>)],
    kwargs: Option<&Bound<'_, PyDict>>,
) -> PyResult<(
    Option<T>,
    Option<VoicePrintSetting>,
    Option<VoiceSliceInput>,
)> {
    deserialize_merged_options_with_vp_inner(py, options, explicit_pairs, None, kwargs, false)
}

/// Singing-specific variant of [`deserialize_merged_options_with_vp`] that detects explicit `None`
/// for `noise_floor_db` / `noiseFloorDb` (in `options`, explicit `noise_floor_db` arg, or `**kwargs`)
/// and sets `clearNoiseFloor = true` unless `clear_noise_floor` / `clearNoiseFloor` was explicitly provided.
pub fn deserialize_merged_sing_options_with_vp<T: DeserializeOwned + Default>(
    py: Python<'_>,
    options: Option<&Bound<'_, PyDict>>,
    explicit_pairs: &[(&str, Option<&Bound<'_, PyAny>>)],
    explicit_noise_floor_db: Option<&Bound<'_, PyAny>>,
    kwargs: Option<&Bound<'_, PyDict>>,
) -> PyResult<(
    Option<T>,
    Option<VoicePrintSetting>,
    Option<VoiceSliceInput>,
)> {
    deserialize_merged_options_with_vp_inner(
        py,
        options,
        explicit_pairs,
        explicit_noise_floor_db,
        kwargs,
        true,
    )
}

fn deserialize_merged_options_with_vp_inner<T: DeserializeOwned + Default>(
    py: Python<'_>,
    options: Option<&Bound<'_, PyDict>>,
    explicit_pairs: &[(&str, Option<&Bound<'_, PyAny>>)],
    explicit_noise_floor_db: Option<&Bound<'_, PyAny>>,
    kwargs: Option<&Bound<'_, PyDict>>,
    track_explicit_null_noise_floor: bool,
) -> PyResult<(
    Option<T>,
    Option<VoicePrintSetting>,
    Option<VoiceSliceInput>,
)> {
    let mut map = Map::new();
    let mut vp_out: Option<VoicePrintSetting> = None;
    let mut vs_out: Option<VoiceSliceInput> = None;
    let mut has_vp_or_vs = false;
    let mut explicit_null_noise_floor = false;

    let mut handle_entry = |camel_key: String, val: &Bound<'_, PyAny>| -> PyResult<()> {
        if camel_key == "voicePrint" {
            vp_out = extract_voice_print_setting_fast(py, val)?;
            has_vp_or_vs = true;
            return Ok(());
        }
        if camel_key == "voiceSlice" {
            vs_out = if val.is_none() {
                None
            } else {
                Some(extract_voice_slice_fast(py, val)?)
            };
            has_vp_or_vs = true;
            return Ok(());
        }
        if track_explicit_null_noise_floor && camel_key == "noiseFloorDb" {
            if val.is_none() {
                map.remove("noiseFloorDb");
                explicit_null_noise_floor = true;
            } else {
                map.insert(camel_key, py_to_json_value(py, val, true)?);
                explicit_null_noise_floor = false;
            }
            return Ok(());
        }
        if !val.is_none() {
            map.insert(camel_key, py_to_json_value(py, val, true)?);
        }
        Ok(())
    };

    if let Some(opt_dict) = options {
        for (k, v) in opt_dict.iter() {
            let raw_k: String = k
                .extract()
                .map_err(|_| PyTypeError::new_err("options dictionary keys must be strings"))?;
            let camel_k = snake_to_camel(&raw_k);
            if v.is_none() && !(track_explicit_null_noise_floor && camel_k == "noiseFloorDb") {
                continue;
            }
            handle_entry(camel_k, &v)?;
        }
    }

    for &(camel_key, val_opt) in explicit_pairs {
        if let Some(val) = val_opt {
            if !val.is_none() {
                handle_entry(camel_key.to_string(), val)?;
            }
        }
    }

    if let Some(nf_val) = explicit_noise_floor_db {
        handle_entry("noiseFloorDb".to_string(), nf_val)?;
    }

    if let Some(kw_dict) = kwargs {
        for (k, v) in kw_dict.iter() {
            let raw_k: String = k
                .extract()
                .map_err(|_| PyTypeError::new_err("keyword argument names must be strings"))?;
            let camel_k = snake_to_camel(&raw_k);
            if v.is_none() && !(track_explicit_null_noise_floor && camel_k == "noiseFloorDb") {
                continue;
            }
            handle_entry(camel_k, &v)?;
        }
    }

    if track_explicit_null_noise_floor
        && explicit_null_noise_floor
        && !map.contains_key("clearNoiseFloor")
    {
        map.insert("clearNoiseFloor".to_string(), Value::Bool(true));
    }

    if map.is_empty() && !has_vp_or_vs {
        return Ok((None, None, None));
    }

    let parsed: T = if map.is_empty() {
        T::default()
    } else {
        serde_json::from_value(Value::Object(map))
            .map_err(|e| PyValueError::new_err(format!("Invalid options: {e}")))?
    };
    Ok((Some(parsed), vp_out, vs_out))
}

/// Merge optional `options` dict, explicit named keyword arguments, and `**kwargs` into a single
/// normalized `serde_json::Map`, then deserialize into target Rust options struct `T`.
pub fn deserialize_merged_options<T: DeserializeOwned + Default>(
    py: Python<'_>,
    options: Option<&Bound<'_, PyDict>>,
    explicit_pairs: &[(&str, Option<&Bound<'_, PyAny>>)],
    kwargs: Option<&Bound<'_, PyDict>>,
) -> PyResult<Option<T>> {
    let mut map = Map::new();

    if let Some(opt_dict) = options {
        for (k, v) in opt_dict.iter() {
            if v.is_none() {
                continue;
            }
            let raw_k: String = k
                .extract()
                .map_err(|_| PyTypeError::new_err("options dictionary keys must be strings"))?;
            map.insert(snake_to_camel(&raw_k), py_to_json_value(py, &v, true)?);
        }
    }

    for &(camel_key, val_opt) in explicit_pairs {
        if let Some(val) = val_opt {
            if !val.is_none() {
                map.insert(camel_key.to_string(), py_to_json_value(py, val, true)?);
            }
        }
    }

    if let Some(kw_dict) = kwargs {
        for (k, v) in kw_dict.iter() {
            if v.is_none() {
                continue;
            }
            let raw_k: String = k
                .extract()
                .map_err(|_| PyTypeError::new_err("keyword argument names must be strings"))?;
            map.insert(snake_to_camel(&raw_k), py_to_json_value(py, &v, true)?);
        }
    }

    if map.is_empty() {
        return Ok(None);
    }

    // Normalize `voicePrint`:
    // - `voice_print=True` means keep default built-in studio voiceprint (`None` in Rust).
    // - `voice_print=False` means disable voiceprint (`VoicePrintSetting::Disabled(false)`).
    // - `voice_print={...}` validates directly against `VoicePrint` for clear error messages.
    if let Some(vp_val) = map.get("voicePrint").cloned() {
        match vp_val {
            Value::Bool(true) => {
                map.remove("voicePrint");
            }
            Value::Bool(false) => {}
            Value::Null => {
                map.remove("voicePrint");
            }
            Value::Object(_) => {
                serde_json::from_value::<VoicePrint>(vp_val).map_err(|e| {
                    PyValueError::new_err(format!("Invalid voice_print dictionary: {e}"))
                })?;
            }
            _ => {
                return Err(PyTypeError::new_err(
                    "voice_print must be a VoicePrint dict, bool, or None",
                ));
            }
        }
    }

    let parsed: T = serde_json::from_value(Value::Object(map))
        .map_err(|e| PyValueError::new_err(format!("Invalid options: {e}")))?;
    Ok(Some(parsed))
}

/// Convert a `serde_json::Value` into native Python objects (`dict`, `list`, `str`, `int`, `float`, `bool`, `None`).
pub fn json_to_py<'py>(py: Python<'py>, val: &Value) -> PyResult<Bound<'py, PyAny>> {
    match val {
        Value::Null => Ok(py.None().into_bound(py)),
        Value::Bool(b) => Ok(PyBool::new(py, *b).to_owned().into_any()),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Ok(i.into_pyobject(py)?.into_any())
            } else if let Some(u) = n.as_u64() {
                Ok(u.into_pyobject(py)?.into_any())
            } else if let Some(f) = n.as_f64() {
                Ok(f.into_pyobject(py)?.into_any())
            } else {
                Ok(0.0_f64.into_pyobject(py)?.into_any())
            }
        }
        Value::String(s) => Ok(PyString::new(py, s).into_any()),
        Value::Array(arr) => {
            let list = PyList::empty(py);
            for item in arr {
                list.append(json_to_py(py, item)?)?;
            }
            Ok(list.into_any())
        }
        Value::Object(map) => {
            let dict = PyDict::new(py);
            for (k, v) in map {
                dict.set_item(k.as_str(), json_to_py(py, v)?)?;
            }
            Ok(dict.into_any())
        }
    }
}

pub fn serialize_to_pydict<'py, T: Serialize + ?Sized>(
    py: Python<'py>,
    value: &T,
) -> PyResult<Bound<'py, PyDict>> {
    let json = serde_json::to_value(value)
        .map_err(|e| PyValueError::new_err(format!("Serialization error: {e}")))?;
    json_object_to_pydict(py, &json)
}

pub fn serialize_to_pylist<'py, T: Serialize + ?Sized>(
    py: Python<'py>,
    value: &T,
) -> PyResult<Bound<'py, PyList>> {
    let json = serde_json::to_value(value)
        .map_err(|e| PyValueError::new_err(format!("Serialization error: {e}")))?;
    match json {
        Value::Array(arr) => {
            let list = PyList::empty(py);
            for item in &arr {
                list.append(json_to_py(py, item)?)?;
            }
            Ok(list)
        }
        _ => Err(PyValueError::new_err("Expected JSON array")),
    }
}

pub fn json_object_to_pydict<'py>(py: Python<'py>, val: &Value) -> PyResult<Bound<'py, PyDict>> {
    let dict = PyDict::new(py);
    if let Value::Object(map) = val {
        for (k, v) in map {
            dict.set_item(k.as_str(), json_to_py(py, v)?)?;
        }
    }
    Ok(dict)
}

type JsonFactory = Box<dyn FnOnce() -> Result<Value, serde_json::Error> + Send>;

/// Lazily converts a `Serialize` Rust struct into an immutable cached `serde_json::Value` on first
/// attribute access (releasing the original Rust struct immediately) and materializes a fresh,
/// mutation-isolated `PyDict` on each read.
pub struct LazyPyDict {
    make_json: Mutex<Option<JsonFactory>>,
    cached: OnceLock<Value>,
}

impl LazyPyDict {
    pub fn new<T: Serialize + Send + Sync + 'static>(item: T) -> Self {
        Self {
            make_json: Mutex::new(Some(Box::new(move || serde_json::to_value(&item)))),
            cached: OnceLock::new(),
        }
    }

    pub fn get<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        if let Some(val) = self.cached.get() {
            return json_object_to_pydict(py, val);
        }
        let val = {
            let mut guard = self.make_json.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(val) = self.cached.get() {
                return json_object_to_pydict(py, val);
            }
            let make = guard.take().ok_or_else(|| {
                PyValueError::new_err("LazyPyDict serialization previously failed")
            })?;
            make().map_err(|e| PyValueError::new_err(format!("Serialization error: {e}")))?
        };
        let stored = self.cached.get_or_init(|| val);
        json_object_to_pydict(py, stored)
    }

    pub fn traverse(&self, _visit: &PyVisit<'_>) -> Result<(), PyTraverseError> {
        Ok(())
    }
}

/// Lazily converts a `Vec<T>` into an immutable cached `serde_json::Value` on first attribute
/// access (releasing the original Rust vector) and returns a fresh, mutation-isolated `PyList`.
pub struct LazyPyList {
    make_json: Mutex<Option<JsonFactory>>,
    cached: OnceLock<Value>,
}

impl LazyPyList {
    pub fn new<T: Serialize + Send + Sync + 'static>(items: Vec<T>) -> Self {
        Self {
            make_json: Mutex::new(Some(Box::new(move || serde_json::to_value(&items)))),
            cached: OnceLock::new(),
        }
    }

    pub fn get<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyList>> {
        let stored = if let Some(val) = self.cached.get() {
            val
        } else {
            let val = {
                let mut guard = self.make_json.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(val) = self.cached.get() {
                    let list = PyList::empty(py);
                    if let Value::Array(arr) = val {
                        for item in arr {
                            list.append(json_to_py(py, item)?)?;
                        }
                    }
                    return Ok(list);
                }
                let make = guard.take().ok_or_else(|| {
                    PyValueError::new_err("LazyPyList serialization previously failed")
                })?;
                make().map_err(|e| PyValueError::new_err(format!("Serialization error: {e}")))?
            };
            self.cached.get_or_init(|| val)
        };
        let list = PyList::empty(py);
        if let Value::Array(arr) = stored {
            for item in arr {
                list.append(json_to_py(py, item)?)?;
            }
        }
        Ok(list)
    }

    pub fn traverse(&self, _visit: &PyVisit<'_>) -> Result<(), PyTraverseError> {
        Ok(())
    }
}

/// Direct fast-path lazy `SynthesisCurves` -> fresh mutation-isolated `PyDict` converter.
pub struct LazyCurvesDict {
    curves: SynthesisCurves,
}

impl LazyCurvesDict {
    pub fn new(curves: SynthesisCurves) -> Self {
        Self { curves }
    }

    pub fn get<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let d = PyDict::new(py);
        d.set_item("times", &self.curves.times)?;
        d.set_item("f0", &self.curves.f0)?;
        d.set_item("f1", &self.curves.f1)?;
        d.set_item("f2", &self.curves.f2)?;
        d.set_item("f3", &self.curves.f3)?;
        Ok(d)
    }

    pub fn traverse(&self, _visit: &PyVisit<'_>) -> Result<(), PyTraverseError> {
        Ok(())
    }
}
