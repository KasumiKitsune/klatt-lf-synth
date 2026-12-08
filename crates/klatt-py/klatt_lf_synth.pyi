"""PEP 484 type stubs for `klatt_lf_synth` (Zero-dependency physical speech & singing synthesizer)."""

from collections.abc import Iterable, Iterator, Mapping, Sequence
import sys
from typing import Any, Literal, TypeAlias, final

if sys.version_info >= (3, 12):
    from collections.abc import Buffer as _Buffer
else:
    _Buffer: TypeAlias = bytes | bytearray | memoryview | Any

__version__: str

VoiceId: TypeAlias = Literal[
    "female",
    "female_warm",
    "female_bright",
    "male",
    "male_bright",
    "male_deep",
]

LanguageCode: TypeAlias = Literal["zh", "ja", "en", "ipa", "xsampa", "auto", "mix"]
SingingStyleId: TypeAlias = Literal["pop", "ballad", "classical"]
MandarinToneMode: TypeAlias = Literal["neutral", "ornamental"]
IpaFormatId: TypeAlias = Literal["ipa", "xsampa"]
PcmInput: TypeAlias = AudioSamples | _Buffer | Sequence[float] | Iterable[float]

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
    score: str | Mapping[str, Any],
    options: Mapping[str, Any] | None = None,
    *,
    voice: VoiceId | str | None = None,
    style: SingingStyleId | str | None = None,
    bpm: float | None = None,
    lang: str | None = None,
    tone_mode: MandarinToneMode | str | None = None,
    transpose_semitones: float | None = None,
    sample_rate: int | None = None,
    voice_print: Mapping[str, Any] | bool | None = None,
    voice_slice: Mapping[str, Any] | None = None,
    **kwargs: Any,
) -> SingResult: ...

def sing_to_wav(
    score: str | Mapping[str, Any],
    options: Mapping[str, Any] | None = None,
    *,
    voice: VoiceId | str | None = None,
    style: SingingStyleId | str | None = None,
    bpm: float | None = None,
    lang: str | None = None,
    tone_mode: MandarinToneMode | str | None = None,
    transpose_semitones: float | None = None,
    sample_rate: int | None = None,
    bit_depth: Literal[16, 32] | int | None = None,
    dither: bool | None = None,
    voice_print: Mapping[str, Any] | bool | None = None,
    voice_slice: Mapping[str, Any] | None = None,
    **kwargs: Any,
) -> SingWavResult: ...

def extract_voice_print(
    pcm: PcmInput,
    sample_rate: int = 24000,
    options: Mapping[str, Any] | None = None,
    **kwargs: Any,
) -> dict[str, Any]: ...

def detect_language(text: str, hint: str | None = None) -> str: ...
def hanzi_to_pinyin(text: str) -> str: ...
def xsampa_to_ipa(xsampa: str) -> str: ...

def encode_wav(
    pcm: PcmInput,
    sample_rate: int = 24000,
    bit_depth: Literal[16, 32] | int = 16,
    dither: bool = False,
) -> bytes: ...

def decode_wav(wav_bytes: bytes) -> tuple[AudioSamples, int]: ...
def studio_voice_prints() -> dict[str, dict[str, Any]]: ...
def supported_voices() -> list[str]: ...
def presets(lang: str | None = None) -> dict[str, Any]: ...
def singing_presets(lang: str | None = None) -> list[dict[str, Any]]: ...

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
