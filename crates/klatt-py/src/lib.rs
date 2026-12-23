//! `klatt_lf_synth` — Zero-dependency PyO3 (`abi3-py311`) native extension for `klatt-core`.
//!
//! Provides PEP 3118 zero-copy `AudioSamples` (`format = "f"`, `float32`), GIL-releasing
//! multilingual speech & physical singing synthesis, acoustic `VoicePrint` extraction,
//! and paired RIFF WAVE / Praat `.TextGrid` / `.tsv` alignment export.

mod convert;

use std::os::raw::{c_char, c_int, c_void};
use std::ptr;
use std::sync::atomic::{AtomicUsize, Ordering};

use klatt_core::{
    AutoDoubleTrackOptions, ChoirPart, EnsembleOptions, IpaCompileOverrides, JapaneseLexiconResult,
    MidiImportOptions, MultilingualCompileOverrides, PresetLikeObject, SingOptions,
    SingToWavOptions, SingingNote, SingingScoreInput, SynthesizeIpaOptions,
    SynthesizeIpaToWavOptions, SynthesizeOptions, SynthesizeToWavOptions, VocalScore,
    ALL_PHONETICS_LANGUAGES, MAX_SING_DURATION_SEC, MAX_SPEECH_DURATION_SEC,
    MAX_SYNTH_DURATION_SEC, SUPPORTED_LANGUAGES, VOICE_PRINT_BASE_SR, VOICE_PRINT_FIR_TAPS,
    VOICE_PRINT_GCI_PHASE, VOICE_PRINT_RESIDUAL_LEN,
};
use klatt_types::{
    AssExportOptions, ExtractVoicePrintOptions, GroundTruth, GroundTruthEvent, GroundTruthPhone,
    GroundTruthSyllable, LrcExportOptions, PhoneticsVoice, SingingGroundTruth, SynthesisOutput,
    SynthesisPlan, SynthesizePlanOptions, TargetGuide, TextGridExportOptions, TsvExportOptions,
    WavEncodeOptions, SUPPORTED_VOICES, VOICE_PROFILES,
};
use pyo3::exceptions::{PyIndexError, PyTypeError, PyValueError};
use pyo3::ffi;
use pyo3::gc::PyVisit;
use pyo3::prelude::*;
use pyo3::types::{PyBytes, PyDict, PyList, PyString, PyTuple};
use pyo3::PyTraverseError;
use serde::Deserialize;

use crate::convert::{
    deserialize_merged_options, deserialize_merged_options_with_vp,
    deserialize_merged_sing_options_with_vp, extract_f32_pcm, extract_voice_print_setting_fast,
    extract_voice_slice_fast, py_to_json_value, serialize_to_pydict, serialize_to_pylist,
    snake_to_camel, LazyCurvesDict, LazyPyDict, LazyPyList, OptionalArg,
};

// ============================================================================
// 1. PEP 3118 Zero-Copy `AudioSamples` Buffer Class
// ============================================================================

/// Immutable 1-D contiguous `float32` PCM buffer implementing the PEP 3118 buffer protocol.
///
/// Works out-of-the-box with Python's standard library (`memoryview(pcm)`, `array('f', pcm)`)
/// and shares its underlying Rust allocation zero-copy with NumPy (`np.asarray(pcm)`).
#[pyclass(frozen, module = "klatt_lf_synth")]
pub struct AudioSamples {
    data: Vec<f32>,
    shape: [ffi::Py_ssize_t; 1],
    strides: [ffi::Py_ssize_t; 1],
}

impl AudioSamples {
    #[inline]
    pub fn from_vec(data: Vec<f32>) -> Self {
        let len = data.len() as ffi::Py_ssize_t;
        Self {
            data,
            shape: [len],
            strides: [std::mem::size_of::<f32>() as ffi::Py_ssize_t],
        }
    }

    #[inline]
    pub fn as_slice(&self) -> &[f32] {
        &self.data
    }
}

#[pymethods]
impl AudioSamples {
    #[new]
    #[pyo3(signature = (data = None))]
    pub fn py_new(py: Python<'_>, data: Option<&Bound<'_, PyAny>>) -> PyResult<Self> {
        match data {
            Some(obj) if !obj.is_none() => Ok(Self::from_vec(extract_f32_pcm(py, obj)?)),
            _ => Ok(Self::from_vec(Vec::new())),
        }
    }

    #[inline]
    pub fn __len__(&self) -> usize {
        self.data.len()
    }

    #[inline]
    pub fn __bool__(&self) -> bool {
        !self.data.is_empty()
    }

    pub fn __getitem__(&self, index: isize) -> PyResult<f32> {
        let len = self.data.len() as isize;
        let resolved = if index < 0 { len + index } else { index };
        if resolved < 0 || resolved >= len {
            return Err(PyIndexError::new_err("AudioSamples index out of range"));
        }
        Ok(self.data[resolved as usize])
    }

    pub fn __iter__(slf: PyRef<'_, Self>) -> PyResult<Py<AudioSamplesIter>> {
        let py = slf.py();
        Py::new(
            py,
            AudioSamplesIter {
                inner: slf.into(),
                index: AtomicUsize::new(0),
            },
        )
    }

    pub fn __repr__(&self) -> String {
        format!("AudioSamples(len={})", self.data.len())
    }

    /// Copy samples into a standard Python `list[float]`.
    pub fn to_list(&self) -> Vec<f32> {
        self.data.clone()
    }

    /// Copy samples into native IEEE-754 `float32` `bytes` (`len(self) * 4` bytes).
    pub fn to_bytes<'py>(&self, py: Python<'py>) -> Bound<'py, PyBytes> {
        let byte_len = self.data.len() * std::mem::size_of::<f32>();
        let raw_bytes = if byte_len == 0 {
            &[][..]
        } else {
            // Safety: `f32` has no uninitialized padding and `self.data` is immutable for `&self`.
            unsafe { std::slice::from_raw_parts(self.data.as_ptr() as *const u8, byte_len) }
        };
        PyBytes::new(py, raw_bytes)
    }

    /// Byte length (`len(self) * 4`).
    #[getter]
    pub fn nbytes(&self) -> usize {
        self.data.len() * std::mem::size_of::<f32>()
    }

    /// Element byte width (`4` for `float32`).
    #[getter]
    pub fn itemsize(&self) -> usize {
        std::mem::size_of::<f32>()
    }

    /// Raw memory address of the underlying `f32` buffer (for zero-copy verification).
    pub fn data_ptr(&self) -> usize {
        self.data.as_ptr() as usize
    }

    /// PEP 3118 zero-copy read-only `float32` (`"f"`) buffer exporter (`abi3-py311`).
    unsafe fn __getbuffer__(
        slf: PyRef<'_, Self>,
        view: *mut ffi::Py_buffer,
        flags: c_int,
    ) -> PyResult<()> {
        let byte_len = (slf.data.len() * std::mem::size_of::<f32>()) as ffi::Py_ssize_t;
        let buf_ptr = slf.data.as_ptr() as *mut c_void;
        let shape_ptr = slf.shape.as_ptr() as *mut ffi::Py_ssize_t;
        let strides_ptr = slf.strides.as_ptr() as *mut ffi::Py_ssize_t;

        let ret = unsafe {
            ffi::PyBuffer_FillInfo(
                view,
                slf.as_ptr(),
                buf_ptr,
                byte_len,
                1, // readonly = 1
                flags,
            )
        };
        if ret != 0 {
            return Err(PyErr::fetch(slf.py()));
        }

        unsafe {
            (*view).itemsize = std::mem::size_of::<f32>() as ffi::Py_ssize_t;
            (*view).ndim = 1;
            (*view).format = if (flags & ffi::PyBUF_FORMAT) == ffi::PyBUF_FORMAT {
                c"f".as_ptr() as *mut c_char
            } else {
                ptr::null_mut()
            };
            // IMPORTANT: `PyBuffer_FillInfo` sets `shape = &(*view).len` (byte length).
            // For `itemsize = 4`, `shape[0]` MUST be element count (`slf.shape[0]`), not byte length!
            (*view).shape = if (flags & ffi::PyBUF_ND) == ffi::PyBUF_ND {
                shape_ptr
            } else {
                ptr::null_mut()
            };
            (*view).strides = if (flags & ffi::PyBUF_STRIDES) == ffi::PyBUF_STRIDES {
                strides_ptr
            } else {
                ptr::null_mut()
            };
            (*view).suboffsets = ptr::null_mut();
        }
        Ok(())
    }

    unsafe fn __releasebuffer__(&self, _view: *mut ffi::Py_buffer) {
        // `format` points to static C-string literal `c"f"` and `shape`/`strides` live inline
        // inside the frozen `AudioSamples` struct owned via `(*view).obj`.
    }
}

#[pyclass(frozen, module = "klatt_lf_synth")]
pub struct AudioSamplesIter {
    inner: Py<AudioSamples>,
    index: AtomicUsize,
}

#[pymethods]
impl AudioSamplesIter {
    fn __iter__(slf: PyRef<'_, Self>) -> PyRef<'_, Self> {
        slf
    }

    fn __next__(&self, py: Python<'_>) -> Option<f32> {
        let slice = self.inner.bind(py).get().as_slice();
        let idx = self.index.fetch_add(1, Ordering::Relaxed);
        slice.get(idx).copied()
    }

    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        visit.call(&self.inner)
    }
}

// ============================================================================
// 2. Result Classes (`SynthResult`, `SynthWavResult`, `SingResult`, `SingWavResult`)
// ============================================================================

/// Speech synthesis output returned by `speak()`, `synthesize()`, and `synthesize_ipa()`.
#[pyclass(frozen, module = "klatt_lf_synth")]
pub struct SynthResult {
    #[pyo3(get)]
    pub pcm: Py<AudioSamples>,
    #[pyo3(get)]
    pub sample_rate: u32,
    #[pyo3(get)]
    pub duration: f64,
    curves: LazyCurvesDict,
    plan: LazyPyDict,
    ground_truth: LazyPyDict,
    tokens: LazyPyList,
    meta: LazyPyDict,
}

impl SynthResult {
    fn from_multilingual(py: Python<'_>, res: klatt_core::SynthesizeResult) -> PyResult<Self> {
        Ok(Self {
            pcm: Py::new(py, AudioSamples::from_vec(res.pcm))?,
            sample_rate: res.sample_rate,
            duration: res.duration,
            curves: LazyCurvesDict::new(res.curves),
            plan: LazyPyDict::new(res.plan),
            ground_truth: LazyPyDict::new(res.ground_truth),
            tokens: LazyPyList::new(res.tokens),
            meta: LazyPyDict::new(res.meta),
        })
    }

    fn from_ipa(py: Python<'_>, res: klatt_core::SynthesizeIpaResult) -> PyResult<Self> {
        Ok(Self {
            pcm: Py::new(py, AudioSamples::from_vec(res.pcm))?,
            sample_rate: res.sample_rate,
            duration: res.duration,
            curves: LazyCurvesDict::new(res.curves),
            plan: LazyPyDict::new(res.plan),
            ground_truth: LazyPyDict::new(res.ground_truth),
            tokens: LazyPyList::new(res.tokens),
            meta: LazyPyDict::new(res.meta),
        })
    }
}

#[pymethods]
impl SynthResult {
    #[getter]
    pub fn ground_truth<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        self.ground_truth.get(py)
    }

    #[getter]
    pub fn curves<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        self.curves.get(py)
    }

    #[getter]
    pub fn meta<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        self.meta.get(py)
    }

    #[getter]
    pub fn plan<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        self.plan.get(py)
    }

    #[getter]
    pub fn tokens<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyList>> {
        self.tokens.get(py)
    }

    pub fn to_dict<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let d = PyDict::new(py);
        d.set_item("pcm", self.pcm.bind(py))?;
        d.set_item("sample_rate", self.sample_rate)?;
        d.set_item("duration", self.duration)?;
        d.set_item("ground_truth", self.ground_truth.get(py)?)?;
        d.set_item("curves", self.curves.get(py)?)?;
        d.set_item("meta", self.meta.get(py)?)?;
        d.set_item("plan", self.plan.get(py)?)?;
        d.set_item("tokens", self.tokens.get(py)?)?;
        Ok(d)
    }

    pub fn __repr__(&self, py: Python<'_>) -> String {
        let n = self.pcm.bind(py).get().__len__();
        format!(
            "SynthResult(samples={}, sample_rate={}, duration={:.3}s)",
            n, self.sample_rate, self.duration
        )
    }

    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        visit.call(&self.pcm)?;
        self.curves.traverse(&visit)?;
        self.plan.traverse(&visit)?;
        self.ground_truth.traverse(&visit)?;
        self.tokens.traverse(&visit)?;
        self.meta.traverse(&visit)?;
        Ok(())
    }
}

/// Speech + WAV + Praat TextGrid + TSV output returned by `speak_to_wav()`,
/// `synthesize_to_wav()`, and `synthesize_ipa_to_wav()`.
#[pyclass(frozen, module = "klatt_lf_synth")]
pub struct SynthWavResult {
    #[pyo3(get)]
    pub pcm: Py<AudioSamples>,
    #[pyo3(get)]
    pub sample_rate: u32,
    #[pyo3(get)]
    pub duration: f64,
    #[pyo3(get)]
    pub wav: Py<PyBytes>,
    #[pyo3(get)]
    pub text_grid: Py<PyString>,
    #[pyo3(get)]
    pub tsv: Py<PyString>,
    curves: LazyCurvesDict,
    plan: LazyPyDict,
    ground_truth: LazyPyDict,
    tokens: LazyPyList,
    meta: LazyPyDict,
}

impl SynthWavResult {
    fn from_multilingual(py: Python<'_>, res: klatt_core::SynthesizeToWavResult) -> PyResult<Self> {
        Ok(Self {
            pcm: Py::new(py, AudioSamples::from_vec(res.pcm))?,
            sample_rate: res.sample_rate,
            duration: res.duration,
            wav: PyBytes::new(py, &res.wav).unbind(),
            text_grid: PyString::new(py, &res.text_grid).unbind(),
            tsv: PyString::new(py, &res.tsv).unbind(),
            curves: LazyCurvesDict::new(res.curves),
            plan: LazyPyDict::new(res.plan),
            ground_truth: LazyPyDict::new(res.ground_truth),
            tokens: LazyPyList::new(res.tokens),
            meta: LazyPyDict::new(res.meta),
        })
    }

    fn from_ipa(py: Python<'_>, res: klatt_core::SynthesizeIpaToWavResult) -> PyResult<Self> {
        Ok(Self {
            pcm: Py::new(py, AudioSamples::from_vec(res.pcm))?,
            sample_rate: res.sample_rate,
            duration: res.duration,
            wav: PyBytes::new(py, &res.wav).unbind(),
            text_grid: PyString::new(py, &res.text_grid).unbind(),
            tsv: PyString::new(py, &res.tsv).unbind(),
            curves: LazyCurvesDict::new(res.curves),
            plan: LazyPyDict::new(res.plan),
            ground_truth: LazyPyDict::new(res.ground_truth),
            tokens: LazyPyList::new(res.tokens),
            meta: LazyPyDict::new(res.meta),
        })
    }
}

#[pymethods]
impl SynthWavResult {
    #[getter]
    pub fn ground_truth<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        self.ground_truth.get(py)
    }

    #[getter]
    pub fn curves<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        self.curves.get(py)
    }

    #[getter]
    pub fn meta<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        self.meta.get(py)
    }

    #[getter]
    pub fn plan<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        self.plan.get(py)
    }

    #[getter]
    pub fn tokens<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyList>> {
        self.tokens.get(py)
    }

    pub fn to_dict<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let d = PyDict::new(py);
        d.set_item("pcm", self.pcm.bind(py))?;
        d.set_item("sample_rate", self.sample_rate)?;
        d.set_item("duration", self.duration)?;
        d.set_item("wav", self.wav.bind(py))?;
        d.set_item("text_grid", self.text_grid.bind(py))?;
        d.set_item("tsv", self.tsv.bind(py))?;
        d.set_item("ground_truth", self.ground_truth.get(py)?)?;
        d.set_item("curves", self.curves.get(py)?)?;
        d.set_item("meta", self.meta.get(py)?)?;
        d.set_item("plan", self.plan.get(py)?)?;
        d.set_item("tokens", self.tokens.get(py)?)?;
        Ok(d)
    }

    pub fn __repr__(&self, py: Python<'_>) -> String {
        let n = self.pcm.bind(py).get().__len__();
        let wav_len = self.wav.bind(py).as_bytes().len();
        format!(
            "SynthWavResult(samples={}, sample_rate={}, duration={:.3}s, wav_bytes={})",
            n, self.sample_rate, self.duration, wav_len
        )
    }

    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        visit.call(&self.pcm)?;
        visit.call(&self.wav)?;
        visit.call(&self.text_grid)?;
        visit.call(&self.tsv)?;
        self.curves.traverse(&visit)?;
        self.plan.traverse(&visit)?;
        self.ground_truth.traverse(&visit)?;
        self.tokens.traverse(&visit)?;
        self.meta.traverse(&visit)?;
        Ok(())
    }
}

/// Singing synthesis output returned by `sing()`.
#[pyclass(frozen, module = "klatt_lf_synth")]
pub struct SingResult {
    #[pyo3(get)]
    pub pcm: Py<AudioSamples>,
    #[pyo3(get)]
    pub sample_rate: u32,
    #[pyo3(get)]
    pub duration: f64,
    curves: LazyCurvesDict,
    plan: LazyPyDict,
    ground_truth: LazyPyDict,
    score: LazyPyDict,
    meta: LazyPyDict,
}

impl SingResult {
    fn from_core(py: Python<'_>, res: klatt_core::SingResult) -> PyResult<Self> {
        Ok(Self {
            pcm: Py::new(py, AudioSamples::from_vec(res.pcm))?,
            sample_rate: res.sample_rate,
            duration: res.duration,
            curves: LazyCurvesDict::new(res.curves),
            plan: LazyPyDict::new(res.plan),
            ground_truth: LazyPyDict::new(res.ground_truth),
            score: LazyPyDict::new(res.score),
            meta: LazyPyDict::new(res.meta),
        })
    }
}

#[pymethods]
impl SingResult {
    #[getter]
    pub fn ground_truth<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        self.ground_truth.get(py)
    }

    #[getter]
    pub fn curves<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        self.curves.get(py)
    }

    #[getter]
    pub fn meta<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        self.meta.get(py)
    }

    #[getter]
    pub fn plan<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        self.plan.get(py)
    }

    #[getter]
    pub fn score<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        self.score.get(py)
    }

    pub fn to_dict<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let d = PyDict::new(py);
        d.set_item("pcm", self.pcm.bind(py))?;
        d.set_item("sample_rate", self.sample_rate)?;
        d.set_item("duration", self.duration)?;
        d.set_item("ground_truth", self.ground_truth.get(py)?)?;
        d.set_item("curves", self.curves.get(py)?)?;
        d.set_item("meta", self.meta.get(py)?)?;
        d.set_item("plan", self.plan.get(py)?)?;
        d.set_item("score", self.score.get(py)?)?;
        Ok(d)
    }

    pub fn __repr__(&self, py: Python<'_>) -> String {
        let n = self.pcm.bind(py).get().__len__();
        format!(
            "SingResult(samples={}, sample_rate={}, duration={:.3}s)",
            n, self.sample_rate, self.duration
        )
    }

    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        visit.call(&self.pcm)?;
        self.curves.traverse(&visit)?;
        self.plan.traverse(&visit)?;
        self.ground_truth.traverse(&visit)?;
        self.score.traverse(&visit)?;
        self.meta.traverse(&visit)?;
        Ok(())
    }
}

/// Singing + WAV + Praat TextGrid + TSV output returned by `sing_to_wav()`.
#[pyclass(frozen, module = "klatt_lf_synth")]
pub struct SingWavResult {
    #[pyo3(get)]
    pub pcm: Py<AudioSamples>,
    #[pyo3(get)]
    pub sample_rate: u32,
    #[pyo3(get)]
    pub duration: f64,
    #[pyo3(get)]
    pub wav: Py<PyBytes>,
    #[pyo3(get)]
    pub text_grid: Py<PyString>,
    #[pyo3(get)]
    pub tsv: Py<PyString>,
    curves: LazyCurvesDict,
    plan: LazyPyDict,
    ground_truth: LazyPyDict,
    score: LazyPyDict,
    meta: LazyPyDict,
}

impl SingWavResult {
    fn from_core(py: Python<'_>, res: klatt_core::SingToWavResult) -> PyResult<Self> {
        Ok(Self {
            pcm: Py::new(py, AudioSamples::from_vec(res.pcm))?,
            sample_rate: res.sample_rate,
            duration: res.duration,
            wav: PyBytes::new(py, &res.wav).unbind(),
            text_grid: PyString::new(py, &res.text_grid).unbind(),
            tsv: PyString::new(py, &res.tsv).unbind(),
            curves: LazyCurvesDict::new(res.curves),
            plan: LazyPyDict::new(res.plan),
            ground_truth: LazyPyDict::new(res.ground_truth),
            score: LazyPyDict::new(res.score),
            meta: LazyPyDict::new(res.meta),
        })
    }
}

#[pymethods]
impl SingWavResult {
    #[getter]
    pub fn ground_truth<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        self.ground_truth.get(py)
    }

    #[getter]
    pub fn curves<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        self.curves.get(py)
    }

    #[getter]
    pub fn meta<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        self.meta.get(py)
    }

    #[getter]
    pub fn plan<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        self.plan.get(py)
    }

    #[getter]
    pub fn score<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        self.score.get(py)
    }

    pub fn to_dict<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let d = PyDict::new(py);
        d.set_item("pcm", self.pcm.bind(py))?;
        d.set_item("sample_rate", self.sample_rate)?;
        d.set_item("duration", self.duration)?;
        d.set_item("wav", self.wav.bind(py))?;
        d.set_item("text_grid", self.text_grid.bind(py))?;
        d.set_item("tsv", self.tsv.bind(py))?;
        d.set_item("ground_truth", self.ground_truth.get(py)?)?;
        d.set_item("curves", self.curves.get(py)?)?;
        d.set_item("meta", self.meta.get(py)?)?;
        d.set_item("plan", self.plan.get(py)?)?;
        d.set_item("score", self.score.get(py)?)?;
        Ok(d)
    }

    pub fn __repr__(&self, py: Python<'_>) -> String {
        let n = self.pcm.bind(py).get().__len__();
        let wav_len = self.wav.bind(py).as_bytes().len();
        format!(
            "SingWavResult(samples={}, sample_rate={}, duration={:.3}s, wav_bytes={})",
            n, self.sample_rate, self.duration, wav_len
        )
    }

    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        visit.call(&self.pcm)?;
        visit.call(&self.wav)?;
        visit.call(&self.text_grid)?;
        visit.call(&self.tsv)?;
        self.curves.traverse(&visit)?;
        self.plan.traverse(&visit)?;
        self.ground_truth.traverse(&visit)?;
        self.score.traverse(&visit)?;
        self.meta.traverse(&visit)?;
        Ok(())
    }
}

/// Low-level DSP synthesis output returned by `synthesize_from_plan()`.
#[pyclass(frozen, module = "klatt_lf_synth")]
pub struct PlanSynthResult {
    #[pyo3(get)]
    pub pcm: Py<AudioSamples>,
    #[pyo3(get)]
    pub sample_rate: u32,
    #[pyo3(get)]
    pub duration: f64,
    curves: LazyCurvesDict,
}

impl PlanSynthResult {
    fn from_output(py: Python<'_>, out: SynthesisOutput) -> PyResult<Self> {
        Ok(Self {
            pcm: Py::new(py, AudioSamples::from_vec(out.pcm))?,
            sample_rate: out.sample_rate,
            duration: out.duration,
            curves: LazyCurvesDict::new(out.curves),
        })
    }
}

#[pymethods]
impl PlanSynthResult {
    #[getter]
    pub fn curves<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        self.curves.get(py)
    }

    pub fn to_dict<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let d = PyDict::new(py);
        d.set_item("pcm", self.pcm.bind(py))?;
        d.set_item("sample_rate", self.sample_rate)?;
        d.set_item("duration", self.duration)?;
        d.set_item("curves", self.curves.get(py)?)?;
        Ok(d)
    }

    pub fn __repr__(&self, py: Python<'_>) -> String {
        let n = self.pcm.bind(py).get().__len__();
        format!(
            "PlanSynthResult(samples={}, sample_rate={}, duration={:.3}s)",
            n, self.sample_rate, self.duration
        )
    }

    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        visit.call(&self.pcm)?;
        self.curves.traverse(&visit)?;
        Ok(())
    }
}

/// Stereo ensemble / auto-double-track output returned by `sing_ensemble()` and `sing_auto_double_track()`.
#[pyclass(frozen, module = "klatt_lf_synth")]
pub struct StereoSingResult {
    #[pyo3(get)]
    pub pcm_left: Py<AudioSamples>,
    #[pyo3(get)]
    pub pcm_right: Py<AudioSamples>,
    #[pyo3(get)]
    pub interleaved_stereo: Py<AudioSamples>,
    #[pyo3(get)]
    pub sample_rate: u32,
    #[pyo3(get)]
    pub duration: f64,
    stems: Option<Vec<Py<SingResult>>>,
}

impl StereoSingResult {
    fn from_core(py: Python<'_>, res: klatt_core::StereoSingResult) -> PyResult<Self> {
        let stems = match res.stems {
            Some(list) => {
                let mut out = Vec::with_capacity(list.len());
                for item in list {
                    out.push(Py::new(py, SingResult::from_core(py, item)?)?);
                }
                Some(out)
            }
            None => None,
        };
        Ok(Self {
            pcm_left: Py::new(py, AudioSamples::from_vec(res.pcm_left))?,
            pcm_right: Py::new(py, AudioSamples::from_vec(res.pcm_right))?,
            interleaved_stereo: Py::new(py, AudioSamples::from_vec(res.interleaved_stereo))?,
            sample_rate: res.sample_rate,
            duration: res.duration,
            stems,
        })
    }
}

#[pymethods]
impl StereoSingResult {
    #[getter]
    pub fn stems<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyList>>> {
        match &self.stems {
            Some(items) => {
                let list = PyList::empty(py);
                for s in items {
                    list.append(s.bind(py))?;
                }
                Ok(Some(list))
            }
            None => Ok(None),
        }
    }

    pub fn to_dict<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let d = PyDict::new(py);
        d.set_item("pcm_left", self.pcm_left.bind(py))?;
        d.set_item("pcm_right", self.pcm_right.bind(py))?;
        d.set_item("interleaved_stereo", self.interleaved_stereo.bind(py))?;
        d.set_item("sample_rate", self.sample_rate)?;
        d.set_item("duration", self.duration)?;
        match self.stems(py)? {
            Some(s) => d.set_item("stems", s)?,
            None => d.set_item("stems", py.None())?,
        }
        Ok(d)
    }

    pub fn __repr__(&self, py: Python<'_>) -> String {
        let n = self.pcm_left.bind(py).get().__len__();
        format!(
            "StereoSingResult(frames={}, sample_rate={}, duration={:.3}s)",
            n, self.sample_rate, self.duration
        )
    }

    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        visit.call(&self.pcm_left)?;
        visit.call(&self.pcm_right)?;
        visit.call(&self.interleaved_stereo)?;
        if let Some(ref stems) = self.stems {
            for s in stems {
                visit.call(s)?;
            }
        }
        Ok(())
    }
}

// ============================================================================
// 3. Pythonic Top-Level Synthesis, Singing, VoicePrint & Utility Functions
// ============================================================================

fn parse_singing_score_arg(
    py: Python<'_>,
    score: &Bound<'_, PyAny>,
) -> PyResult<SingingScoreInput> {
    if let Ok(s) = score.downcast::<PyString>() {
        return Ok(SingingScoreInput::Dsl(s.to_str()?.to_owned()));
    }
    if score.is_instance_of::<PyDict>() {
        let json_val = py_to_json_value(py, score, true)?;
        let vocal_score: VocalScore = serde_json::from_value(json_val)
            .map_err(|e| PyValueError::new_err(format!("Invalid singing score dictionary: {e}")))?;
        return Ok(SingingScoreInput::Score(vocal_score));
    }
    Err(PyTypeError::new_err(
        "score must be a Jianpu/DSL str or a VocalScore dict",
    ))
}

#[allow(clippy::too_many_arguments)]
fn run_speak_impl(
    py: Python<'_>,
    text: &str,
    options: Option<&Bound<'_, PyDict>>,
    lang: Option<&Bound<'_, PyAny>>,
    voice: Option<&Bound<'_, PyAny>>,
    speed: Option<&Bound<'_, PyAny>>,
    sample_rate: Option<&Bound<'_, PyAny>>,
    voice_print: Option<&Bound<'_, PyAny>>,
    voice_slice: Option<&Bound<'_, PyAny>>,
    kwargs: Option<&Bound<'_, PyDict>>,
) -> PyResult<SynthResult> {
    let explicit = [
        ("lang", lang),
        ("voice", voice),
        ("speed", speed),
        ("sampleRate", sample_rate),
        ("voicePrint", voice_print),
        ("voiceSlice", voice_slice),
    ];
    let (mut opts, vp, vs): (Option<SynthesizeOptions>, _, _) =
        deserialize_merged_options_with_vp(py, options, &explicit, kwargs)?;
    if let Some(ref mut o) = opts {
        o.voice_print = vp;
        o.voice_slice = vs;
    }
    let text_owned = text.to_owned();
    let res = py
        .allow_threads(move || klatt_core::synthesize(&text_owned, opts.as_ref()))
        .map_err(PyValueError::new_err)?;
    SynthResult::from_multilingual(py, res)
}

#[allow(clippy::too_many_arguments)]
fn run_speak_to_wav_impl(
    py: Python<'_>,
    text: &str,
    options: Option<&Bound<'_, PyDict>>,
    lang: Option<&Bound<'_, PyAny>>,
    voice: Option<&Bound<'_, PyAny>>,
    speed: Option<&Bound<'_, PyAny>>,
    sample_rate: Option<&Bound<'_, PyAny>>,
    bit_depth: Option<&Bound<'_, PyAny>>,
    dither: Option<&Bound<'_, PyAny>>,
    voice_print: Option<&Bound<'_, PyAny>>,
    voice_slice: Option<&Bound<'_, PyAny>>,
    kwargs: Option<&Bound<'_, PyDict>>,
) -> PyResult<SynthWavResult> {
    let explicit = [
        ("lang", lang),
        ("voice", voice),
        ("speed", speed),
        ("sampleRate", sample_rate),
        ("bitDepth", bit_depth),
        ("dither", dither),
        ("voicePrint", voice_print),
        ("voiceSlice", voice_slice),
    ];
    let (mut opts, vp, vs): (Option<SynthesizeToWavOptions>, _, _) =
        deserialize_merged_options_with_vp(py, options, &explicit, kwargs)?;
    if let Some(ref mut o) = opts {
        o.voice_print = vp;
        o.voice_slice = vs;
    }
    let text_owned = text.to_owned();
    let res = py
        .allow_threads(move || klatt_core::synthesize_to_wav(&text_owned, opts.as_ref()))
        .map_err(PyValueError::new_err)?;
    SynthWavResult::from_multilingual(py, res)
}

/// Synthesize speech from Mandarin Hanzi/Pinyin, Japanese Kana/Romaji/Kanji,
/// American English text/ARPAbet, universal tonal IPA/X-SAMPA, or inline code-switched text.
#[pyfunction]
#[pyo3(signature = (
    text,
    options = None,
    *,
    lang = None,
    voice = None,
    speed = None,
    sample_rate = None,
    voice_print = None,
    voice_slice = None,
    **kwargs
))]
#[allow(clippy::too_many_arguments)]
pub fn speak(
    py: Python<'_>,
    text: &str,
    options: Option<&Bound<'_, PyDict>>,
    lang: Option<&Bound<'_, PyAny>>,
    voice: Option<&Bound<'_, PyAny>>,
    speed: Option<&Bound<'_, PyAny>>,
    sample_rate: Option<&Bound<'_, PyAny>>,
    voice_print: Option<&Bound<'_, PyAny>>,
    voice_slice: Option<&Bound<'_, PyAny>>,
    kwargs: Option<&Bound<'_, PyDict>>,
) -> PyResult<SynthResult> {
    run_speak_impl(
        py,
        text,
        options,
        lang,
        voice,
        speed,
        sample_rate,
        voice_print,
        voice_slice,
        kwargs,
    )
}

/// Synonym alias for [`speak`].
#[pyfunction]
#[pyo3(signature = (
    text,
    options = None,
    *,
    lang = None,
    voice = None,
    speed = None,
    sample_rate = None,
    voice_print = None,
    voice_slice = None,
    **kwargs
))]
#[allow(clippy::too_many_arguments)]
pub fn synthesize(
    py: Python<'_>,
    text: &str,
    options: Option<&Bound<'_, PyDict>>,
    lang: Option<&Bound<'_, PyAny>>,
    voice: Option<&Bound<'_, PyAny>>,
    speed: Option<&Bound<'_, PyAny>>,
    sample_rate: Option<&Bound<'_, PyAny>>,
    voice_print: Option<&Bound<'_, PyAny>>,
    voice_slice: Option<&Bound<'_, PyAny>>,
    kwargs: Option<&Bound<'_, PyDict>>,
) -> PyResult<SynthResult> {
    run_speak_impl(
        py,
        text,
        options,
        lang,
        voice,
        speed,
        sample_rate,
        voice_print,
        voice_slice,
        kwargs,
    )
}

/// Synthesize speech and serialize paired RIFF WAVE audio bytes + Praat `.TextGrid` + `.tsv` labels.
#[pyfunction]
#[pyo3(signature = (
    text,
    options = None,
    *,
    lang = None,
    voice = None,
    speed = None,
    sample_rate = None,
    bit_depth = None,
    dither = None,
    voice_print = None,
    voice_slice = None,
    **kwargs
))]
#[allow(clippy::too_many_arguments)]
pub fn speak_to_wav(
    py: Python<'_>,
    text: &str,
    options: Option<&Bound<'_, PyDict>>,
    lang: Option<&Bound<'_, PyAny>>,
    voice: Option<&Bound<'_, PyAny>>,
    speed: Option<&Bound<'_, PyAny>>,
    sample_rate: Option<&Bound<'_, PyAny>>,
    bit_depth: Option<&Bound<'_, PyAny>>,
    dither: Option<&Bound<'_, PyAny>>,
    voice_print: Option<&Bound<'_, PyAny>>,
    voice_slice: Option<&Bound<'_, PyAny>>,
    kwargs: Option<&Bound<'_, PyDict>>,
) -> PyResult<SynthWavResult> {
    run_speak_to_wav_impl(
        py,
        text,
        options,
        lang,
        voice,
        speed,
        sample_rate,
        bit_depth,
        dither,
        voice_print,
        voice_slice,
        kwargs,
    )
}

/// Synonym alias for [`speak_to_wav`].
#[pyfunction]
#[pyo3(signature = (
    text,
    options = None,
    *,
    lang = None,
    voice = None,
    speed = None,
    sample_rate = None,
    bit_depth = None,
    dither = None,
    voice_print = None,
    voice_slice = None,
    **kwargs
))]
#[allow(clippy::too_many_arguments)]
pub fn synthesize_to_wav(
    py: Python<'_>,
    text: &str,
    options: Option<&Bound<'_, PyDict>>,
    lang: Option<&Bound<'_, PyAny>>,
    voice: Option<&Bound<'_, PyAny>>,
    speed: Option<&Bound<'_, PyAny>>,
    sample_rate: Option<&Bound<'_, PyAny>>,
    bit_depth: Option<&Bound<'_, PyAny>>,
    dither: Option<&Bound<'_, PyAny>>,
    voice_print: Option<&Bound<'_, PyAny>>,
    voice_slice: Option<&Bound<'_, PyAny>>,
    kwargs: Option<&Bound<'_, PyDict>>,
) -> PyResult<SynthWavResult> {
    run_speak_to_wav_impl(
        py,
        text,
        options,
        lang,
        voice,
        speed,
        sample_rate,
        bit_depth,
        dither,
        voice_print,
        voice_slice,
        kwargs,
    )
}

/// Synthesize speech directly from universal tonal IPA or ASCII X-SAMPA notation.
#[pyfunction]
#[pyo3(signature = (
    ipa_text,
    options = None,
    *,
    format = None,
    voice = None,
    f0 = None,
    vt_scale = None,
    speed = None,
    sample_rate = None,
    voice_print = None,
    voice_slice = None,
    **kwargs
))]
#[allow(clippy::too_many_arguments)]
pub fn synthesize_ipa(
    py: Python<'_>,
    ipa_text: &str,
    options: Option<&Bound<'_, PyDict>>,
    format: Option<&Bound<'_, PyAny>>,
    voice: Option<&Bound<'_, PyAny>>,
    f0: Option<&Bound<'_, PyAny>>,
    vt_scale: Option<&Bound<'_, PyAny>>,
    speed: Option<&Bound<'_, PyAny>>,
    sample_rate: Option<&Bound<'_, PyAny>>,
    voice_print: Option<&Bound<'_, PyAny>>,
    voice_slice: Option<&Bound<'_, PyAny>>,
    kwargs: Option<&Bound<'_, PyDict>>,
) -> PyResult<SynthResult> {
    let explicit = [
        ("format", format),
        ("voice", voice),
        ("f0", f0),
        ("vtScale", vt_scale),
        ("speed", speed),
        ("sampleRate", sample_rate),
        ("voicePrint", voice_print),
        ("voiceSlice", voice_slice),
    ];
    let (mut opts, vp, vs): (Option<SynthesizeIpaOptions>, _, _) =
        deserialize_merged_options_with_vp(py, options, &explicit, kwargs)?;
    if let Some(ref mut o) = opts {
        o.voice_print = vp;
        o.voice_slice = vs;
    }
    let ipa_owned = ipa_text.to_owned();
    let res = py
        .allow_threads(move || klatt_core::synthesize_ipa(&ipa_owned, opts.as_ref()))
        .map_err(PyValueError::new_err)?;
    SynthResult::from_ipa(py, res)
}

/// Synthesize speech + RIFF WAVE + Praat `.TextGrid` + `.tsv` directly from universal tonal IPA or X-SAMPA.
#[pyfunction]
#[pyo3(signature = (
    ipa_text,
    options = None,
    *,
    format = None,
    voice = None,
    f0 = None,
    vt_scale = None,
    speed = None,
    sample_rate = None,
    bit_depth = None,
    dither = None,
    voice_print = None,
    voice_slice = None,
    **kwargs
))]
#[allow(clippy::too_many_arguments)]
pub fn synthesize_ipa_to_wav(
    py: Python<'_>,
    ipa_text: &str,
    options: Option<&Bound<'_, PyDict>>,
    format: Option<&Bound<'_, PyAny>>,
    voice: Option<&Bound<'_, PyAny>>,
    f0: Option<&Bound<'_, PyAny>>,
    vt_scale: Option<&Bound<'_, PyAny>>,
    speed: Option<&Bound<'_, PyAny>>,
    sample_rate: Option<&Bound<'_, PyAny>>,
    bit_depth: Option<&Bound<'_, PyAny>>,
    dither: Option<&Bound<'_, PyAny>>,
    voice_print: Option<&Bound<'_, PyAny>>,
    voice_slice: Option<&Bound<'_, PyAny>>,
    kwargs: Option<&Bound<'_, PyDict>>,
) -> PyResult<SynthWavResult> {
    let explicit = [
        ("format", format),
        ("voice", voice),
        ("f0", f0),
        ("vtScale", vt_scale),
        ("speed", speed),
        ("sampleRate", sample_rate),
        ("bitDepth", bit_depth),
        ("dither", dither),
        ("voicePrint", voice_print),
        ("voiceSlice", voice_slice),
    ];
    let (mut opts, vp, vs): (Option<SynthesizeIpaToWavOptions>, _, _) =
        deserialize_merged_options_with_vp(py, options, &explicit, kwargs)?;
    if let Some(ref mut o) = opts {
        o.voice_print = vp;
        o.voice_slice = vs;
    }
    let ipa_owned = ipa_text.to_owned();
    let res = py
        .allow_threads(move || klatt_core::synthesize_ipa_to_wav(&ipa_owned, opts.as_ref()))
        .map_err(PyValueError::new_err)?;
    SynthWavResult::from_ipa(py, res)
}

/// Synthesize physical singing voice from a Jianpu/Slash-DSL string or `VocalScore` dictionary.
#[pyfunction]
#[pyo3(signature = (
    score,
    options = None,
    *,
    voice = None,
    style = None,
    bpm = None,
    lang = None,
    tone_mode = None,
    transpose_semitones = None,
    f1_tracking = None,
    auto_dynamics = None,
    vibrato = None,
    vt_scale = None,
    rd_bias = None,
    noise_floor_db = OptionalArg::Omitted,
    clear_noise_floor = None,
    seed = None,
    lead_silence_sec = None,
    tail_silence_sec = None,
    sample_rate = None,
    oversample = None,
    principles = None,
    max_duration_sec = None,
    is_singing = None,
    voice_print = None,
    voice_slice = None,
    **kwargs
))]
#[allow(clippy::too_many_arguments)]
pub fn sing(
    py: Python<'_>,
    score: &Bound<'_, PyAny>,
    options: Option<&Bound<'_, PyDict>>,
    voice: Option<&Bound<'_, PyAny>>,
    style: Option<&Bound<'_, PyAny>>,
    bpm: Option<&Bound<'_, PyAny>>,
    lang: Option<&Bound<'_, PyAny>>,
    tone_mode: Option<&Bound<'_, PyAny>>,
    transpose_semitones: Option<&Bound<'_, PyAny>>,
    f1_tracking: Option<&Bound<'_, PyAny>>,
    auto_dynamics: Option<&Bound<'_, PyAny>>,
    vibrato: Option<&Bound<'_, PyAny>>,
    vt_scale: Option<&Bound<'_, PyAny>>,
    rd_bias: Option<&Bound<'_, PyAny>>,
    noise_floor_db: OptionalArg<'_>,
    clear_noise_floor: Option<&Bound<'_, PyAny>>,
    seed: Option<&Bound<'_, PyAny>>,
    lead_silence_sec: Option<&Bound<'_, PyAny>>,
    tail_silence_sec: Option<&Bound<'_, PyAny>>,
    sample_rate: Option<&Bound<'_, PyAny>>,
    oversample: Option<&Bound<'_, PyAny>>,
    principles: Option<&Bound<'_, PyAny>>,
    max_duration_sec: Option<&Bound<'_, PyAny>>,
    is_singing: Option<&Bound<'_, PyAny>>,
    voice_print: Option<&Bound<'_, PyAny>>,
    voice_slice: Option<&Bound<'_, PyAny>>,
    kwargs: Option<&Bound<'_, PyDict>>,
) -> PyResult<SingResult> {
    let score_input = parse_singing_score_arg(py, score)?;
    let explicit = [
        ("voice", voice),
        ("style", style),
        ("bpm", bpm),
        ("lang", lang),
        ("toneMode", tone_mode),
        ("transposeSemitones", transpose_semitones),
        ("f1Tracking", f1_tracking),
        ("autoDynamics", auto_dynamics),
        ("vibrato", vibrato),
        ("vtScale", vt_scale),
        ("rdBias", rd_bias),
        ("clearNoiseFloor", clear_noise_floor),
        ("seed", seed),
        ("leadSilenceSec", lead_silence_sec),
        ("tailSilenceSec", tail_silence_sec),
        ("sampleRate", sample_rate),
        ("oversample", oversample),
        ("principles", principles),
        ("maxDurationSec", max_duration_sec),
        ("isSinging", is_singing),
        ("voicePrint", voice_print),
        ("voiceSlice", voice_slice),
    ];
    let explicit_nf = match &noise_floor_db {
        OptionalArg::Omitted => None,
        OptionalArg::Present(v) => Some(v),
    };
    let (mut opts, vp, vs): (Option<SingOptions>, _, _) =
        deserialize_merged_sing_options_with_vp(py, options, &explicit, explicit_nf, kwargs)?;
    if let Some(ref mut o) = opts {
        o.voice_print = vp;
        o.voice_slice = vs;
    }
    let res = py
        .allow_threads(move || klatt_core::sing(&score_input, opts.as_ref()))
        .map_err(PyValueError::new_err)?;
    SingResult::from_core(py, res)
}

/// Synthesize physical singing voice and export paired RIFF WAVE + Praat `.TextGrid` + `.tsv` labels.
#[pyfunction]
#[pyo3(signature = (
    score,
    options = None,
    *,
    voice = None,
    style = None,
    bpm = None,
    lang = None,
    tone_mode = None,
    transpose_semitones = None,
    f1_tracking = None,
    auto_dynamics = None,
    vibrato = None,
    vt_scale = None,
    rd_bias = None,
    noise_floor_db = OptionalArg::Omitted,
    clear_noise_floor = None,
    seed = None,
    lead_silence_sec = None,
    tail_silence_sec = None,
    sample_rate = None,
    oversample = None,
    principles = None,
    max_duration_sec = None,
    is_singing = None,
    bit_depth = None,
    dither = None,
    text_grid_options = None,
    tsv_options = None,
    voice_print = None,
    voice_slice = None,
    **kwargs
))]
#[allow(clippy::too_many_arguments)]
pub fn sing_to_wav(
    py: Python<'_>,
    score: &Bound<'_, PyAny>,
    options: Option<&Bound<'_, PyDict>>,
    voice: Option<&Bound<'_, PyAny>>,
    style: Option<&Bound<'_, PyAny>>,
    bpm: Option<&Bound<'_, PyAny>>,
    lang: Option<&Bound<'_, PyAny>>,
    tone_mode: Option<&Bound<'_, PyAny>>,
    transpose_semitones: Option<&Bound<'_, PyAny>>,
    f1_tracking: Option<&Bound<'_, PyAny>>,
    auto_dynamics: Option<&Bound<'_, PyAny>>,
    vibrato: Option<&Bound<'_, PyAny>>,
    vt_scale: Option<&Bound<'_, PyAny>>,
    rd_bias: Option<&Bound<'_, PyAny>>,
    noise_floor_db: OptionalArg<'_>,
    clear_noise_floor: Option<&Bound<'_, PyAny>>,
    seed: Option<&Bound<'_, PyAny>>,
    lead_silence_sec: Option<&Bound<'_, PyAny>>,
    tail_silence_sec: Option<&Bound<'_, PyAny>>,
    sample_rate: Option<&Bound<'_, PyAny>>,
    oversample: Option<&Bound<'_, PyAny>>,
    principles: Option<&Bound<'_, PyAny>>,
    max_duration_sec: Option<&Bound<'_, PyAny>>,
    is_singing: Option<&Bound<'_, PyAny>>,
    bit_depth: Option<&Bound<'_, PyAny>>,
    dither: Option<&Bound<'_, PyAny>>,
    text_grid_options: Option<&Bound<'_, PyAny>>,
    tsv_options: Option<&Bound<'_, PyAny>>,
    voice_print: Option<&Bound<'_, PyAny>>,
    voice_slice: Option<&Bound<'_, PyAny>>,
    kwargs: Option<&Bound<'_, PyDict>>,
) -> PyResult<SingWavResult> {
    let score_input = parse_singing_score_arg(py, score)?;
    let explicit = [
        ("voice", voice),
        ("style", style),
        ("bpm", bpm),
        ("lang", lang),
        ("toneMode", tone_mode),
        ("transposeSemitones", transpose_semitones),
        ("f1Tracking", f1_tracking),
        ("autoDynamics", auto_dynamics),
        ("vibrato", vibrato),
        ("vtScale", vt_scale),
        ("rdBias", rd_bias),
        ("clearNoiseFloor", clear_noise_floor),
        ("seed", seed),
        ("leadSilenceSec", lead_silence_sec),
        ("tailSilenceSec", tail_silence_sec),
        ("sampleRate", sample_rate),
        ("oversample", oversample),
        ("principles", principles),
        ("maxDurationSec", max_duration_sec),
        ("isSinging", is_singing),
        ("bitDepth", bit_depth),
        ("dither", dither),
        ("textGridOptions", text_grid_options),
        ("tsvOptions", tsv_options),
        ("voicePrint", voice_print),
        ("voiceSlice", voice_slice),
    ];
    let explicit_nf = match &noise_floor_db {
        OptionalArg::Omitted => None,
        OptionalArg::Present(v) => Some(v),
    };
    let (mut opts, vp, vs): (Option<SingToWavOptions>, _, _) =
        deserialize_merged_sing_options_with_vp(py, options, &explicit, explicit_nf, kwargs)?;
    if let Some(ref mut o) = opts {
        o.sing.voice_print = vp;
        o.sing.voice_slice = vs;
    }
    let res = py
        .allow_threads(move || klatt_core::sing_to_wav(&score_input, opts.as_ref()))
        .map_err(PyValueError::new_err)?;
    SingWavResult::from_core(py, res)
}

#[allow(clippy::too_many_arguments)]
fn run_compile_singing_impl<'py>(
    py: Python<'py>,
    score: &Bound<'py, PyAny>,
    options: Option<&Bound<'py, PyDict>>,
    voice: Option<&Bound<'py, PyAny>>,
    style: Option<&Bound<'py, PyAny>>,
    bpm: Option<&Bound<'py, PyAny>>,
    lang: Option<&Bound<'py, PyAny>>,
    tone_mode: Option<&Bound<'py, PyAny>>,
    transpose_semitones: Option<&Bound<'py, PyAny>>,
    f1_tracking: Option<&Bound<'py, PyAny>>,
    auto_dynamics: Option<&Bound<'py, PyAny>>,
    vibrato: Option<&Bound<'py, PyAny>>,
    vt_scale: Option<&Bound<'py, PyAny>>,
    rd_bias: Option<&Bound<'py, PyAny>>,
    noise_floor_db: OptionalArg<'py>,
    clear_noise_floor: Option<&Bound<'py, PyAny>>,
    seed: Option<&Bound<'py, PyAny>>,
    lead_silence_sec: Option<&Bound<'py, PyAny>>,
    tail_silence_sec: Option<&Bound<'py, PyAny>>,
    voice_print: Option<&Bound<'py, PyAny>>,
    voice_slice: Option<&Bound<'py, PyAny>>,
    kwargs: Option<&Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyDict>> {
    let score_input = parse_singing_score_arg(py, score)?;
    let explicit = [
        ("voice", voice),
        ("style", style),
        ("bpm", bpm),
        ("lang", lang),
        ("toneMode", tone_mode),
        ("transposeSemitones", transpose_semitones),
        ("f1Tracking", f1_tracking),
        ("autoDynamics", auto_dynamics),
        ("vibrato", vibrato),
        ("vtScale", vt_scale),
        ("rdBias", rd_bias),
        ("clearNoiseFloor", clear_noise_floor),
        ("seed", seed),
        ("leadSilenceSec", lead_silence_sec),
        ("tailSilenceSec", tail_silence_sec),
        ("voicePrint", voice_print),
        ("voiceSlice", voice_slice),
    ];
    let explicit_nf = match &noise_floor_db {
        OptionalArg::Omitted => None,
        OptionalArg::Present(v) => Some(v),
    };
    let (mut opts, vp, vs): (Option<SingOptions>, _, _) =
        deserialize_merged_sing_options_with_vp(py, options, &explicit, explicit_nf, kwargs)?;
    if let Some(ref mut o) = opts {
        o.voice_print = vp;
        o.voice_slice = vs;
    }
    let compiled = py
        .allow_threads(move || klatt_core::compile_singing(&score_input, opts.as_ref()))
        .map_err(PyValueError::new_err)?;
    serialize_to_pydict(py, &compiled)
}

/// Compile a singing DSL string or `VocalScore` dictionary into `{plan, groundTruth, score, meta}` without rendering PCM.
#[pyfunction]
#[pyo3(signature = (
    score,
    options = None,
    *,
    voice = None,
    style = None,
    bpm = None,
    lang = None,
    tone_mode = None,
    transpose_semitones = None,
    f1_tracking = None,
    auto_dynamics = None,
    vibrato = None,
    vt_scale = None,
    rd_bias = None,
    noise_floor_db = OptionalArg::Omitted,
    clear_noise_floor = None,
    seed = None,
    lead_silence_sec = None,
    tail_silence_sec = None,
    voice_print = None,
    voice_slice = None,
    **kwargs
))]
#[allow(clippy::too_many_arguments)]
pub fn compile_singing<'py>(
    py: Python<'py>,
    score: &Bound<'py, PyAny>,
    options: Option<&Bound<'py, PyDict>>,
    voice: Option<&Bound<'py, PyAny>>,
    style: Option<&Bound<'py, PyAny>>,
    bpm: Option<&Bound<'py, PyAny>>,
    lang: Option<&Bound<'py, PyAny>>,
    tone_mode: Option<&Bound<'py, PyAny>>,
    transpose_semitones: Option<&Bound<'py, PyAny>>,
    f1_tracking: Option<&Bound<'py, PyAny>>,
    auto_dynamics: Option<&Bound<'py, PyAny>>,
    vibrato: Option<&Bound<'py, PyAny>>,
    vt_scale: Option<&Bound<'py, PyAny>>,
    rd_bias: Option<&Bound<'py, PyAny>>,
    noise_floor_db: OptionalArg<'py>,
    clear_noise_floor: Option<&Bound<'py, PyAny>>,
    seed: Option<&Bound<'py, PyAny>>,
    lead_silence_sec: Option<&Bound<'py, PyAny>>,
    tail_silence_sec: Option<&Bound<'py, PyAny>>,
    voice_print: Option<&Bound<'py, PyAny>>,
    voice_slice: Option<&Bound<'py, PyAny>>,
    kwargs: Option<&Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyDict>> {
    run_compile_singing_impl(
        py,
        score,
        options,
        voice,
        style,
        bpm,
        lang,
        tone_mode,
        transpose_semitones,
        f1_tracking,
        auto_dynamics,
        vibrato,
        vt_scale,
        rd_bias,
        noise_floor_db,
        clear_noise_floor,
        seed,
        lead_silence_sec,
        tail_silence_sec,
        voice_print,
        voice_slice,
        kwargs,
    )
}

/// Alias for [`compile_singing`].
#[pyfunction]
#[pyo3(signature = (
    score,
    options = None,
    *,
    voice = None,
    style = None,
    bpm = None,
    lang = None,
    tone_mode = None,
    transpose_semitones = None,
    f1_tracking = None,
    auto_dynamics = None,
    vibrato = None,
    vt_scale = None,
    rd_bias = None,
    noise_floor_db = OptionalArg::Omitted,
    clear_noise_floor = None,
    seed = None,
    lead_silence_sec = None,
    tail_silence_sec = None,
    voice_print = None,
    voice_slice = None,
    **kwargs
))]
#[allow(clippy::too_many_arguments)]
pub fn compile_singing_score<'py>(
    py: Python<'py>,
    score: &Bound<'py, PyAny>,
    options: Option<&Bound<'py, PyDict>>,
    voice: Option<&Bound<'py, PyAny>>,
    style: Option<&Bound<'py, PyAny>>,
    bpm: Option<&Bound<'py, PyAny>>,
    lang: Option<&Bound<'py, PyAny>>,
    tone_mode: Option<&Bound<'py, PyAny>>,
    transpose_semitones: Option<&Bound<'py, PyAny>>,
    f1_tracking: Option<&Bound<'py, PyAny>>,
    auto_dynamics: Option<&Bound<'py, PyAny>>,
    vibrato: Option<&Bound<'py, PyAny>>,
    vt_scale: Option<&Bound<'py, PyAny>>,
    rd_bias: Option<&Bound<'py, PyAny>>,
    noise_floor_db: OptionalArg<'py>,
    clear_noise_floor: Option<&Bound<'py, PyAny>>,
    seed: Option<&Bound<'py, PyAny>>,
    lead_silence_sec: Option<&Bound<'py, PyAny>>,
    tail_silence_sec: Option<&Bound<'py, PyAny>>,
    voice_print: Option<&Bound<'py, PyAny>>,
    voice_slice: Option<&Bound<'py, PyAny>>,
    kwargs: Option<&Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyDict>> {
    run_compile_singing_impl(
        py,
        score,
        options,
        voice,
        style,
        bpm,
        lang,
        tone_mode,
        transpose_semitones,
        f1_tracking,
        auto_dynamics,
        vibrato,
        vt_scale,
        rd_bias,
        noise_floor_db,
        clear_noise_floor,
        seed,
        lead_silence_sec,
        tail_silence_sec,
        voice_print,
        voice_slice,
        kwargs,
    )
}

/// Parse a Slash-DSL, Jianpu (`@key`), or MML bar-score string into a structured `VocalScore` dict.
#[pyfunction]
#[pyo3(signature = (dsl, default_bpm = None, default_lang = None))]
pub fn parse_singing_dsl<'py>(
    py: Python<'py>,
    dsl: &str,
    default_bpm: Option<f64>,
    default_lang: Option<&str>,
) -> PyResult<Bound<'py, PyDict>> {
    let score = klatt_core::parse_singing_dsl(dsl, default_bpm, default_lang)
        .map_err(PyValueError::new_err)?;
    serialize_to_pydict(py, &score)
}

/// Convert MIDI note number (e.g. `69.0`) to frequency in Hz (`440.0`).
#[pyfunction]
pub fn midi_to_hz(midi: f64) -> f64 {
    klatt_core::midi_to_hz(midi)
}

/// Convert frequency in Hz (`440.0`) to MIDI note number (`69.0`).
#[pyfunction]
pub fn hz_to_midi(hz: f64) -> f64 {
    klatt_core::hz_to_midi(hz)
}

/// Parse a scientific pitch (`"C4"`, `"F#4"`), Jianpu degree (`"1'"`, `"5,"`), MIDI, Hz, or rest (`"R"`, `"0"`) into MIDI or `None`.
#[pyfunction]
#[pyo3(signature = (pitch, key_base_midi = 60.0))]
pub fn parse_pitch_str_to_midi(pitch: &str, key_base_midi: f64) -> PyResult<Option<f64>> {
    klatt_core::parse_pitch_str_to_midi(pitch, key_base_midi).map_err(PyValueError::new_err)
}

/// Detect canonical singing language (`"zh"`, `"ja"`, `"en"`, `"ko"`, `"ipa"`) from a DSL string, `VocalScore` dict, or list of `SingingNote` dicts.
#[pyfunction]
pub fn detect_singing_language(
    py: Python<'_>,
    score_or_notes: &Bound<'_, PyAny>,
) -> PyResult<String> {
    if let Ok(dsl) = score_or_notes.downcast::<PyString>() {
        let parsed = klatt_core::parse_singing_dsl(dsl.to_str()?, None, None)
            .map_err(PyValueError::new_err)?;
        return Ok(klatt_core::detect_singing_language(&parsed.notes)
            .as_str()
            .to_owned());
    }
    if score_or_notes.is_instance_of::<PyDict>() {
        let json_val = py_to_json_value(py, score_or_notes, true)?;
        let score: VocalScore = serde_json::from_value(json_val)
            .map_err(|e| PyValueError::new_err(format!("Invalid VocalScore dictionary: {e}")))?;
        return Ok(klatt_core::detect_singing_language(&score.notes)
            .as_str()
            .to_owned());
    }
    if score_or_notes.is_instance_of::<PyList>() || score_or_notes.is_instance_of::<PyTuple>() {
        let json_val = py_to_json_value(py, score_or_notes, true)?;
        let notes: Vec<SingingNote> = serde_json::from_value(json_val)
            .map_err(|e| PyValueError::new_err(format!("Invalid SingingNote list: {e}")))?;
        return Ok(klatt_core::detect_singing_language(&notes)
            .as_str()
            .to_owned());
    }
    Err(PyTypeError::new_err(
        "score_or_notes must be a DSL str, VocalScore dict, or sequence of SingingNote dicts",
    ))
}

fn parse_vocal_score_arg(py: Python<'_>, score: &Bound<'_, PyAny>) -> PyResult<VocalScore> {
    if let Ok(s) = score.downcast::<PyString>() {
        return klatt_core::parse_singing_dsl(s.to_str()?, None, None)
            .map_err(PyValueError::new_err);
    }
    if score.is_instance_of::<PyDict>() {
        let json_val = py_to_json_value(py, score, true)?;
        let vocal_score: VocalScore = serde_json::from_value(json_val)
            .map_err(|e| PyValueError::new_err(format!("Invalid singing score dictionary: {e}")))?;
        return Ok(vocal_score);
    }
    Err(PyTypeError::new_err(
        "score must be a Jianpu/DSL str or a VocalScore dict",
    ))
}

fn parse_choir_parts_arg(py: Python<'_>, parts: &Bound<'_, PyAny>) -> PyResult<Vec<ChoirPart>> {
    let iter = parts
        .try_iter()
        .map_err(|_| PyTypeError::new_err("parts must be a sequence of ChoirPart dicts"))?;
    let mut out = Vec::new();
    for item_res in iter {
        let item = item_res?;
        let dict = item
            .downcast::<PyDict>()
            .map_err(|_| PyTypeError::new_err("Each choir part must be a dict"))?;
        let score_obj = dict.get_item("score")?.ok_or_else(|| {
            PyValueError::new_err("ChoirPart dict is missing required key 'score'")
        })?;
        let score = parse_vocal_score_arg(py, &score_obj)?;

        let mut map = serde_json::Map::with_capacity(dict.len());
        let mut part_opts_override: Option<SingOptions> = None;
        for (k, v) in dict.iter() {
            let raw_k: String = k
                .extract()
                .map_err(|_| PyTypeError::new_err("ChoirPart dictionary keys must be strings"))?;
            let camel_k = snake_to_camel(&raw_k);
            if camel_k == "score" || v.is_none() {
                continue;
            }
            if camel_k == "options" {
                let opt_dict = v
                    .downcast::<PyDict>()
                    .map_err(|_| PyTypeError::new_err("ChoirPart 'options' must be a dict"))?;
                let (mut opts, vp, vs): (Option<SingOptions>, _, _) =
                    deserialize_merged_sing_options_with_vp(py, Some(opt_dict), &[], None, None)?;
                if let Some(ref mut o) = opts {
                    o.voice_print = vp;
                    o.voice_slice = vs;
                }
                part_opts_override = opts;
                continue;
            }
            map.insert(camel_k, py_to_json_value(py, &v, true)?);
        }
        let mut part: ChoirPart = serde_json::from_value(serde_json::Value::Object(map))
            .map_err(|e| PyValueError::new_err(format!("Invalid ChoirPart dictionary: {e}")))?;
        part.score = score;
        if part_opts_override.is_some() {
            part.options = part_opts_override;
        }
        out.push(part);
    }
    Ok(out)
}

/// Synthesize a multi-part stereo choir / harmony ensemble into left, right, and interleaved stereo buffers.
#[pyfunction]
#[pyo3(signature = (
    parts,
    options = None,
    *,
    sample_rate = None,
    include_stems = None,
    normalize_peak = None,
    base_seed = None,
    **kwargs
))]
#[allow(clippy::too_many_arguments)]
pub fn sing_ensemble(
    py: Python<'_>,
    parts: &Bound<'_, PyAny>,
    options: Option<&Bound<'_, PyDict>>,
    sample_rate: Option<&Bound<'_, PyAny>>,
    include_stems: Option<&Bound<'_, PyAny>>,
    normalize_peak: Option<&Bound<'_, PyAny>>,
    base_seed: Option<&Bound<'_, PyAny>>,
    kwargs: Option<&Bound<'_, PyDict>>,
) -> PyResult<StereoSingResult> {
    let parsed_parts = parse_choir_parts_arg(py, parts)?;
    let explicit = [
        ("sampleRate", sample_rate),
        ("includeStems", include_stems),
        ("normalizePeak", normalize_peak),
        ("baseSeed", base_seed),
    ];
    let opts: Option<EnsembleOptions> = deserialize_merged_options(py, options, &explicit, kwargs)?;
    let res = py
        .allow_threads(move || klatt_core::sing_ensemble(&parsed_parts, opts))
        .map_err(PyValueError::new_err)?;
    StereoSingResult::from_core(py, res)
}

/// Synthesize a lead singing score with lush stereo Auto-Double-Tracking (ADT) layers.
#[pyfunction]
#[pyo3(signature = (
    score,
    options = None,
    adt_options = None,
    *,
    copies = None,
    spread_pan = None,
    max_delay_ms = None,
    detune_cents = None,
    formant_spread = None,
    include_center_lead = None,
    double_gain_db = None,
    voice = None,
    style = None,
    bpm = None,
    lang = None,
    noise_floor_db = OptionalArg::Omitted,
    clear_noise_floor = None,
    sample_rate = None,
    voice_print = None,
    voice_slice = None,
    **kwargs
))]
#[allow(clippy::too_many_arguments)]
pub fn sing_auto_double_track(
    py: Python<'_>,
    score: &Bound<'_, PyAny>,
    options: Option<&Bound<'_, PyDict>>,
    adt_options: Option<&Bound<'_, PyDict>>,
    copies: Option<&Bound<'_, PyAny>>,
    spread_pan: Option<&Bound<'_, PyAny>>,
    max_delay_ms: Option<&Bound<'_, PyAny>>,
    detune_cents: Option<&Bound<'_, PyAny>>,
    formant_spread: Option<&Bound<'_, PyAny>>,
    include_center_lead: Option<&Bound<'_, PyAny>>,
    double_gain_db: Option<&Bound<'_, PyAny>>,
    voice: Option<&Bound<'_, PyAny>>,
    style: Option<&Bound<'_, PyAny>>,
    bpm: Option<&Bound<'_, PyAny>>,
    lang: Option<&Bound<'_, PyAny>>,
    noise_floor_db: OptionalArg<'_>,
    clear_noise_floor: Option<&Bound<'_, PyAny>>,
    sample_rate: Option<&Bound<'_, PyAny>>,
    voice_print: Option<&Bound<'_, PyAny>>,
    voice_slice: Option<&Bound<'_, PyAny>>,
    kwargs: Option<&Bound<'_, PyDict>>,
) -> PyResult<StereoSingResult> {
    let vocal_score = parse_vocal_score_arg(py, score)?;
    let base_explicit = [
        ("voice", voice),
        ("style", style),
        ("bpm", bpm),
        ("lang", lang),
        ("clearNoiseFloor", clear_noise_floor),
        ("sampleRate", sample_rate),
        ("voicePrint", voice_print),
        ("voiceSlice", voice_slice),
    ];
    let explicit_nf = match &noise_floor_db {
        OptionalArg::Omitted => None,
        OptionalArg::Present(v) => Some(v),
    };
    let (mut base_opts, vp, vs): (Option<SingOptions>, _, _) =
        deserialize_merged_sing_options_with_vp(py, options, &base_explicit, explicit_nf, kwargs)?;
    if let Some(ref mut o) = base_opts {
        o.voice_print = vp;
        o.voice_slice = vs;
    }
    let adt_explicit = [
        ("copies", copies),
        ("spreadPan", spread_pan),
        ("maxDelayMs", max_delay_ms),
        ("detuneCents", detune_cents),
        ("formantSpread", formant_spread),
        ("includeCenterLead", include_center_lead),
        ("doubleGainDb", double_gain_db),
    ];
    let adt: Option<AutoDoubleTrackOptions> =
        deserialize_merged_options(py, adt_options, &adt_explicit, None)?;
    let res = py
        .allow_threads(move || klatt_core::sing_auto_double_track(&vocal_score, base_opts, adt))
        .map_err(PyValueError::new_err)?;
    StereoSingResult::from_core(py, res)
}

/// Import a Standard MIDI File (SMF 0/1) vocal track with tempo map, lyrics, pitch bend, and CC11/CC1 into a `VocalScore` dict.
#[pyfunction]
#[pyo3(signature = (
    smf_bytes,
    options = None,
    *,
    track = None,
    channel = None,
    default_lang = None,
    pitch_bend_range_cents = None,
    overlap_policy = None,
    default_voice = None,
    default_style = None,
    **kwargs
))]
#[allow(clippy::too_many_arguments)]
pub fn import_midi_vocal<'py>(
    py: Python<'py>,
    smf_bytes: &[u8],
    options: Option<&Bound<'py, PyDict>>,
    track: Option<&Bound<'py, PyAny>>,
    channel: Option<&Bound<'py, PyAny>>,
    default_lang: Option<&Bound<'py, PyAny>>,
    pitch_bend_range_cents: Option<&Bound<'py, PyAny>>,
    overlap_policy: Option<&Bound<'py, PyAny>>,
    default_voice: Option<&Bound<'py, PyAny>>,
    default_style: Option<&Bound<'py, PyAny>>,
    kwargs: Option<&Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyDict>> {
    let explicit = [
        ("track", track),
        ("channel", channel),
        ("defaultLang", default_lang),
        ("pitchBendRangeCents", pitch_bend_range_cents),
        ("overlapPolicy", overlap_policy),
        ("defaultVoice", default_voice),
        ("defaultStyle", default_style),
    ];
    let opts: Option<MidiImportOptions> =
        deserialize_merged_options(py, options, &explicit, kwargs)?;
    let raw = smf_bytes.to_vec();
    let score = py
        .allow_threads(move || klatt_core::import_midi_vocal(&raw, opts))
        .map_err(PyValueError::new_err)?;
    serialize_to_pydict(py, &score)
}

/// Encode stereo left/right PCM channels into 16-bit 2-channel interleaved RIFF WAVE bytes.
#[pyfunction]
#[pyo3(signature = (left, right, sample_rate = 24000, dither = false))]
pub fn encode_wav_stereo<'py>(
    py: Python<'py>,
    left: &Bound<'py, PyAny>,
    right: &Bound<'py, PyAny>,
    sample_rate: u32,
    dither: bool,
) -> PyResult<Bound<'py, PyBytes>> {
    let l_vec = extract_f32_pcm(py, left)?;
    let r_vec = extract_f32_pcm(py, right)?;
    let wav = py
        .allow_threads(move || klatt_core::encode_wav_stereo(&l_vec, &r_vec, sample_rate, dither));
    Ok(PyBytes::new(py, &wav))
}

/// Export a `SingingGroundTruth` dictionary into standard or enhanced karaoke LRC lyrics format.
#[pyfunction]
#[pyo3(signature = (
    ground_truth,
    options = None,
    *,
    title = None,
    artist = None,
    enhanced_word_tags = None,
    line_gap_sec = None,
    **kwargs
))]
#[allow(clippy::too_many_arguments)]
pub fn singing_ground_truth_to_lrc(
    py: Python<'_>,
    ground_truth: &Bound<'_, PyDict>,
    options: Option<&Bound<'_, PyDict>>,
    title: Option<&Bound<'_, PyAny>>,
    artist: Option<&Bound<'_, PyAny>>,
    enhanced_word_tags: Option<&Bound<'_, PyAny>>,
    line_gap_sec: Option<&Bound<'_, PyAny>>,
    kwargs: Option<&Bound<'_, PyDict>>,
) -> PyResult<String> {
    let gt_val = py_to_json_value(py, ground_truth.as_any(), true)?;
    let sgt: SingingGroundTruth = serde_json::from_value(gt_val).map_err(|e| {
        PyValueError::new_err(format!("Invalid SingingGroundTruth dictionary: {e}"))
    })?;
    let explicit = [
        ("title", title),
        ("artist", artist),
        ("enhancedWordTags", enhanced_word_tags),
        ("lineGapSec", line_gap_sec),
    ];
    let opts: Option<LrcExportOptions> =
        deserialize_merged_options(py, options, &explicit, kwargs)?;
    Ok(klatt_core::singing_ground_truth_to_lrc(&sgt, opts.as_ref()))
}

/// Export a `SingingGroundTruth` dictionary into ASS (`.ass`) karaoke subtitles with `{\k<cs>}` tags.
#[pyfunction]
#[pyo3(signature = (
    ground_truth,
    options = None,
    *,
    title = None,
    font_name = None,
    font_size = None,
    line_gap_sec = None,
    **kwargs
))]
#[allow(clippy::too_many_arguments)]
pub fn singing_ground_truth_to_ass(
    py: Python<'_>,
    ground_truth: &Bound<'_, PyDict>,
    options: Option<&Bound<'_, PyDict>>,
    title: Option<&Bound<'_, PyAny>>,
    font_name: Option<&Bound<'_, PyAny>>,
    font_size: Option<&Bound<'_, PyAny>>,
    line_gap_sec: Option<&Bound<'_, PyAny>>,
    kwargs: Option<&Bound<'_, PyDict>>,
) -> PyResult<String> {
    let gt_val = py_to_json_value(py, ground_truth.as_any(), true)?;
    let sgt: SingingGroundTruth = serde_json::from_value(gt_val).map_err(|e| {
        PyValueError::new_err(format!("Invalid SingingGroundTruth dictionary: {e}"))
    })?;
    let explicit = [
        ("title", title),
        ("fontName", font_name),
        ("fontSize", font_size),
        ("lineGapSec", line_gap_sec),
    ];
    let opts: Option<AssExportOptions> =
        deserialize_merged_options(py, options, &explicit, kwargs)?;
    Ok(klatt_core::singing_ground_truth_to_ass(&sgt, opts.as_ref()))
}

/// Extract an acoustic `VoicePrint` dictionary from any mono PCM buffer or float sequence.
#[pyfunction]
#[pyo3(signature = (pcm, sample_rate = 24000, options = None, **kwargs))]
pub fn extract_voice_print<'py>(
    py: Python<'py>,
    pcm: &Bound<'py, PyAny>,
    sample_rate: u32,
    options: Option<&Bound<'py, PyDict>>,
    kwargs: Option<&Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyDict>> {
    let pcm_vec = extract_f32_pcm(py, pcm)?;
    let opts: Option<ExtractVoicePrintOptions> =
        deserialize_merged_options(py, options, &[], kwargs)?;
    let vp = py.allow_threads(move || {
        klatt_core::extract_voice_print(&pcm_vec, sample_rate, opts.as_ref())
    });
    serialize_to_pydict(py, &vp)
}

/// Detect canonical language/notation code (`"zh"`, `"ja"`, `"en"`, `"ko"`, `"ipa"`).
#[pyfunction]
#[pyo3(signature = (text, hint = None))]
pub fn detect_language(text: &str, hint: Option<&str>) -> String {
    klatt_core::detect_language(text, hint).as_str().to_owned()
}

/// Normalize BCP-47 / human language aliases to `"zh"`, `"ja"`, `"en"`, `"ko"`, `"ipa"`, or `None` if unknown.
#[pyfunction]
#[pyo3(signature = (lang = None))]
pub fn normalize_language_code(lang: Option<&str>) -> Option<String> {
    lang.and_then(klatt_core::normalize_language_code)
        .map(|code| code.as_str().to_owned())
}

/// Segment an inline code-switched utterance into language-tagged spans (`[{"lang", "text", "pauseAfterSec"}, ...]`).
#[pyfunction]
pub fn segment_code_switched_utterance<'py>(
    py: Python<'py>,
    text: &str,
) -> PyResult<Bound<'py, PyList>> {
    let spans = klatt_core::segment_code_switched_utterance(text);
    serialize_to_pylist(py, &spans)
}

/// Convert Mandarin Hanzi or numeric text into tone-numbered Pinyin with polyphone disambiguation.
#[pyfunction]
pub fn hanzi_to_pinyin(text: &str) -> String {
    klatt_core::hanzi_to_pinyin(text)
}

/// Convert ASCII X-SAMPA phonetic notation into canonical Unicode IPA.
#[pyfunction]
pub fn xsampa_to_ipa(xsampa: &str) -> String {
    klatt_core::xsampa_to_ipa(xsampa)
}

/// Return `True` if `text` contains unambiguous universal tonal/cross-linguistic IPA notation.
#[pyfunction]
pub fn is_universal_ipa_string(text: &str) -> bool {
    klatt_core::is_universal_ipa_string(text)
}

/// Extract canonical compilable text from a preset dictionary or string.
#[pyfunction]
#[pyo3(signature = (item, lang = None))]
pub fn extract_preset_input(
    py: Python<'_>,
    item: Option<&Bound<'_, PyAny>>,
    lang: Option<&str>,
) -> PyResult<String> {
    let Some(obj) = item else {
        return Ok(String::new());
    };
    if obj.is_none() {
        return Ok(String::new());
    }
    if let Ok(s) = obj.extract::<String>() {
        return Ok(s.trim().to_owned());
    }
    let jv = py_to_json_value(py, obj, true)?;
    let preset: PresetLikeObject = serde_json::from_value(jv).map_err(|e| {
        PyValueError::new_err(format!("Invalid preset item for extract_preset_input: {e}"))
    })?;
    Ok(klatt_core::extract_preset_input(&preset, lang))
}

/// Extract formatted phonetic display subtitle (`nǐ hǎo`, Romaji, or `/IPA/`) from a preset dictionary.
#[pyfunction]
#[pyo3(signature = (item, lang = None))]
pub fn extract_preset_display_sub(
    py: Python<'_>,
    item: Option<&Bound<'_, PyAny>>,
    lang: Option<&str>,
) -> PyResult<String> {
    let Some(obj) = item else {
        return Ok(String::new());
    };
    if obj.is_none() {
        return Ok(String::new());
    }
    let jv = py_to_json_value(py, obj, true)?;
    let preset: PresetLikeObject = serde_json::from_value(jv).map_err(|e| {
        PyValueError::new_err(format!(
            "Invalid preset item for extract_preset_display_sub: {e}"
        ))
    })?;
    Ok(klatt_core::extract_preset_display_sub(&preset, lang))
}

/// Encode mono PCM samples (`AudioSamples`, buffer, or float sequence) into RIFF WAVE bytes.
///
/// When `sample_rate` is `None` (default), `klatt-core` defaults to 44100 Hz to match speech synthesis.
#[pyfunction]
#[pyo3(signature = (pcm, sample_rate = None, bit_depth = 16, dither = false))]
pub fn encode_wav<'py>(
    py: Python<'py>,
    pcm: &Bound<'py, PyAny>,
    sample_rate: Option<u32>,
    bit_depth: u16,
    dither: bool,
) -> PyResult<Bound<'py, PyBytes>> {
    let pcm_vec = extract_f32_pcm(py, pcm)?;
    let wav_opts = WavEncodeOptions {
        sample_rate,
        bit_depth: Some(bit_depth),
        dither: Some(dither),
    };
    let wav_bytes = py
        .allow_threads(move || klatt_core::encode_wav(&pcm_vec, wav_opts))
        .map_err(PyValueError::new_err)?;
    Ok(PyBytes::new(py, &wav_bytes))
}

/// Decode mono/stereo 16-bit PCM or 32-bit float RIFF WAVE bytes into `(AudioSamples, sample_rate)`.
#[pyfunction]
pub fn decode_wav<'py>(py: Python<'py>, wav_bytes: &[u8]) -> PyResult<Bound<'py, PyTuple>> {
    let owned = wav_bytes.to_vec();
    let (pcm, sr) = py
        .allow_threads(move || klatt_core::decode_wav_mono_f32(&owned))
        .map_err(PyValueError::new_err)?;
    let audio = Py::new(py, AudioSamples::from_vec(pcm))?;
    PyTuple::new(
        py,
        &[
            audio.into_bound(py).into_any(),
            sr.into_pyobject(py)?.into_any(),
        ],
    )
}

/// Return the 6 frozen studio `VoicePrint` profiles keyed by voice ID (`"female"`, `"male"`, etc.).
#[pyfunction]
pub fn studio_voice_prints<'py>(py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
    let out = PyDict::new(py);
    for (voice, vp) in klatt_core::studio_voice_prints() {
        out.set_item(voice.as_str(), serialize_to_pydict(py, vp)?)?;
    }
    Ok(out)
}

/// Return a single built-in studio `VoicePrint` dict by voice ID (defaults to `"female"`).
#[pyfunction]
#[pyo3(signature = (voice = None))]
pub fn get_studio_voice_print<'py>(
    py: Python<'py>,
    voice: Option<&str>,
) -> PyResult<Bound<'py, PyDict>> {
    let resolved = match voice {
        None => PhoneticsVoice::Female,
        Some(s) if s.trim().is_empty() => PhoneticsVoice::Female,
        Some(s) => s
            .parse::<PhoneticsVoice>()
            .map_err(|_| PyValueError::new_err(format!("Unsupported PhoneticsVoice: {s:?}")))?,
    };
    let vp = klatt_core::get_studio_voice_print_ref(resolved);
    serialize_to_pydict(py, vp)
}

/// Return all 6 physiological vocal-tract `VoiceProfile` descriptors.
#[pyfunction]
pub fn get_voice_profiles<'py>(py: Python<'py>) -> PyResult<Bound<'py, PyList>> {
    serialize_to_pylist(py, &VOICE_PROFILES)
}

/// Resolve a `VoiceProfile` descriptor dict by voice ID (defaults to `"female"`).
#[pyfunction]
#[pyo3(signature = (voice = None))]
pub fn resolve_voice_profile<'py>(
    py: Python<'py>,
    voice: Option<&str>,
) -> PyResult<Bound<'py, PyDict>> {
    let v = PhoneticsVoice::parse_opt(voice);
    serialize_to_pydict(py, klatt_core::resolve_voice_profile(v))
}

/// Return all supported built-in voice IDs (`["female", "female_warm", "female_bright", "male", "male_bright", "male_deep"]`).
#[pyfunction]
pub fn supported_voices() -> Vec<String> {
    SUPPORTED_VOICES
        .iter()
        .map(|v| v.as_str().to_owned())
        .collect()
}

/// Return pedagogical speech presets:
/// - When `lang` is `None` (or empty), returns the default `"zh"` `LanguagePresetPack` dict (matching `klatt-core` and WASM `getPresets()`).
/// - When `lang` is `"all"` or `"*"`, returns `{"zh": ..., "ja": ..., "en": ..., "ko": ..., "ipa": ...}`.
/// - When `lang` is a specific language code (`"zh"`, `"ja"`, `"en"`, `"ko"`, `"ipa"`), returns its `LanguagePresetPack` dict.
#[pyfunction]
#[pyo3(signature = (lang = None))]
pub fn presets<'py>(py: Python<'py>, lang: Option<&str>) -> PyResult<Bound<'py, PyDict>> {
    match lang.map(str::trim) {
        None | Some("") => {
            let pack = klatt_core::get_language_presets(None);
            serialize_to_pydict(py, &pack)
        }
        Some(s) if s.eq_ignore_ascii_case("all") || s == "*" => {
            let out = PyDict::new(py);
            for code in ALL_PHONETICS_LANGUAGES {
                let pack = klatt_core::get_language_presets(Some(code.as_str()));
                out.set_item(code.as_str(), serialize_to_pydict(py, &pack)?)?;
            }
            Ok(out)
        }
        Some(raw_lang) => {
            let norm = klatt_core::normalize_language_code(raw_lang).ok_or_else(|| {
                PyValueError::new_err(format!(
                    "Unsupported language code for presets: {raw_lang:?}"
                ))
            })?;
            let pack = klatt_core::get_language_presets(Some(norm.as_str()));
            serialize_to_pydict(py, &pack)
        }
    }
}

/// Return curated public-domain singing presets (`list[dict]`), optionally filtered by `lang` (`"zh"`, `"ja"`, `"en"`, `"ko"`, `"yue"`, `"ipa"`).
#[pyfunction]
#[pyo3(signature = (lang = None))]
pub fn singing_presets<'py>(py: Python<'py>, lang: Option<&str>) -> PyResult<Bound<'py, PyList>> {
    let items = klatt_core::get_singing_presets(lang);
    serialize_to_pylist(py, items)
}

/// Look up a single curated singing preset by stable ID (e.g. `"zh_molihua"`), or `None` if not found.
#[pyfunction]
pub fn get_singing_preset_by_id<'py>(
    py: Python<'py>,
    id: &str,
) -> PyResult<Option<Bound<'py, PyDict>>> {
    match klatt_core::get_singing_preset_by_id(id) {
        Some(item) => Ok(Some(serialize_to_pydict(py, item)?)),
        None => Ok(None),
    }
}

/// Return grouped multilingual singing presets (`SINGING_PRESET_GROUPS`).
#[pyfunction]
pub fn get_singing_preset_groups<'py>(py: Python<'py>) -> PyResult<Bound<'py, PyList>> {
    serialize_to_pylist(py, klatt_core::singing_presets())
}

/// Synthesize mono `float32` PCM directly from a pre-compiled `SynthesisPlan` dictionary.
#[pyfunction]
#[pyo3(signature = (
    plan,
    options = None,
    *,
    sample_rate = None,
    oversample = None,
    is_singing = None,
    voice_print = None,
    voice_slice = None,
    **kwargs
))]
#[allow(clippy::too_many_arguments)]
pub fn synthesize_from_plan(
    py: Python<'_>,
    plan: &Bound<'_, PyDict>,
    options: Option<&Bound<'_, PyDict>>,
    sample_rate: Option<&Bound<'_, PyAny>>,
    oversample: Option<&Bound<'_, PyAny>>,
    is_singing: Option<&Bound<'_, PyAny>>,
    voice_print: Option<&Bound<'_, PyAny>>,
    voice_slice: Option<&Bound<'_, PyAny>>,
    kwargs: Option<&Bound<'_, PyDict>>,
) -> PyResult<PlanSynthResult> {
    let mut plan_map = serde_json::Map::with_capacity(plan.len());
    let mut plan_vp = None;
    let mut plan_vs = None;
    for (k, v) in plan.iter() {
        let raw_k: String = k
            .extract()
            .map_err(|_| PyTypeError::new_err("SynthesisPlan dictionary keys must be strings"))?;
        let camel_k = snake_to_camel(&raw_k);
        if camel_k == "voicePrint" {
            plan_vp = extract_voice_print_setting_fast(py, &v)?;
            continue;
        }
        if camel_k == "voiceSlice" {
            plan_vs = if v.is_none() {
                None
            } else {
                Some(extract_voice_slice_fast(py, &v)?)
            };
            continue;
        }
        plan_map.insert(camel_k, py_to_json_value(py, &v, true)?);
    }
    let mut plan_struct: SynthesisPlan =
        serde_json::from_value(serde_json::Value::Object(plan_map))
            .map_err(|e| PyValueError::new_err(format!("Invalid SynthesisPlan dictionary: {e}")))?;
    plan_struct.voice_print = plan_vp;
    plan_struct.voice_slice = plan_vs;

    let explicit = [
        ("sampleRate", sample_rate),
        ("oversample", oversample),
        ("isSinging", is_singing),
        ("voicePrint", voice_print),
        ("voiceSlice", voice_slice),
    ];
    let (mut opts, opt_vp, opt_vs): (Option<SynthesizePlanOptions>, _, _) =
        deserialize_merged_options_with_vp(py, options, &explicit, kwargs)?;
    if let Some(ref mut o) = opts {
        o.voice_print = opt_vp;
        o.voice_slice = opt_vs;
    }
    let rendered =
        py.allow_threads(move || klatt_core::synthesize_from_plan(&plan_struct, opts.as_ref()));
    PlanSynthResult::from_output(py, rendered)
}

/// Compile any Mandarin, Japanese, English, universal IPA/X-SAMPA, or inline code-switched utterance
/// into a `{plan, groundTruth, tokens, meta}` dictionary without rendering PCM audio.
#[pyfunction]
#[pyo3(signature = (
    text,
    options = None,
    *,
    lang = None,
    voice = None,
    speed = None,
    **kwargs
))]
pub fn compile_multilingual_utterance<'py>(
    py: Python<'py>,
    text: &str,
    options: Option<&Bound<'py, PyDict>>,
    lang: Option<&Bound<'py, PyAny>>,
    voice: Option<&Bound<'py, PyAny>>,
    speed: Option<&Bound<'py, PyAny>>,
    kwargs: Option<&Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyDict>> {
    let explicit = [("lang", lang), ("voice", voice), ("speed", speed)];
    let ov: Option<MultilingualCompileOverrides> =
        deserialize_merged_options(py, options, &explicit, kwargs)?;
    let text_owned = text.to_owned();
    let compiled = py
        .allow_threads(move || klatt_core::compile_multilingual_utterance(&text_owned, ov.as_ref()))
        .map_err(PyValueError::new_err)?;
    serialize_to_pydict(py, &compiled)
}

/// Compile universal tonal IPA / X-SAMPA directly into `{plan, groundTruth, tokens, meta}`.
#[pyfunction]
#[pyo3(signature = (
    ipa_text,
    options = None,
    *,
    format = None,
    voice = None,
    f0 = None,
    vt_scale = None,
    speed = None,
    **kwargs
))]
#[allow(clippy::too_many_arguments)]
pub fn compile_ipa_utterance<'py>(
    py: Python<'py>,
    ipa_text: &str,
    options: Option<&Bound<'py, PyDict>>,
    format: Option<&Bound<'py, PyAny>>,
    voice: Option<&Bound<'py, PyAny>>,
    f0: Option<&Bound<'py, PyAny>>,
    vt_scale: Option<&Bound<'py, PyAny>>,
    speed: Option<&Bound<'py, PyAny>>,
    kwargs: Option<&Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyDict>> {
    let explicit = [
        ("format", format),
        ("voice", voice),
        ("f0", f0),
        ("vtScale", vt_scale),
        ("speed", speed),
    ];
    let ov: Option<IpaCompileOverrides> =
        deserialize_merged_options(py, options, &explicit, kwargs)?;
    let ipa_owned = ipa_text.to_owned();
    let compiled = py
        .allow_threads(move || klatt_core::try_compile_ipa_utterance(&ipa_owned, ov.as_ref()))
        .map_err(PyValueError::new_err)?;
    serialize_to_pydict(py, &compiled)
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct PyGroundTruthIntervalLike {
    xmin: Option<f64>,
    xmax: Option<f64>,
    start: Option<f64>,
    end: Option<f64>,
    text: Option<String>,
    label: Option<String>,
    phonetic: Option<String>,
    pinyin: Option<String>,
    kana: Option<String>,
    romaji: Option<String>,
    word: Option<String>,
    role: Option<String>,
}

impl PyGroundTruthIntervalLike {
    fn to_bounds_and_label(&self) -> Option<(f64, f64, String)> {
        let s = self.xmin.or(self.start)?;
        let e = self.xmax.or(self.end)?;
        if !s.is_finite() || !e.is_finite() {
            return None;
        }
        fn non_empty(o: &Option<String>) -> Option<&str> {
            o.as_deref().filter(|v| !v.is_empty())
        }
        let text = non_empty(&self.text)
            .or_else(|| non_empty(&self.label))
            .or_else(|| non_empty(&self.phonetic))
            .or_else(|| non_empty(&self.pinyin))
            .or_else(|| non_empty(&self.kana))
            .or_else(|| non_empty(&self.romaji))
            .or_else(|| non_empty(&self.word))
            .unwrap_or("")
            .to_string();
        Some((s, e, text))
    }
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct PyGroundTruthEventLike {
    t: Option<f64>,
    time: Option<f64>,
    number: Option<f64>,
    label: Option<String>,
    mark: Option<String>,
    text: Option<String>,
    kind: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct PyGroundTruthLike {
    duration: Option<f64>,
    xmin: Option<f64>,
    xmax: Option<f64>,
    syllables: Option<Vec<PyGroundTruthIntervalLike>>,
    moras: Option<Vec<PyGroundTruthIntervalLike>>,
    words: Option<Vec<PyGroundTruthIntervalLike>>,
    phones: Option<Vec<PyGroundTruthIntervalLike>>,
    events: Option<Vec<PyGroundTruthEventLike>>,
}

fn convert_py_ground_truth_like(
    gt_val: serde_json::Value,
) -> Result<(GroundTruth, &'static str, Option<f64>, Option<f64>), String> {
    let raw: PyGroundTruthLike = serde_json::from_value(gt_val).map_err(|e| e.to_string())?;
    let (unit_slice, default_tier_name): (&[PyGroundTruthIntervalLike], &'static str) =
        if let Some(s) = raw.syllables.as_ref().filter(|v| !v.is_empty()) {
            (s.as_slice(), "syllables")
        } else if let Some(m) = raw.moras.as_ref().filter(|v| !v.is_empty()) {
            (m.as_slice(), "moras")
        } else if let Some(w) = raw.words.as_ref().filter(|v| !v.is_empty()) {
            (w.as_slice(), "words")
        } else if let Some(s) = raw.syllables.as_ref() {
            (s.as_slice(), "syllables")
        } else if let Some(m) = raw.moras.as_ref() {
            (m.as_slice(), "moras")
        } else if let Some(w) = raw.words.as_ref() {
            (w.as_slice(), "words")
        } else {
            (&[], "syllables")
        };

    let syllables: Vec<GroundTruthSyllable> = unit_slice
        .iter()
        .filter_map(|iv| {
            let (xmin, xmax, text) = iv.to_bounds_and_label()?;
            Some(GroundTruthSyllable {
                xmin,
                xmax,
                text,
                ..GroundTruthSyllable::default()
            })
        })
        .collect();

    let phones: Vec<GroundTruthPhone> = raw
        .phones
        .unwrap_or_default()
        .into_iter()
        .filter_map(|iv| {
            let (xmin, xmax, text) = iv.to_bounds_and_label()?;
            Some(GroundTruthPhone {
                xmin,
                xmax,
                text,
                role: iv.role.unwrap_or_default(),
            })
        })
        .collect();

    let events: Vec<GroundTruthEvent> = raw
        .events
        .unwrap_or_default()
        .into_iter()
        .filter_map(|ev| {
            let t = ev.t.or(ev.time).or(ev.number)?;
            if !t.is_finite() {
                return None;
            }
            fn non_empty(o: &Option<String>) -> Option<&str> {
                o.as_deref().filter(|v| !v.is_empty())
            }
            let label = non_empty(&ev.label)
                .or_else(|| non_empty(&ev.mark))
                .or_else(|| non_empty(&ev.text))
                .or_else(|| non_empty(&ev.kind))
                .unwrap_or("")
                .to_string();
            Some(GroundTruthEvent {
                t,
                kind: ev.kind.unwrap_or_default(),
                label,
            })
        })
        .collect();

    let duration = raw.duration.filter(|d| d.is_finite()).unwrap_or(0.0);
    let gt = GroundTruth {
        duration,
        syllables,
        phones,
        events,
        target_guide: TargetGuide::default(),
    };
    Ok((gt, default_tier_name, raw.xmin, raw.xmax))
}

/// Serialize a speech, singing, or `GroundTruthLike` dictionary into a Praat UTF-8 `.TextGrid`.
#[pyfunction]
#[pyo3(signature = (ground_truth, options = None, **kwargs))]
pub fn ground_truth_to_textgrid(
    py: Python<'_>,
    ground_truth: &Bound<'_, PyDict>,
    options: Option<&Bound<'_, PyDict>>,
    kwargs: Option<&Bound<'_, PyDict>>,
) -> PyResult<String> {
    let gt_val = py_to_json_value(py, ground_truth.as_any(), true)?;
    let mut opts: TextGridExportOptions =
        deserialize_merged_options(py, options, &[], kwargs)?.unwrap_or_default();
    let has_target_guide = gt_val.get("targetGuide").is_some();
    let has_loose_units = gt_val.get("moras").is_some()
        || gt_val.get("words").is_some()
        || gt_val.get("xmin").is_some()
        || gt_val.get("xmax").is_some();

    if has_target_guide {
        if let Ok(gt) = serde_json::from_value::<GroundTruth>(gt_val.clone()) {
            return Ok(klatt_core::ground_truth_to_textgrid(&gt, opts));
        }
    } else if !has_loose_units {
        if let Ok(sgt) = serde_json::from_value::<SingingGroundTruth>(gt_val.clone()) {
            if !sgt.syllables.is_empty() || !sgt.phones.is_empty() || !sgt.events.is_empty() {
                return Ok(klatt_core::singing_ground_truth_to_textgrid(&sgt, opts));
            }
        }
    }

    let (core_gt, default_tier_name, gt_xmin, gt_xmax) =
        convert_py_ground_truth_like(gt_val).map_err(|e| {
            PyValueError::new_err(format!(
                "Invalid ground_truth dictionary: expected GroundTruth, SingingGroundTruth, or GroundTruthLike ({e})"
            ))
        })?;
    if opts.syllable_tier_name.is_none() {
        opts.syllable_tier_name = Some(default_tier_name.to_string());
    }
    if opts.xmin.is_none() {
        opts.xmin = gt_xmin;
    }
    if opts.xmax.is_none() {
        opts.xmax = gt_xmax;
    }
    Ok(klatt_core::ground_truth_to_textgrid(&core_gt, opts))
}

/// Export a speech, singing, or `GroundTruthLike` dictionary into `start\tend\tlabel` TSV format.
#[pyfunction]
#[pyo3(signature = (ground_truth, options = None, **kwargs))]
pub fn ground_truth_to_tsv(
    py: Python<'_>,
    ground_truth: &Bound<'_, PyDict>,
    options: Option<&Bound<'_, PyDict>>,
    kwargs: Option<&Bound<'_, PyDict>>,
) -> PyResult<String> {
    let gt_val = py_to_json_value(py, ground_truth.as_any(), true)?;
    let opts: TsvExportOptions =
        deserialize_merged_options(py, options, &[], kwargs)?.unwrap_or_default();
    let has_target_guide = gt_val.get("targetGuide").is_some();
    let has_loose_units = gt_val.get("moras").is_some() || gt_val.get("words").is_some();

    if has_target_guide {
        if let Ok(gt) = serde_json::from_value::<GroundTruth>(gt_val.clone()) {
            return Ok(klatt_core::ground_truth_to_tsv(&gt, opts));
        }
    } else if !has_loose_units {
        if let Ok(sgt) = serde_json::from_value::<SingingGroundTruth>(gt_val.clone()) {
            if !sgt.syllables.is_empty() || !sgt.phones.is_empty() || !sgt.events.is_empty() {
                return Ok(klatt_core::singing_ground_truth_to_tsv(&sgt, opts));
            }
        }
    }

    let (core_gt, _, _, _) = convert_py_ground_truth_like(gt_val).map_err(|e| {
        PyValueError::new_err(format!(
            "Invalid ground_truth dictionary: expected GroundTruth, SingingGroundTruth, or GroundTruthLike ({e})"
        ))
    })?;
    Ok(klatt_core::ground_truth_to_tsv(&core_gt, opts))
}

/// Register custom runtime Japanese lexicon overrides (`{"表面形": "かな"}` or `{"表面形": {"kana": "かな", "accent": 0}}`).
#[pyfunction]
pub fn register_japanese_lexicon(py: Python<'_>, entries: &Bound<'_, PyDict>) -> PyResult<()> {
    let mut parsed: Vec<(String, JapaneseLexiconResult)> = Vec::with_capacity(entries.len());
    for (k, v) in entries.iter() {
        let surface: String = k
            .extract()
            .map_err(|_| PyTypeError::new_err("register_japanese_lexicon keys must be strings"))?;
        let jv = py_to_json_value(py, &v, true)?;
        let res: JapaneseLexiconResult = serde_json::from_value(jv).map_err(|e| {
            PyValueError::new_err(format!(
                "Invalid Japanese lexicon entry for {surface:?}: {e}"
            ))
        })?;
        parsed.push((surface, res));
    }
    klatt_core::register_japanese_lexicon_map(parsed);
    Ok(())
}

/// Clear all registered custom Japanese lexicon entries/resolvers.
#[pyfunction]
pub fn clear_japanese_lexicon() {
    klatt_core::clear_japanese_lexicon();
}

/// Return `True` if custom runtime Japanese lexicon entries or resolvers are active.
#[pyfunction]
pub fn has_japanese_lexicon() -> bool {
    klatt_core::has_japanese_lexicon()
}

/// Load a packed `KJPD` binary or POSIX `.tar` `jpreprocess` Japanese dictionary from raw bytes.
#[pyfunction]
pub fn load_japanese_dict_bytes(py: Python<'_>, dict_bytes: &[u8]) -> PyResult<()> {
    let owned = dict_bytes.to_vec();
    py.allow_threads(move || klatt_core::load_japanese_dict_bytes(&owned))
        .map_err(PyValueError::new_err)
}

/// Load a compiled `jpreprocess` Japanese dictionary directory from disk.
#[pyfunction]
pub fn load_japanese_dict_dir(py: Python<'_>, path: &str) -> PyResult<()> {
    let path_owned = path.to_owned();
    py.allow_threads(move || klatt_core::load_japanese_dict_dir(&path_owned))
        .map_err(PyValueError::new_err)
}

/// Clear any runtime-loaded `jpreprocess` Japanese dictionary.
#[pyfunction]
pub fn clear_japanese_dict() {
    klatt_core::clear_japanese_dict();
}

/// Return `True` if a `jpreprocess` Japanese dictionary (embedded or runtime-loaded) is active.
#[pyfunction]
pub fn has_japanese_dict() -> bool {
    klatt_core::has_japanese_dict()
}

/// Return `True` if this build includes the pure-Rust `jpreprocess` Japanese morphological analyzer.
#[pyfunction]
pub fn is_jpreprocess_enabled() -> bool {
    klatt_core::is_jpreprocess_enabled()
}

// ============================================================================
// 4. PyO3 Extension Module Registration
// ============================================================================

#[pymodule]
fn klatt_lf_synth(m: &Bound<'_, PyModule>) -> PyResult<()> {
    let py = m.py();
    m.add("__version__", env!("CARGO_PKG_VERSION"))?;

    // Shared runtime constants (sourced directly from Rust core/types/dsp constants)
    m.add(
        "SUPPORTED_VOICES",
        PyTuple::new(py, SUPPORTED_VOICES.iter().map(|v| v.as_str()))?,
    )?;
    m.add(
        "SUPPORTED_LANGUAGES",
        PyTuple::new(py, SUPPORTED_LANGUAGES.iter().map(|l| l.as_str()))?,
    )?;
    m.add(
        "ALL_PHONETICS_LANGUAGES",
        PyTuple::new(py, ALL_PHONETICS_LANGUAGES.iter().map(|l| l.as_str()))?,
    )?;
    m.add("MAX_SPEECH_DURATION_SEC", MAX_SPEECH_DURATION_SEC)?;
    m.add("MAX_SING_DURATION_SEC", MAX_SING_DURATION_SEC)?;
    m.add("MAX_SYNTH_DURATION_SEC", MAX_SYNTH_DURATION_SEC)?;
    m.add("VOICE_PRINT_BASE_SR", VOICE_PRINT_BASE_SR)?;
    m.add("VOICE_PRINT_RESIDUAL_LEN", VOICE_PRINT_RESIDUAL_LEN)?;
    m.add("VOICE_PRINT_FIR_TAPS", VOICE_PRINT_FIR_TAPS)?;
    m.add("VOICE_PRINT_GCI_PHASE", VOICE_PRINT_GCI_PHASE)?;

    m.add_class::<AudioSamples>()?;
    m.add_class::<AudioSamplesIter>()?;
    m.add_class::<SynthResult>()?;
    m.add_class::<SynthWavResult>()?;
    m.add_class::<SingResult>()?;
    m.add_class::<SingWavResult>()?;
    m.add_class::<StereoSingResult>()?;
    m.add_class::<PlanSynthResult>()?;

    m.add_function(wrap_pyfunction!(speak, m)?)?;
    m.add_function(wrap_pyfunction!(synthesize, m)?)?;
    m.add_function(wrap_pyfunction!(speak_to_wav, m)?)?;
    m.add_function(wrap_pyfunction!(synthesize_to_wav, m)?)?;
    m.add_function(wrap_pyfunction!(synthesize_ipa, m)?)?;
    m.add_function(wrap_pyfunction!(synthesize_ipa_to_wav, m)?)?;
    m.add_function(wrap_pyfunction!(synthesize_from_plan, m)?)?;
    m.add_function(wrap_pyfunction!(compile_multilingual_utterance, m)?)?;
    m.add_function(wrap_pyfunction!(compile_ipa_utterance, m)?)?;
    m.add_function(wrap_pyfunction!(ground_truth_to_textgrid, m)?)?;
    m.add_function(wrap_pyfunction!(ground_truth_to_tsv, m)?)?;
    m.add_function(wrap_pyfunction!(sing, m)?)?;
    m.add_function(wrap_pyfunction!(sing_to_wav, m)?)?;
    m.add_function(wrap_pyfunction!(sing_ensemble, m)?)?;
    m.add_function(wrap_pyfunction!(sing_auto_double_track, m)?)?;
    m.add_function(wrap_pyfunction!(import_midi_vocal, m)?)?;
    m.add_function(wrap_pyfunction!(compile_singing, m)?)?;
    m.add_function(wrap_pyfunction!(compile_singing_score, m)?)?;
    m.add_function(wrap_pyfunction!(parse_singing_dsl, m)?)?;
    m.add_function(wrap_pyfunction!(midi_to_hz, m)?)?;
    m.add_function(wrap_pyfunction!(hz_to_midi, m)?)?;
    m.add_function(wrap_pyfunction!(parse_pitch_str_to_midi, m)?)?;
    m.add_function(wrap_pyfunction!(detect_singing_language, m)?)?;
    m.add_function(wrap_pyfunction!(extract_voice_print, m)?)?;
    m.add_function(wrap_pyfunction!(detect_language, m)?)?;
    m.add_function(wrap_pyfunction!(normalize_language_code, m)?)?;
    m.add_function(wrap_pyfunction!(segment_code_switched_utterance, m)?)?;
    m.add_function(wrap_pyfunction!(hanzi_to_pinyin, m)?)?;
    m.add_function(wrap_pyfunction!(xsampa_to_ipa, m)?)?;
    m.add_function(wrap_pyfunction!(is_universal_ipa_string, m)?)?;
    m.add_function(wrap_pyfunction!(encode_wav, m)?)?;
    m.add_function(wrap_pyfunction!(encode_wav_stereo, m)?)?;
    m.add_function(wrap_pyfunction!(decode_wav, m)?)?;
    m.add_function(wrap_pyfunction!(singing_ground_truth_to_lrc, m)?)?;
    m.add_function(wrap_pyfunction!(singing_ground_truth_to_ass, m)?)?;
    m.add_function(wrap_pyfunction!(studio_voice_prints, m)?)?;
    m.add_function(wrap_pyfunction!(get_studio_voice_print, m)?)?;
    m.add_function(wrap_pyfunction!(get_voice_profiles, m)?)?;
    m.add_function(wrap_pyfunction!(resolve_voice_profile, m)?)?;
    m.add_function(wrap_pyfunction!(supported_voices, m)?)?;
    m.add_function(wrap_pyfunction!(presets, m)?)?;
    m.add_function(wrap_pyfunction!(extract_preset_input, m)?)?;
    m.add_function(wrap_pyfunction!(extract_preset_display_sub, m)?)?;
    m.add_function(wrap_pyfunction!(singing_presets, m)?)?;
    m.add_function(wrap_pyfunction!(get_singing_preset_by_id, m)?)?;
    m.add_function(wrap_pyfunction!(get_singing_preset_groups, m)?)?;
    m.add_function(wrap_pyfunction!(register_japanese_lexicon, m)?)?;
    m.add_function(wrap_pyfunction!(clear_japanese_lexicon, m)?)?;
    m.add_function(wrap_pyfunction!(has_japanese_lexicon, m)?)?;
    m.add_function(wrap_pyfunction!(load_japanese_dict_bytes, m)?)?;
    m.add_function(wrap_pyfunction!(load_japanese_dict_dir, m)?)?;
    m.add_function(wrap_pyfunction!(clear_japanese_dict, m)?)?;
    m.add_function(wrap_pyfunction!(has_japanese_dict, m)?)?;
    m.add_function(wrap_pyfunction!(is_jpreprocess_enabled, m)?)?;

    Ok(())
}
