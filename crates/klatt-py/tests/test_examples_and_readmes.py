"""Regression tests for xiangsheng theater example schema usage and PyPI README URLs."""

from __future__ import annotations

import ast
import importlib.util
from pathlib import Path
import re
import tomllib

REPO_ROOT = Path(__file__).resolve().parents[3]
EXAMPLE_PATH = REPO_ROOT / "examples" / "xiangsheng_theater" / "make_xiangsheng_natural.py"
CORE_TYPES_PATH = REPO_ROOT / "crates" / "klatt-core" / "src" / "types.rs"
PY_CRATE_DIR = REPO_ROOT / "crates" / "klatt-py"
PY_README_PATH = PY_CRATE_DIR / "README.md"
WASM_README_PATH = REPO_ROOT / "crates" / "klatt-wasm" / "README.md"
SYNC_SCRIPT_PATH = PY_CRATE_DIR / "scripts" / "sync_readme.py"
PYPROJECT_PATH = PY_CRATE_DIR / "pyproject.toml"


def _load_apply_time_map():
    source = EXAMPLE_PATH.read_text(encoding="utf-8")
    tree = ast.parse(source, filename=str(EXAMPLE_PATH))
    func_node = next(
        (node for node in tree.body if isinstance(node, ast.FunctionDef) and node.name == "_apply_time_map"),
        None,
    )
    assert func_node is not None, "_apply_time_map not found in make_xiangsheng_natural.py"
    module = ast.Module(body=[func_node], type_ignores=[])
    ast.fix_missing_locations(module)
    ns: dict[str, object] = {}
    exec(compile(module, str(EXAMPLE_PATH), "exec"), ns)
    return ns["_apply_time_map"]


def _load_sync_readme_module():
    spec = importlib.util.spec_from_file_location("sync_readme", SYNC_SCRIPT_PATH)
    assert spec is not None and spec.loader is not None
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def _parse_synthesize_options_camel_keys() -> set[str]:
    text = CORE_TYPES_PATH.read_text(encoding="utf-8")
    m = re.search(r"pub struct SynthesizeOptions\s*\{(.*?)\n\}", text, re.DOTALL)
    assert m is not None, "Could not locate SynthesizeOptions in crates/klatt-core/src/types.rs"
    keys: set[str] = set()
    for field in re.findall(r"pub\s+([a-z0-9_]+)\s*:", m.group(1)):
        parts = field.split("_")
        camel = parts[0] + "".join(p.capitalize() for p in parts[1:])
        keys.add(camel)
    return keys


def _strip_fenced_code_blocks(markdown: str) -> tuple[str, str]:
    outside: list[str] = []
    inside: list[str] = []
    fence_char: str | None = None
    fence_len = 0
    for line in markdown.splitlines():
        if fence_char is None:
            m = re.match(r"^\s{0,3}(`{3,})[^`]*$", line) or re.match(r"^\s{0,3}(~{3,}).*$", line)
            if m:
                fence_char = m.group(1)[0]
                fence_len = len(m.group(1))
                inside.append(line)
            else:
                outside.append(line)
        else:
            inside.append(line)
            if re.match(rf"^\s{{0,3}}{re.escape(fence_char)}{{{fence_len},}}\s*$", line):
                fence_char = None
                fence_len = 0
    return "\n".join(outside), "\n".join(inside)


def test_apply_time_map_warps_consonants_and_stop_closures_start_end():
    apply_time_map = _load_apply_time_map()
    plan = {
        "knots": [{"t": 0.1, "f0": 150.0}, {"t": 0.4, "f0": 180.0}],
        "consonants": [
            {"kind": "burst", "manner": "stop", "start": 0.2, "end": 0.25, "attackMs": 4.0},
            {"kind": "fric", "start": 0.35, "end": 0.45},
        ],
        "stopClosures": [
            {"start": 0.15, "end": 0.2, "attenDb": -40.0},
        ],
        "landmarks": [0.1, 0.2, 0.4],
        "duration": 0.5,
    }

    # Stretch everything after t=0.2 by 1.5x
    def warp(t: float) -> float:
        return t if t <= 0.2 else 0.2 + (t - 0.2) * 1.5

    apply_time_map(plan, warp)

    assert plan["knots"][0]["t"] == 0.1
    assert abs(plan["knots"][1]["t"] - 0.5) < 1e-9

    assert abs(plan["consonants"][0]["start"] - 0.2) < 1e-9
    assert abs(plan["consonants"][0]["end"] - 0.275) < 1e-9
    assert abs(plan["consonants"][1]["start"] - 0.425) < 1e-9
    assert abs(plan["consonants"][1]["end"] - 0.575) < 1e-9

    assert abs(plan["stopClosures"][0]["start"] - 0.15) < 1e-9
    assert abs(plan["stopClosures"][0]["end"] - 0.2) < 1e-9

    assert abs(plan["landmarks"][2] - 0.5) < 1e-9
    assert abs(plan["duration"] - 0.65) < 1e-9


def test_xiangsheng_speak_calls_use_only_valid_synthesize_options():
    valid_keys = _parse_synthesize_options_camel_keys()
    forbidden_singing_keys = {"clearNoiseFloor", "leadSilenceSec", "tailSilenceSec"}

    source = EXAMPLE_PATH.read_text(encoding="utf-8")
    tree = ast.parse(source, filename=str(EXAMPLE_PATH))

    speak_calls = [
        node
        for node in ast.walk(tree)
        if isinstance(node, ast.Call)
        and isinstance(node.func, ast.Attribute)
        and isinstance(node.func.value, ast.Name)
        and node.func.value.id == "klatt"
        and node.func.attr == "speak"
    ]
    assert len(speak_calls) >= 3, f"Expected at least 3 klatt.speak calls, found {len(speak_calls)}"

    saw_noise_floor_db = False
    for call in speak_calls:
        for kw in call.keywords:
            if kw.arg == "options" and isinstance(kw.value, ast.Dict):
                for key_node in kw.value.keys:
                    assert isinstance(key_node, ast.Constant) and isinstance(key_node.value, str)
                    key = key_node.value
                    assert key not in forbidden_singing_keys, (
                        f"Singing-only key {key!r} passed to klatt.speak at line {call.lineno}"
                    )
                    assert key in valid_keys, (
                        f"Unknown SynthesizeOptions key {key!r} passed to klatt.speak at line {call.lineno}"
                    )
                    if key == "noiseFloorDb":
                        saw_noise_floor_db = True

    assert saw_noise_floor_db, "Expected klatt.speak calls to pass noiseFloorDb"


def test_pyproject_uses_local_readme_and_no_relative_links_outside_fences():
    pyproject = tomllib.loads(PYPROJECT_PATH.read_text(encoding="utf-8"))
    assert pyproject["project"]["readme"] == "README.md"

    sync_mod = _load_sync_readme_module()
    root_readme = (REPO_ROOT / "README.md").read_text(encoding="utf-8")
    expected = sync_mod.rewrite_readme_relative_urls(root_readme, REPO_ROOT)

    assert PY_README_PATH.exists(), "crates/klatt-py/README.md must exist and be committed"
    py_readme = PY_README_PATH.read_text(encoding="utf-8")
    assert py_readme == expected, "crates/klatt-py/README.md is out of sync with root README.md"
    assert WASM_README_PATH.read_text(encoding="utf-8") == py_readme

    outside_fences, inside_fences = _strip_fenced_code_blocks(py_readme)
    relative_matches = re.findall(r"(?:\]\(\s*|\b(?:src|srcset|href)\s*=\s*[\"'])(\./[^)\"'\s]+)", outside_fences)
    assert relative_matches == [], f"Found unrewritten relative links outside code blocks: {relative_matches}"

    # Verify absolute URLs for key assets, files, and directories
    assert "https://raw.githubusercontent.com/KasumiKitsune/klatt-lf-synth/main/assets/logo.svg" in outside_fences
    assert "https://raw.githubusercontent.com/KasumiKitsune/klatt-lf-synth/main/assets/logo-dark.svg" in outside_fences
    assert "https://github.com/KasumiKitsune/klatt-lf-synth/blob/main/Cargo.toml" in outside_fences
    assert "https://github.com/KasumiKitsune/klatt-lf-synth/blob/main/LICENSE" in outside_fences
    assert "https://github.com/KasumiKitsune/klatt-lf-synth/tree/main/crates/klatt-py" in outside_fences
    assert "https://github.com/KasumiKitsune/klatt-lf-synth/tree/main/crates/klatt-wasm" in outside_fences
    assert "https://github.com/KasumiKitsune/klatt-lf-synth/tree/main/examples/shiroko-vox/" in outside_fences
    assert "https://github.com/KasumiKitsune/klatt-lf-synth/tree/main/examples/xiangsheng_theater/" in outside_fences

    # Verify relative paths inside fenced code blocks remain intact
    assert "./klatt_lf_synth.wasm" in inside_fences
    assert "./test/*.test.mjs" in inside_fences
