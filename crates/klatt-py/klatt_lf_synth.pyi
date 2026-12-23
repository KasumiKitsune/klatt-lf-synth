"""PEP 484 type stubs for `klatt_lf_synth` (Zero-dependency physical speech & singing synthesizer)."""

from collections.abc import Iterable, Iterator, Mapping, Sequence
import sys
from typing import Any, Final, Literal, TypeAlias, TypedDict, final

if sys.version_info >= (3, 12):
    from collections.abc import Buffer as _Buffer
else:
    _Buffer: TypeAlias = bytes | bytearray | memoryview | Any

__version__: str

SUPPORTED_VOICES: Final[tuple[VoiceId, ...]]
SUPPORTED_LANGUAGES: Final[tuple[Literal["zh", "ja", "en", "ko"], ...]]
ALL_PHONETICS_LANGUAGES: Final[tuple[Literal["zh", "ja", "en", "ko", "ipa"], ...]]
MAX_SPEECH_DURATION_SEC: Final[float]
MAX_SING_DURATION_SEC: Final[float]
MAX_SYNTH_DURATION_SEC: Final[float]
VOICE_PRINT_BASE_SR: Final[int]
VOICE_PRINT_RESIDUAL_LEN: Final[int]
VOICE_PRINT_FIR_TAPS: Final[int]
VOICE_PRINT_GCI_PHASE: Final[float]

VoiceId: TypeAlias = Literal[
    "female",
    "female_warm",
    "female_bright",
    "male",
    "male_bright",
    "male_deep",
]

LanguageCode: TypeAlias = Literal["zh", "ja", "en", "ko", "ipa", "xsampa", "auto", "mix"]
SingingLanguageCode: TypeAlias = Literal["zh", "ja", "en", "ko", "ipa"]
SingingStyleId: TypeAlias = Literal[
    "pop",
    "ballad",
    "classical",
    "anime",
    "opera",
    "breathy_ballad",
    "rock_belt",
    "choir",
]
MandarinToneMode: TypeAlias = Literal["neutral", "ornamental"]
IpaFormatId: TypeAlias = Literal["auto", "ipa", "xsampa"]
PcmInput: TypeAlias = AudioSamples | _Buffer | Sequence[float] | Iterable[float]

class VibratoConfigDict(TypedDict, total=False):
    enabled: bool
    rateHz: float
    depthCents: float
    delaySec: float
    fadeInSec: float
    fadeOutSec: float
    rate_hz: float
    depth_cents: float
    delay_sec: float
    fade_in_sec: float
    fade_out_sec: float

VibratoOverride: TypeAlias = bool | VibratoConfigDict | Mapping[str, Any]

class AutomationPointDict(TypedDict, total=False):
    beat: float
    sec: float
    value: float
    interp: Literal["linear", "cubic", "step"]

class AutomationLaneDict(TypedDict, total=False):
    points: Sequence[AutomationPointDict | Mapping[str, Any]]
    dtSec: float
    dt_sec: float
    startSec: float
    start_sec: float
    values: Sequence[float]

class VocalAutomationDict(TypedDict, total=False):
    """Continuous expressive automation lanes (beat- or second-indexed).

    Sign convention:
      - `tension` in `[-1.0, 1.0]`: `> 0` = pressed/belted (e.g. `+0.25`), `< 0` = relaxed/soft (e.g. `-0.18`).
        (Opposite sign from `rd_bias`, where `rd_bias < 0` is pressed and `rd_bias > 0` is breathy/relaxed.)
      - `breathiness` in `[0.0, 1.0]`: `0.0` modal, `1.0` whispery/aspirated.
      - `growl` in `[0.0, 1.0]`: musical vocal fry / rock grit (`0.15..0.35` recommended).
    """

    dynamics: AutomationLaneDict | Mapping[str, Any]
    breathiness: AutomationLaneDict | Mapping[str, Any]
    tension: AutomationLaneDict | Mapping[str, Any]  # >0 pressed/belted, <0 relaxed/soft (opposite of rd_bias)
    vibratoDepthCents: AutomationLaneDict | Mapping[str, Any]
    vibrato_depth_cents: AutomationLaneDict | Mapping[str, Any]
    vibratoRateHz: AutomationLaneDict | Mapping[str, Any]
    vibrato_rate_hz: AutomationLaneDict | Mapping[str, Any]
    pitchBendCents: AutomationLaneDict | Mapping[str, Any]
    pitch_bend_cents: AutomationLaneDict | Mapping[str, Any]
    vtScale: AutomationLaneDict | Mapping[str, Any]
    vt_scale: AutomationLaneDict | Mapping[str, Any]
    growl: AutomationLaneDict | Mapping[str, Any]

class PitchOrnamentDict(TypedDict, total=False):
    kind: Literal["shakuri", "scoop", "kobushi", "fallOff", "doit", "graceNote", "blueNoteBend"]
    depthCents: float
    depth_cents: float
    durMs: float
    dur_ms: float
    cycles: int
    midi: float
    cents: float

class ExternalPitchCurveDict(TypedDict, total=False):
    dtSec: float
    dt_sec: float
    startSec: float
    start_sec: float
    f0Hz: Sequence[float]
    f0_hz: Sequence[float]
    mixMode: Literal["replace", "residualCents"]
    mix_mode: Literal["replace", "residualCents"]

class TempoEventDict(TypedDict, total=False):
    beat: float
    bpm: float
    curve: Literal["step", "linear"]

class HumanizeConfigDict(TypedDict, total=False):
    swingRatio: float
    swing_ratio: float
    swingGridBeats: float
    swing_grid_beats: float
    timingJitterMs: float
    timing_jitter_ms: float
    pitchDriftCents: float
    pitch_drift_cents: float
    dynamicsJitter: float
    dynamics_jitter: float
    onsetBreathProb: float
    onset_breath_prob: float

class SingingNoteDict(TypedDict, total=False):
    pitch: str | int | float | None
    beats: float
    durationSec: float
    duration_sec: float
    lyric: str
    dynamics: float
    legato: bool
    portamento: bool
    breath: bool
    ornament: bool
    sigh: bool
    vibrato: VibratoOverride
    consonantVelocity: float
    consonant_velocity: float
    lang: SingingLanguageCode | str
    register: str
    breathiness: float  # [0.0, 1.0]: 0.0 modal, 1.0 airy/whispery
    tension: float  # [-1.0, 1.0]: >0 pressed/belted, <0 relaxed/soft (opposite sign of rd_bias!)
    growl: float  # [0.0, 1.0]: vocal fry / rock grit
    ornaments: Sequence[PitchOrnamentDict | Mapping[str, Any]]
    pitchBendCents: float
    pitch_bend_cents: float

class VocalScoreDict(TypedDict, total=False):
    bpm: float
    lang: SingingLanguageCode | Literal["auto"] | str
    voice: VoiceId | str
    style: SingingStyleId | str
    toneMode: MandarinToneMode | str
    tone_mode: MandarinToneMode | str
    f1Tracking: bool
    f1_tracking: bool
    autoDynamics: bool
    auto_dynamics: bool
    transposeSemitones: float
    transpose_semitones: float
    vibrato: VibratoOverride
    vtScale: float
    vt_scale: float
    rdBias: float  # Fant LF Rd offset: <0 pressed/belted, >0 breathy/relaxed (safe [-0.03, +0.05]; opposite of tension!)
    rd_bias: float  # Fant LF Rd offset: <0 pressed/belted, >0 breathy/relaxed (safe [-0.03, +0.05]; opposite of tension!)
    noiseFloorDb: float | None
    noise_floor_db: float | None
    seed: int
    leadSilenceSec: float
    lead_silence_sec: float
    tailSilenceSec: float
    tail_silence_sec: float
    timeSig: str
    time_sig: str
    tempoMap: Sequence[TempoEventDict | Mapping[str, Any]]
    tempo_map: Sequence[TempoEventDict | Mapping[str, Any]]
    humanize: HumanizeConfigDict | Mapping[str, Any]
    automation: VocalAutomationDict | Mapping[str, Any]
    pitchOverride: ExternalPitchCurveDict | Mapping[str, Any]
    pitch_override: ExternalPitchCurveDict | Mapping[str, Any]
    notes: Sequence[SingingNoteDict | Mapping[str, Any]]

class ChoirPartDict(TypedDict, total=False):
    score: str | VocalScoreDict | Mapping[str, Any]
    voice: VoiceId | str
    style: SingingStyleId | str
    gainDb: float
    gain_db: float
    pan: float
    timingJitterMs: float
    timing_jitter_ms: float
    pitchDetuneCents: float
    pitch_detune_cents: float
    vtScaleJitter: float
    vt_scale_jitter: float
    seedOffset: int
    seed_offset: int
    options: SingOptionsDict | Mapping[str, Any]

class AutoDoubleTrackOptionsDict(TypedDict, total=False):
    copies: int
    spreadPan: float
    spread_pan: float
    maxDelayMs: float
    max_delay_ms: float
    detuneCents: float
    detune_cents: float
    formantSpread: float
    formant_spread: float
    includeCenterLead: bool
    include_center_lead: bool
    doubleGainDb: float
    double_gain_db: float

class EnsembleOptionsDict(TypedDict, total=False):
    sampleRate: int
    sample_rate: int
    includeStems: bool
    include_stems: bool
    normalizePeak: float
    normalize_peak: float
    baseSeed: int
    base_seed: int

class MidiImportOptionsDict(TypedDict, total=False):
    track: int
    channel: int
    defaultLang: SingingLanguageCode | str
    default_lang: SingingLanguageCode | str
    pitchBendRangeCents: float
    pitch_bend_range_cents: float
    overlapPolicy: Literal["error", "truncatePrev", "splitVoice"]
    overlap_policy: Literal["error", "truncatePrev", "splitVoice"]
    defaultVoice: VoiceId | str
    default_voice: VoiceId | str
    defaultStyle: SingingStyleId | str
    default_style: SingingStyleId | str

class LrcExportOptionsDict(TypedDict, total=False):
    title: str
    artist: str
    enhancedWordTags: bool
    enhanced_word_tags: bool
    lineGapSec: float
    line_gap_sec: float

class AssExportOptionsDict(TypedDict, total=False):
    title: str
    fontName: str
    font_name: str
    fontSize: int
    font_size: int
    lineGapSec: float
    line_gap_sec: float

class VoicePrintDict(TypedDict, total=False):
    id: str
    sampleRate: int
    sample_rate: int
    f0MedianHz: float
    f0_median_hz: float
    glottalResidual256: PcmInput
    glottal_residual256: PcmInput
    glottal_residual_256: PcmInput
    cavityFir64: PcmInput
    cavity_fir64: PcmInput
    cavity_fir_64: PcmInput
    residualMix: float
    residual_mix: float
    cavityMix: float
    cavity_mix: float
    flutterCents: float
    flutter_cents: float

class VoiceSliceInputDict(TypedDict, total=False):
    pcm: PcmInput
    sampleRate: int
    sample_rate: int

class VoiceProfileDict(TypedDict):
    id: VoiceId
    gender: Literal["female", "male"]
    labelZh: str
    labelEn: str
    f0Scale: float
    f0SpanMul: float
    formantScale: list[float]
    highFormantScale: float
    bwScale: list[float]
    rdOffset: float
    chestBodyMul: float
    presenceDbOffset: float
    larynxCoupling: float

class SingingNoteGroundTruthDict(TypedDict):
    index: int
    xmin: float
    beatTime: float
    xmax: float
    text: str
    phonetic: str
    midi: float | None
    f0Hz: float
    preUtteranceSec: float
    isMelisma: bool
    isRest: bool

class SingingGroundTruthDict(TypedDict):
    duration: float
    syllables: list[SingingNoteGroundTruthDict]
    phones: list[dict[str, Any]]
    events: list[dict[str, Any]]

class SingingPresetItemDict(TypedDict, total=False):
    id: str
    lang: SingingLanguageCode
    title: str
    subtitle: str
    category: Literal["folk", "classical", "ballad", "pop"]
    voice: VoiceId
    style: SingingStyleId
    bpm: float
    key: str
    toneMode: MandarinToneMode
    highlights: list[str]
    description: str
    lyricsPreview: str
    dsl: str

class SingingPresetGroupDict(TypedDict):
    lang: SingingLanguageCode
    group: str
    description: str
    items: list[SingingPresetItemDict]

class SingOptionsDict(TypedDict, total=False):
    voice: VoiceId | str
    style: SingingStyleId | str
    bpm: float
    lang: SingingLanguageCode | Literal["auto"] | str
    toneMode: MandarinToneMode | str
    tone_mode: MandarinToneMode | str
    transposeSemitones: float
    transpose_semitones: float
    f1Tracking: bool
    f1_tracking: bool
    autoDynamics: bool
    auto_dynamics: bool
    vibrato: VibratoOverride
    vtScale: float
    vt_scale: float
    rdBias: float  # Fant LF Rd offset: <0 pressed/belted, >0 breathy/relaxed (safe [-0.03, +0.05]; opposite of tension!)
    rd_bias: float  # Fant LF Rd offset: <0 pressed/belted, >0 breathy/relaxed (safe [-0.03, +0.05]; opposite of tension!)
    noiseFloorDb: float | None
    noise_floor_db: float | None
    clearNoiseFloor: bool
    clear_noise_floor: bool
    seed: int
    leadSilenceSec: float
    lead_silence_sec: float
    tailSilenceSec: float
    tail_silence_sec: float
    sampleRate: int
    sample_rate: int
    oversample: int
    principles: Mapping[str, bool]
    maxDurationSec: float
    max_duration_sec: float
    isSinging: bool
    is_singing: bool
    voicePrint: VoicePrintDict | Mapping[str, Any] | bool | None
    voice_print: VoicePrintDict | Mapping[str, Any] | bool | None
    voiceSlice: VoiceSliceInputDict | Mapping[str, Any] | None
    voice_slice: VoiceSliceInputDict | Mapping[str, Any] | None

@final
class AudioSamples:
    """Immutable 1-D contiguous `float32` PCM buffer implementing the PEP 3118 buffer protocol.

    Supports `memoryview(pcm)` (`format == 'f'`), `array('f', pcm)`, and zero-copy `numpy.asarray(pcm)`.
    """

    def __init__(self, data: PcmInput | None = None) -> None: ...
    def __len__(self) -> int: ...
    def __bool__(self) -> bool: ...
    def __getitem__(self, index: int) -> float: ...
    def __iter__(self) -> AudioSamplesIter: ...
    def __repr__(self) -> str: ...
    if sys.version_info >= (3, 12):
        def __buffer__(self, flags: int, /) -> memoryview: ...
        def __release_buffer__(self, buffer: memoryview, /) -> None: ...
    def to_list(self) -> list[float]: ...
    def to_bytes(self) -> bytes: ...
    def data_ptr(self) -> int: ...
    @property
    def nbytes(self) -> int: ...
    @property
    def itemsize(self) -> int: ...

@final
class AudioSamplesIter(Iterator[float]):
    def __iter__(self) -> AudioSamplesIter: ...
    def __next__(self) -> float: ...

@final
class SynthResult:
    """Output of `speak()`, `synthesize()`, and `synthesize_ipa()`."""

    @property
    def pcm(self) -> AudioSamples: ...
    @property
    def sample_rate(self) -> int: ...
    @property
    def duration(self) -> float: ...
    @property
    def ground_truth(self) -> dict[str, Any]: ...
    @property
    def curves(self) -> dict[str, list[float]]: ...
    @property
    def meta(self) -> dict[str, Any]: ...
    @property
    def plan(self) -> dict[str, Any]: ...
    @property
    def tokens(self) -> list[dict[str, Any]]: ...
    def to_dict(self) -> dict[str, Any]: ...
    def __repr__(self) -> str: ...

@final
class SynthWavResult:
    """Output of `speak_to_wav()`, `synthesize_to_wav()`, and `synthesize_ipa_to_wav()`."""

    @property
    def pcm(self) -> AudioSamples: ...
    @property
    def sample_rate(self) -> int: ...
    @property
    def duration(self) -> float: ...
    @property
    def wav(self) -> bytes: ...
    @property
    def text_grid(self) -> str: ...
    @property
    def tsv(self) -> str: ...
    @property
    def ground_truth(self) -> dict[str, Any]: ...
    @property
    def curves(self) -> dict[str, list[float]]: ...
    @property
    def meta(self) -> dict[str, Any]: ...
    @property
    def plan(self) -> dict[str, Any]: ...
    @property
    def tokens(self) -> list[dict[str, Any]]: ...
    def to_dict(self) -> dict[str, Any]: ...
    def __repr__(self) -> str: ...

@final
class SingResult:
    """Output of `sing()`."""

    @property
    def pcm(self) -> AudioSamples: ...
    @property
    def sample_rate(self) -> int: ...
    @property
    def duration(self) -> float: ...
    @property
    def ground_truth(self) -> dict[str, Any]: ...
    @property
    def curves(self) -> dict[str, list[float]]: ...
    @property
    def meta(self) -> dict[str, Any]: ...
    @property
    def plan(self) -> dict[str, Any]: ...
    @property
    def score(self) -> dict[str, Any]: ...
    def to_dict(self) -> dict[str, Any]: ...
    def __repr__(self) -> str: ...

@final
class SingWavResult:
    """Output of `sing_to_wav()`."""

    @property
    def pcm(self) -> AudioSamples: ...
    @property
    def sample_rate(self) -> int: ...
    @property
    def duration(self) -> float: ...
    @property
    def wav(self) -> bytes: ...
    @property
    def text_grid(self) -> str: ...
    @property
    def tsv(self) -> str: ...
    @property
    def ground_truth(self) -> dict[str, Any]: ...
    @property
    def curves(self) -> dict[str, list[float]]: ...
    @property
    def meta(self) -> dict[str, Any]: ...
    @property
    def plan(self) -> dict[str, Any]: ...
    @property
    def score(self) -> dict[str, Any]: ...
    def to_dict(self) -> dict[str, Any]: ...
    def __repr__(self) -> str: ...

@final
class PlanSynthResult:
    """Output of `synthesize_from_plan()`."""

    @property
    def pcm(self) -> AudioSamples: ...
    @property
    def sample_rate(self) -> int: ...
    @property
    def duration(self) -> float: ...
    @property
    def curves(self) -> dict[str, list[float]]: ...
    def to_dict(self) -> dict[str, Any]: ...
    def __repr__(self) -> str: ...

@final
class StereoSingResult:
    """Output of `sing_ensemble()` and `sing_auto_double_track()`."""

    @property
    def pcm_left(self) -> AudioSamples: ...
    @property
    def pcm_right(self) -> AudioSamples: ...
    @property
    def interleaved_stereo(self) -> AudioSamples: ...
    @property
    def sample_rate(self) -> int: ...
    @property
    def duration(self) -> float: ...
    @property
    def stems(self) -> list[SingResult] | None: ...
    def to_dict(self) -> dict[str, Any]: ...
    def __repr__(self) -> str: ...

def speak(
    text: str,
    options: Mapping[str, Any] | None = None,
    *,
    lang: LanguageCode | str | None = None,
    voice: VoiceId | str | None = None,
    speed: float | None = None,
    sample_rate: int | None = None,
    voice_print: Mapping[str, Any] | bool | None = None,
    voice_slice: Mapping[str, Any] | None = None,
    **kwargs: Any,
) -> SynthResult: ...

def synthesize(
    text: str,
    options: Mapping[str, Any] | None = None,
    *,
    lang: LanguageCode | str | None = None,
    voice: VoiceId | str | None = None,
    speed: float | None = None,
    sample_rate: int | None = None,
    voice_print: Mapping[str, Any] | bool | None = None,
    voice_slice: Mapping[str, Any] | None = None,
    **kwargs: Any,
) -> SynthResult: ...

def speak_to_wav(
    text: str,
    options: Mapping[str, Any] | None = None,
    *,
    lang: LanguageCode | str | None = None,
    voice: VoiceId | str | None = None,
    speed: float | None = None,
    sample_rate: int | None = None,
    bit_depth: Literal[16, 32] | int | None = None,
    dither: bool | None = None,
    voice_print: Mapping[str, Any] | bool | None = None,
    voice_slice: Mapping[str, Any] | None = None,
    **kwargs: Any,
) -> SynthWavResult: ...

def synthesize_to_wav(
    text: str,
    options: Mapping[str, Any] | None = None,
    *,
    lang: LanguageCode | str | None = None,
    voice: VoiceId | str | None = None,
    speed: float | None = None,
    sample_rate: int | None = None,
    bit_depth: Literal[16, 32] | int | None = None,
    dither: bool | None = None,
    voice_print: Mapping[str, Any] | bool | None = None,
    voice_slice: Mapping[str, Any] | None = None,
    **kwargs: Any,
) -> SynthWavResult: ...

def synthesize_ipa(
    ipa_text: str,
    options: Mapping[str, Any] | None = None,
    *,
    format: IpaFormatId | str | None = None,
    voice: VoiceId | str | None = None,
    f0: float | None = None,
    vt_scale: float | None = None,
    speed: float | None = None,
    sample_rate: int | None = None,
    voice_print: Mapping[str, Any] | bool | None = None,
    voice_slice: Mapping[str, Any] | None = None,
    **kwargs: Any,
) -> SynthResult: ...

def synthesize_ipa_to_wav(
    ipa_text: str,
    options: Mapping[str, Any] | None = None,
    *,
    format: IpaFormatId | str | None = None,
    voice: VoiceId | str | None = None,
    f0: float | None = None,
    vt_scale: float | None = None,
    speed: float | None = None,
    sample_rate: int | None = None,
    bit_depth: Literal[16, 32] | int | None = None,
    dither: bool | None = None,
    voice_print: Mapping[str, Any] | bool | None = None,
    voice_slice: Mapping[str, Any] | None = None,
    **kwargs: Any,
) -> SynthWavResult: ...

def sing(
    score: str | VocalScoreDict | Mapping[str, Any],
    options: SingOptionsDict | Mapping[str, Any] | None = None,
    *,
    voice: VoiceId | str | None = None,
    style: SingingStyleId | str | None = None,
    bpm: float | None = None,
    lang: SingingLanguageCode | str | None = None,
    tone_mode: MandarinToneMode | str | None = None,
    transpose_semitones: float | None = None,
    f1_tracking: bool | None = None,
    auto_dynamics: bool | None = None,
    vibrato: VibratoOverride | None = None,
    vt_scale: float | None = None,
    rd_bias: float | None = None,
    noise_floor_db: float | None = None,
    clear_noise_floor: bool | None = None,
    seed: int | None = None,
    lead_silence_sec: float | None = None,
    tail_silence_sec: float | None = None,
    sample_rate: int | None = None,
    oversample: int | None = None,
    principles: Mapping[str, bool] | None = None,
    max_duration_sec: float | None = None,
    is_singing: bool | None = None,
    voice_print: VoicePrintDict | Mapping[str, Any] | bool | None = None,
    voice_slice: VoiceSliceInputDict | Mapping[str, Any] | None = None,
    **kwargs: Any,
) -> SingResult: ...

def sing_to_wav(
    score: str | VocalScoreDict | Mapping[str, Any],
    options: SingOptionsDict | Mapping[str, Any] | None = None,
    *,
    voice: VoiceId | str | None = None,
    style: SingingStyleId | str | None = None,
    bpm: float | None = None,
    lang: SingingLanguageCode | str | None = None,
    tone_mode: MandarinToneMode | str | None = None,
    transpose_semitones: float | None = None,
    f1_tracking: bool | None = None,
    auto_dynamics: bool | None = None,
    vibrato: VibratoOverride | None = None,
    vt_scale: float | None = None,
    rd_bias: float | None = None,
    noise_floor_db: float | None = None,
    clear_noise_floor: bool | None = None,
    seed: int | None = None,
    lead_silence_sec: float | None = None,
    tail_silence_sec: float | None = None,
    sample_rate: int | None = None,
    oversample: int | None = None,
    principles: Mapping[str, bool] | None = None,
    max_duration_sec: float | None = None,
    is_singing: bool | None = None,
    bit_depth: Literal[16, 32] | int | None = None,
    dither: bool | None = None,
    text_grid_options: Mapping[str, Any] | None = None,
    tsv_options: Mapping[str, Any] | None = None,
    voice_print: VoicePrintDict | Mapping[str, Any] | bool | None = None,
    voice_slice: VoiceSliceInputDict | Mapping[str, Any] | None = None,
    **kwargs: Any,
) -> SingWavResult: ...

def compile_singing(
    score: str | VocalScoreDict | Mapping[str, Any],
    options: SingOptionsDict | Mapping[str, Any] | None = None,
    *,
    voice: VoiceId | str | None = None,
    style: SingingStyleId | str | None = None,
    bpm: float | None = None,
    lang: SingingLanguageCode | str | None = None,
    tone_mode: MandarinToneMode | str | None = None,
    transpose_semitones: float | None = None,
    f1_tracking: bool | None = None,
    auto_dynamics: bool | None = None,
    vibrato: VibratoOverride | None = None,
    vt_scale: float | None = None,
    rd_bias: float | None = None,
    noise_floor_db: float | None = None,
    clear_noise_floor: bool | None = None,
    seed: int | None = None,
    lead_silence_sec: float | None = None,
    tail_silence_sec: float | None = None,
    voice_print: VoicePrintDict | Mapping[str, Any] | bool | None = None,
    voice_slice: VoiceSliceInputDict | Mapping[str, Any] | None = None,
    **kwargs: Any,
) -> dict[str, Any]: ...

def compile_singing_score(
    score: str | VocalScoreDict | Mapping[str, Any],
    options: SingOptionsDict | Mapping[str, Any] | None = None,
    *,
    voice: VoiceId | str | None = None,
    style: SingingStyleId | str | None = None,
    bpm: float | None = None,
    lang: SingingLanguageCode | str | None = None,
    tone_mode: MandarinToneMode | str | None = None,
    transpose_semitones: float | None = None,
    f1_tracking: bool | None = None,
    auto_dynamics: bool | None = None,
    vibrato: VibratoOverride | None = None,
    vt_scale: float | None = None,
    rd_bias: float | None = None,
    noise_floor_db: float | None = None,
    clear_noise_floor: bool | None = None,
    seed: int | None = None,
    lead_silence_sec: float | None = None,
    tail_silence_sec: float | None = None,
    voice_print: VoicePrintDict | Mapping[str, Any] | bool | None = None,
    voice_slice: VoiceSliceInputDict | Mapping[str, Any] | None = None,
    **kwargs: Any,
) -> dict[str, Any]: ...

def parse_singing_dsl(
    dsl: str,
    default_bpm: float | None = None,
    default_lang: str | None = None,
) -> VocalScoreDict: ...

def midi_to_hz(midi: float) -> float: ...
def hz_to_midi(hz: float) -> float: ...
def parse_pitch_str_to_midi(pitch: str, key_base_midi: float = 60.0) -> float | None: ...
def detect_singing_language(
    score_or_notes: str | VocalScoreDict | Sequence[SingingNoteDict | Mapping[str, Any]] | Mapping[str, Any],
) -> SingingLanguageCode: ...

def sing_ensemble(
    parts: Sequence[ChoirPartDict | Mapping[str, Any]],
    options: EnsembleOptionsDict | Mapping[str, Any] | None = None,
    *,
    sample_rate: int | None = None,
    include_stems: bool | None = None,
    normalize_peak: float | None = None,
    base_seed: int | None = None,
    **kwargs: Any,
) -> StereoSingResult: ...

def sing_auto_double_track(
    score: str | VocalScoreDict | Mapping[str, Any],
    options: SingOptionsDict | Mapping[str, Any] | None = None,
    adt_options: AutoDoubleTrackOptionsDict | Mapping[str, Any] | None = None,
    *,
    copies: int | None = None,
    spread_pan: float | None = None,
    max_delay_ms: float | None = None,
    detune_cents: float | None = None,
    formant_spread: float | None = None,
    include_center_lead: bool | None = None,
    double_gain_db: float | None = None,
    voice: VoiceId | str | None = None,
    style: SingingStyleId | str | None = None,
    bpm: float | None = None,
    lang: SingingLanguageCode | str | None = None,
    noise_floor_db: float | None = ...,
    clear_noise_floor: bool | None = None,
    sample_rate: int | None = None,
    voice_print: VoicePrintDict | Mapping[str, Any] | bool | None = None,
    voice_slice: VoiceSliceInputDict | Mapping[str, Any] | None = None,
    **kwargs: Any,
) -> StereoSingResult: ...

def import_midi_vocal(
    smf_bytes: bytes,
    options: MidiImportOptionsDict | Mapping[str, Any] | None = None,
    *,
    track: int | None = None,
    channel: int | None = None,
    default_lang: SingingLanguageCode | str | None = None,
    pitch_bend_range_cents: float | None = None,
    overlap_policy: Literal["error", "truncatePrev", "splitVoice"] | str | None = None,
    default_voice: VoiceId | str | None = None,
    default_style: SingingStyleId | str | None = None,
    **kwargs: Any,
) -> VocalScoreDict: ...

def encode_wav_stereo(
    left: PcmInput,
    right: PcmInput,
    sample_rate: int = 24000,
    dither: bool = False,
) -> bytes: ...

def singing_ground_truth_to_lrc(
    ground_truth: SingingGroundTruthDict | Mapping[str, Any],
    options: LrcExportOptionsDict | Mapping[str, Any] | None = None,
    *,
    title: str | None = None,
    artist: str | None = None,
    enhanced_word_tags: bool | None = None,
    line_gap_sec: float | None = None,
    **kwargs: Any,
) -> str: ...

def singing_ground_truth_to_ass(
    ground_truth: SingingGroundTruthDict | Mapping[str, Any],
    options: AssExportOptionsDict | Mapping[str, Any] | None = None,
    *,
    title: str | None = None,
    font_name: str | None = None,
    font_size: int | None = None,
    line_gap_sec: float | None = None,
    **kwargs: Any,
) -> str: ...

def extract_voice_print(
    pcm: PcmInput,
    sample_rate: int = 24000,
    options: Mapping[str, Any] | None = None,
    **kwargs: Any,
) -> VoicePrintDict: ...

class CodeSwitchSpanDict(TypedDict):
    lang: Literal["zh", "ja", "en", "ko", "ipa"]
    text: str
    pauseAfterSec: float

class PresetLikeDict(TypedDict, total=False):
    id: str
    title: str
    input: str
    text: str
    pinyin: str
    kana: str
    romaji: str
    ipa: str
    xsampa: str
    arpabet: str
    lang: str

def detect_language(text: str, hint: str | None = None) -> str: ...
def normalize_language_code(lang: str | None = None) -> Literal["zh", "ja", "en", "ko", "ipa"] | None: ...
def segment_code_switched_utterance(text: str) -> list[CodeSwitchSpanDict]: ...
def hanzi_to_pinyin(text: str) -> str: ...
def xsampa_to_ipa(xsampa: str) -> str: ...
def is_universal_ipa_string(text: str) -> bool: ...

def encode_wav(
    pcm: PcmInput,
    sample_rate: int | None = None,
    bit_depth: Literal[16, 32] | int = 16,
    dither: bool = False,
) -> bytes: ...

def decode_wav(wav_bytes: bytes) -> tuple[AudioSamples, int]: ...
def studio_voice_prints() -> dict[str, VoicePrintDict]: ...
def get_studio_voice_print(voice: VoiceId | str | None = None) -> VoicePrintDict: ...
def get_voice_profiles() -> list[VoiceProfileDict]: ...
def resolve_voice_profile(voice: VoiceId | str | None = None) -> VoiceProfileDict: ...
def supported_voices() -> list[str]: ...
def presets(lang: str | None = None) -> dict[str, Any]: ...
def extract_preset_input(
    item: str | PresetLikeDict | Mapping[str, Any] | None,
    lang: str | None = None,
) -> str: ...
def extract_preset_display_sub(
    item: PresetLikeDict | Mapping[str, Any] | None,
    lang: str | None = None,
) -> str: ...
def singing_presets(lang: str | None = None) -> list[SingingPresetItemDict]: ...
def get_singing_preset_by_id(id: str) -> SingingPresetItemDict | None: ...
def get_singing_preset_groups() -> list[SingingPresetGroupDict]: ...

def synthesize_from_plan(
    plan: Mapping[str, Any],
    options: Mapping[str, Any] | None = None,
    *,
    sample_rate: int | None = None,
    oversample: int | None = None,
    is_singing: bool | None = None,
    voice_print: Mapping[str, Any] | bool | None = None,
    voice_slice: Mapping[str, Any] | None = None,
    **kwargs: Any,
) -> PlanSynthResult: ...

def compile_multilingual_utterance(
    text: str,
    options: Mapping[str, Any] | None = None,
    *,
    lang: LanguageCode | str | None = None,
    voice: VoiceId | str | None = None,
    speed: float | None = None,
    **kwargs: Any,
) -> dict[str, Any]: ...

def compile_ipa_utterance(
    ipa_text: str,
    options: Mapping[str, Any] | None = None,
    *,
    format: IpaFormatId | str | None = None,
    voice: VoiceId | str | None = None,
    f0: float | None = None,
    vt_scale: float | None = None,
    speed: float | None = None,
    **kwargs: Any,
) -> dict[str, Any]: ...

def ground_truth_to_textgrid(
    ground_truth: Mapping[str, Any],
    options: Mapping[str, Any] | None = None,
    **kwargs: Any,
) -> str: ...

def ground_truth_to_tsv(
    ground_truth: Mapping[str, Any],
    options: Mapping[str, Any] | None = None,
    **kwargs: Any,
) -> str: ...

def register_japanese_lexicon(
    entries: Mapping[str, str | Mapping[str, Any]],
) -> None: ...

def clear_japanese_lexicon() -> None: ...
def has_japanese_lexicon() -> bool: ...
def load_japanese_dict_bytes(dict_bytes: bytes) -> None: ...
def load_japanese_dict_dir(path: str) -> None: ...
def clear_japanese_dict() -> None: ...
def has_japanese_dict() -> bool: ...
def is_jpreprocess_enabled() -> bool: ...
