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
    IpaCompileOverrides, JapaneseLexiconResult, MultilingualCompileOverrides, SingOptions,
    SingToWavOptions, SingingScoreInput, SynthesizeIpaOptions, SynthesizeIpaToWavOptions,
    SynthesizeOptions, SynthesizeToWavOptions, VocalScore, ALL_PHONETICS_LANGUAGES,
};
use klatt_types::{
    ExtractVoicePrintOptions, GroundTruth, SingingGroundTruth, SynthesisOutput, SynthesisPlan,
    SynthesizePlanOptions, TextGridExportOptions, TsvExportOptions, WavEncodeOptions,
    SUPPORTED_VOICES,
};
use pyo3::exceptions::{PyIndexError, PyTypeError, PyValueError};
use pyo3::ffi;
use pyo3::gc::PyVisit;
use pyo3::prelude::*;
use pyo3::types::{PyBytes, PyDict, PyList, PyString, PyTuple};
use pyo3::PyTraverseError;

use crate::convert::{
    deserialize_merged_options, extract_f32_pcm, py_to_json_value, serialize_to_pydict,
     serialize_to_pylist, LazyCurvesDict, LazyPyDict, LazyPyList,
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

// ============================================================================
// 3. Pythonic Top-Level Synthesis, Singing, VoicePrint & Utility Functions
// ============================================================================

fn parse_singing_score_arg(py: Python<'_>, score: &Bound<'_, PyAny>) -> PyResult<SingingScoreInput> {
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
    let opts: Option<SynthesizeOptions> =
        deserialize_merged_options(py, options, &explicit, kwargs)?;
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
    let opts: Option<SynthesizeToWavOptions> =
        deserialize_merged_options(py, options, &explicit, kwargs)?;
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
    let opts: Option<SynthesizeIpaOptions> =
        deserialize_merged_options(py, options, &explicit, kwargs)?;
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
    let opts: Option<SynthesizeIpaToWavOptions> =
        deserialize_merged_options(py, options, &explicit, kwargs)?;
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
    sample_rate = None,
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
    sample_rate: Option<&Bound<'_, PyAny>>,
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
        ("sampleRate", sample_rate),
        ("voicePrint", voice_print),
        ("voiceSlice", voice_slice),
    ];
    let opts: Option<SingOptions> = deserialize_merged_options(py, options, &explicit, kwargs)?;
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
    sample_rate = None,
    bit_depth = None,
    dither = None,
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
    sample_rate: Option<&Bound<'_, PyAny>>,
    bit_depth: Option<&Bound<'_, PyAny>>,
    dither: Option<&Bound<'_, PyAny>>,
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
        ("sampleRate", sample_rate),
        ("bitDepth", bit_depth),
        ("dither", dither),
        ("voicePrint", voice_print),
        ("voiceSlice", voice_slice),
    ];
    let opts: Option<SingToWavOptions> =
        deserialize_merged_options(py, options, &explicit, kwargs)?;
    let res = py
        .allow_threads(move || klatt_core::sing_to_wav(&score_input, opts.as_ref()))
        .map_err(PyValueError::new_err)?;
    SingWavResult::from_core(py, res)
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

/// Detect canonical language/notation code (`"zh"`, `"ja"`, `"en"`, `"ipa"`).
#[pyfunction]
#[pyo3(signature = (text, hint = None))]
pub fn detect_language(text: &str, hint: Option<&str>) -> String {
    klatt_core::detect_language(text, hint).as_str().to_owned()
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

/// Encode mono PCM samples (`AudioSamples`, buffer, or float sequence) into RIFF WAVE bytes.
#[pyfunction]
#[pyo3(signature = (pcm, sample_rate = 24000, bit_depth = 16, dither = false))]
pub fn encode_wav<'py>(
    py: Python<'py>,
    pcm: &Bound<'py, PyAny>,
    sample_rate: u32,
    bit_depth: u16,
    dither: bool,
) -> PyResult<Bound<'py, PyBytes>> {
    let pcm_vec = extract_f32_pcm(py, pcm)?;
    let wav_opts = WavEncodeOptions {
        sample_rate: Some(sample_rate),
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
pub fn decode_wav<'py>(
    py: Python<'py>,
    wav_bytes: &[u8],
) -> PyResult<Bound<'py, PyTuple>> {
    let owned = wav_bytes.to_vec();
    let (pcm, sr) = py
        .allow_threads(move || klatt_core::decode_wav_mono_f32(&owned))
        .map_err(PyValueError::new_err)?;
    let audio = Py::new(py, AudioSamples::from_vec(pcm))?;
    PyTuple::new(py, &[audio.into_bound(py).into_any(), sr.into_pyobject(py)?.into_any()])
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

/// Return all supported built-in voice IDs (`["female", "female_warm", "female_bright", "male", "male_bright", "male_deep"]`).
#[pyfunction]
pub fn supported_voices() -> Vec<String> {
    SUPPORTED_VOICES
        .iter()
        .map(|v| v.as_str().to_owned())
        .collect()
}

/// Return pedagogical speech presets:
/// - When `lang` is `None` (or `"all"` / `"*"`), returns `{"zh": ..., "ja": ..., "en": ..., "ipa": ...}`.
/// - When `lang` is a specific language code (`"zh"`, `"ja"`, `"en"`, `"ipa"`), returns its `LanguagePresetPack` dict.
#[pyfunction]
#[pyo3(signature = (lang = None))]
pub fn presets<'py>(py: Python<'py>, lang: Option<&str>) -> PyResult<Bound<'py, PyDict>> {
    match lang.map(str::trim) {
        None | Some("") | Some("all") | Some("*") | Some("auto") => {
            let out = PyDict::new(py);
            for code in ALL_PHONETICS_LANGUAGES {
                let pack = klatt_core::get_language_presets(Some(code.as_str()));
                out.set_item(code.as_str(), serialize_to_pydict(py, &pack)?)?;
            }
            Ok(out)
        }
        Some(raw_lang) => {
            let norm = klatt_core::normalize_language_code(raw_lang).ok_or_else(|| {
                PyValueError::new_err(format!("Unsupported language code for presets: {raw_lang:?}"))
            })?;
            let pack = klatt_core::get_language_presets(Some(norm.as_str()));
            serialize_to_pydict(py, &pack)
        }
    }
}

/// Return curated public-domain singing presets (`list[dict]`), optionally filtered by `lang` (`"zh"`, `"ja"`, `"en"`).
#[pyfunction]
#[pyo3(signature = (lang = None))]
pub fn singing_presets<'py>(py: Python<'py>, lang: Option<&str>) -> PyResult<Bound<'py, PyList>> {
    let items = klatt_core::get_singing_presets(lang);
    serialize_to_pylist(py, items)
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
    let plan_val = py_to_json_value(py, plan.as_any(), true)?;
    let plan_struct: SynthesisPlan = serde_json::from_value(plan_val)
        .map_err(|e| PyValueError::new_err(format!("Invalid SynthesisPlan dictionary: {e}")))?;
    let explicit = [
        ("sampleRate", sample_rate),
        ("oversample", oversample),
        ("isSinging", is_singing),
        ("voicePrint", voice_print),
        ("voiceSlice", voice_slice),
    ];
    let opts: Option<SynthesizePlanOptions> =
        deserialize_merged_options(py, options, &explicit, kwargs)?;
    let rendered = py.allow_threads(move || {
        klatt_core::synthesize_from_plan(&plan_struct, opts.as_ref())
    });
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

/// Serialize a speech or singing `ground_truth` dictionary into a Praat UTF-8 `.TextGrid`.
#[pyfunction]
#[pyo3(signature = (ground_truth, options = None, **kwargs))]
pub fn ground_truth_to_textgrid(
    py: Python<'_>,
    ground_truth: &Bound<'_, PyDict>,
    options: Option<&Bound<'_, PyDict>>,
    kwargs: Option<&Bound<'_, PyDict>>,
) -> PyResult<String> {
    let gt_val = py_to_json_value(py, ground_truth.as_any(), true)?;
    let opts: TextGridExportOptions =
        deserialize_merged_options(py, options, &[], kwargs)?.unwrap_or_default();
    if let Ok(gt) = serde_json::from_value::<GroundTruth>(gt_val.clone()) {
        return Ok(klatt_core::ground_truth_to_textgrid(&gt, opts));
    }
    if let Ok(sgt) = serde_json::from_value::<SingingGroundTruth>(gt_val) {
        return Ok(klatt_core::singing_ground_truth_to_textgrid(&sgt, opts));
    }
    Err(PyValueError::new_err(
        "Invalid ground_truth dictionary: expected GroundTruth or SingingGroundTruth",
    ))
}

/// Export a speech or singing `ground_truth` dictionary into `start\tend\tlabel` TSV format.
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
    if let Ok(gt) = serde_json::from_value::<GroundTruth>(gt_val.clone()) {
        return Ok(klatt_core::ground_truth_to_tsv(&gt, opts));
    }
    if let Ok(sgt) = serde_json::from_value::<SingingGroundTruth>(gt_val) {
        return Ok(klatt_core::singing_ground_truth_to_tsv(&sgt, opts));
    }
    Err(PyValueError::new_err(
        "Invalid ground_truth dictionary: expected GroundTruth or SingingGroundTruth",
    ))
}

/// Register custom runtime Japanese lexicon overrides (`{"表面形": "かな"}` or `{"表面形": {"kana": "かな", "accent": 0}}`).
#[pyfunction]
pub fn register_japanese_lexicon(
    py: Python<'_>,
    entries: &Bound<'_, PyDict>,
) -> PyResult<()> {
    let mut parsed: Vec<(String, JapaneseLexiconResult)> = Vec::with_capacity(entries.len());
    for (k, v) in entries.iter() {
        let surface: String = k.extract().map_err(|_| {
            PyTypeError::new_err("register_japanese_lexicon keys must be strings")
        })?;
        let jv = py_to_json_value(py, &v, true)?;
        let res: JapaneseLexiconResult = serde_json::from_value(jv).map_err(|e| {
            PyValueError::new_err(format!("Invalid Japanese lexicon entry for {surface:?}: {e}"))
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
    m.add("__version__", env!("CARGO_PKG_VERSION"))?;

    m.add_class::<AudioSamples>()?;
    m.add_class::<AudioSamplesIter>()?;
    m.add_class::<SynthResult>()?;
    m.add_class::<SynthWavResult>()?;
    m.add_class::<SingResult>()?;
    m.add_class::<SingWavResult>()?;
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
    m.add_function(wrap_pyfunction!(extract_voice_print, m)?)?;
    m.add_function(wrap_pyfunction!(detect_language, m)?)?;
    m.add_function(wrap_pyfunction!(hanzi_to_pinyin, m)?)?;
    m.add_function(wrap_pyfunction!(xsampa_to_ipa, m)?)?;
    m.add_function(wrap_pyfunction!(encode_wav, m)?)?;
    m.add_function(wrap_pyfunction!(decode_wav, m)?)?;
    m.add_function(wrap_pyfunction!(studio_voice_prints, m)?)?;
    m.add_function(wrap_pyfunction!(supported_voices, m)?)?;
    m.add_function(wrap_pyfunction!(presets, m)?)?;
    m.add_function(wrap_pyfunction!(singing_presets, m)?)?;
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
