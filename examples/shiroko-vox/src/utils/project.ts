import type { VoicePrint } from 'klatt-lf-synth';
import pkg from '../../package.json';
import type { StudioStore } from '../store/useStudioStore';
import type {
  JapaneseLexiconRow,
  KvoxProjectFile,
  SerializedVoicePrint,
  StudioTab,
} from '../types/studio';

const PROJECT_SCHEMA = 'shiroko-vox.project.v1';
const APP_VERSION = pkg.version;
const RESIDUAL_LEN = 256;
const CAVITY_FIR_LEN = 64;
const VALID_TABS: readonly StudioTab[] = ['speech', 'singing', 'ipa', 'voiceprint', 'plan'];

function finiteOr(value: unknown, fallback: number): number {
  return typeof value === 'number' && Number.isFinite(value) ? value : fallback;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function toFiniteNumber(value: unknown, field: string, requirePositive = false): number {
  if (typeof value !== 'number' || !Number.isFinite(value)) {
    throw new Error(`字段 "${field}" 必须是有效数字。`);
  }
  if (requirePositive && value <= 0) {
    throw new Error(`字段 "${field}" 必须大于 0。`);
  }
  return value;
}

function toFloat32Vector(value: unknown, field: string, expectedLength: number): Float32Array {
  let rawArray: ArrayLike<number>;
  if (Array.isArray(value) || value instanceof Float32Array || value instanceof Float64Array) {
    rawArray = value;
  } else {
    throw new Error(`声纹字段 "${field}" 必须是数字数组。`);
  }
  if (rawArray.length !== expectedLength) {
    throw new Error(
      `声纹字段 "${field}" 长度应为 ${expectedLength}，实际为 ${rawArray.length}。`
    );
  }
  const out = new Float32Array(expectedLength);
  for (let i = 0; i < expectedLength; i++) {
    const n = rawArray[i];
    if (typeof n !== 'number' || !Number.isFinite(n)) {
      throw new Error(`声纹字段 "${field}[${i}]" 包含非有限数值。`);
    }
    out[i] = n;
  }
  return out;
}

export function serializeVoicePrint(vp: VoicePrint): SerializedVoicePrint {
  return {
    id: vp.id,
    sampleRate: vp.sampleRate,
    f0MedianHz: vp.f0MedianHz,
    glottalResidual256: Array.from(vp.glottalResidual256, (v) => (Number.isFinite(v) ? v : 0)),
    cavityFir64: Array.from(vp.cavityFir64, (v) => (Number.isFinite(v) ? v : 0)),
    residualMix: vp.residualMix,
    cavityMix: vp.cavityMix,
    flutterCents: vp.flutterCents,
  };
}

export function deserializeVoicePrint(
  raw: string | SerializedVoicePrint | Record<string, unknown>
): VoicePrint {
  let parsed: unknown = raw;
  if (typeof raw === 'string') {
    try {
      parsed = JSON.parse(raw);
    } catch (err) {
      const detail = err instanceof Error ? err.message : String(err);
      throw new Error(`声纹 JSON 格式错误：${detail}`);
    }
  }

  if (!isRecord(parsed)) {
    throw new Error('声纹数据无效：根节点必须是 JSON 对象。');
  }

  const id = typeof parsed.id === 'string' && parsed.id.trim() ? parsed.id.trim() : 'imported_vp';
  const sampleRate = toFiniteNumber(parsed.sampleRate, 'sampleRate', true);
  const f0MedianHz = toFiniteNumber(parsed.f0MedianHz, 'f0MedianHz', true);
  const glottalResidual256 = toFloat32Vector(
    parsed.glottalResidual256,
    'glottalResidual256',
    RESIDUAL_LEN
  );
  const cavityFir64 = toFloat32Vector(parsed.cavityFir64, 'cavityFir64', CAVITY_FIR_LEN);
  const residualMix = toFiniteNumber(parsed.residualMix, 'residualMix');
  const cavityMix = toFiniteNumber(parsed.cavityMix, 'cavityMix');
  const flutterCents = toFiniteNumber(parsed.flutterCents, 'flutterCents');

  return {
    id,
    sampleRate,
    f0MedianHz,
    glottalResidual256,
    cavityFir64,
    residualMix,
    cavityMix,
    flutterCents,
  };
}

export function serializeProject(state: StudioStore): string {
  const { spans: _spans, targetGuide: _speechGuide, pinyinPreview: _pinyin, ...speechData } =
    state.speech;
  const {
    isValidUniversalIpa: _validIpa,
    convertedIpaPreview: _convIpa,
    hanziPinyinResult: _hanziPy,
    targetGuide: _ipaGuide,
    tokens: _tokens,
    ...ipaData
  } = state.ipa;

  const project: KvoxProjectFile = {
    schema: PROJECT_SCHEMA,
    appVersion: APP_VERSION,
    savedAt: new Date().toISOString(),
    projectName: state.projectName,
    activeTab: state.activeTab,
    sampleRate: state.sampleRate,
    oversample: state.oversample,
    principles: { ...state.principles },
    speech: structuredClone(speechData),
    ipa: structuredClone(ipaData),
    singing: {
      tracks: state.singing.tracks.map(
        ({ parseError: _parseError, compiledGt: _compiledGt, ...rest }) => ({
          ...rest,
          score: structuredClone(rest.score),
        })
      ),
      activeTrackId: state.singing.activeTrackId,
      adtEnabled: state.singing.adtEnabled,
      adt: { ...state.singing.adt },
      ensemble: { ...state.singing.ensemble },
      activePresetId: state.singing.activePresetId,
    },
    customVoicePrints: state.customVoicePrints.map(
      ({ rawPcm: _rawPcm, rawSampleRate: _rawSampleRate, data, ...meta }) => ({
        ...meta,
        extractParams: { ...meta.extractParams },
        data: serializeVoicePrint(data),
      })
    ),
    japaneseLexicon: state.japaneseLexicon.map((row) => ({ ...row })),
    plan: state.planLab.plan ? structuredClone(state.planLab.plan) : null,
  };

  return JSON.stringify(project, null, 2);
}

export function parseProjectJson(raw: string): KvoxProjectFile {
  let parsed: unknown;
  try {
    parsed = JSON.parse(raw);
  } catch (err) {
    const detail = err instanceof Error ? err.message : String(err);
    throw new Error(`工程文件 JSON 解析失败：${detail}`);
  }

  if (!isRecord(parsed)) {
    throw new Error('工程文件格式无效：根节点必须是对象。');
  }

  if (parsed.schema !== PROJECT_SCHEMA) {
    throw new Error(
      `不支持的工程文件版本（schema=${String(parsed.schema ?? '缺失')}，需要 "${PROJECT_SCHEMA}"）。`
    );
  }

  if (!isRecord(parsed.speech)) {
    throw new Error('工程文件缺少有效的 speech 配置段。');
  }
  if (!isRecord(parsed.ipa)) {
    throw new Error('工程文件缺少有效的 ipa 配置段。');
  }
  if (!isRecord(parsed.singing) || !Array.isArray(parsed.singing.tracks)) {
    throw new Error('工程文件缺少有效的 singing.tracks 轨列表。');
  }
  if (parsed.japaneseLexicon !== undefined && !Array.isArray(parsed.japaneseLexicon)) {
    throw new Error('工程文件字段 japaneseLexicon 必须是数组。');
  }
  if (parsed.plan !== undefined && parsed.plan !== null) {
    if (!isRecord(parsed.plan) || !Array.isArray(parsed.plan.knots)) {
      throw new Error('工程文件字段 plan 无效：缺少 knots 数组。');
    }
  }

  const validatedTracks = parsed.singing.tracks.map((rawTrack, index) => {
    if (!isRecord(rawTrack) || !isRecord(rawTrack.score) || !Array.isArray(rawTrack.score.notes)) {
      throw new Error(`工程文件第 ${index + 1} 条歌唱轨道缺少有效的 score.notes 音符数组。`);
    }
    return {
      ...rawTrack,
      id: typeof rawTrack.id === 'string' && rawTrack.id.trim() ? rawTrack.id : `track-${index + 1}`,
      name:
        typeof rawTrack.name === 'string' && rawTrack.name.trim()
          ? rawTrack.name
          : `声部 ${index + 1}`,
      colorIndex: Math.max(0, Math.trunc(finiteOr(rawTrack.colorIndex, index))),
      gainDb: finiteOr(rawTrack.gainDb, 0),
      pan: Math.max(-1, Math.min(1, finiteOr(rawTrack.pan, 0))),
      timingJitterMs: Math.max(0, finiteOr(rawTrack.timingJitterMs, 0)),
      pitchDetuneCents: finiteOr(rawTrack.pitchDetuneCents, 0),
      vtScaleJitter: Math.max(0, finiteOr(rawTrack.vtScaleJitter, 0)),
      seedOffset: Math.trunc(finiteOr(rawTrack.seedOffset, 0)),
      mute: Boolean(rawTrack.mute),
      solo: Boolean(rawTrack.solo),
      visibleGhost: rawTrack.visibleGhost !== false,
      clearNoiseFloor: rawTrack.clearNoiseFloor !== false,
      key: typeof rawTrack.key === 'string' && rawTrack.key.trim() ? rawTrack.key : 'C4',
      dsl: typeof rawTrack.dsl === 'string' ? rawTrack.dsl : '',
      voicePrintId:
        typeof rawTrack.voicePrintId === 'string' && rawTrack.voicePrintId.trim()
          ? rawTrack.voicePrintId
          : 'studio',
      score: {
        ...rawTrack.score,
        bpm: Math.max(20, Math.min(360, finiteOr(rawTrack.score.bpm, 120))),
        notes: rawTrack.score.notes,
      },
    };
  });

  const validatedLexicon: JapaneseLexiconRow[] = Array.isArray(parsed.japaneseLexicon)
    ? parsed.japaneseLexicon
        .filter((row): row is Record<string, unknown> => isRecord(row))
        .map((row, index) => ({
          id: typeof row.id === 'string' && row.id.trim() ? row.id : `lex-${index + 1}`,
          surface: typeof row.surface === 'string' ? row.surface : '',
          kana: typeof row.kana === 'string' ? row.kana : '',
          accent:
            typeof row.accent === 'number' && Number.isFinite(row.accent)
              ? Math.trunc(row.accent)
              : null,
        }))
    : [];

  const rawVoicePrints = parsed.customVoicePrints ?? [];
  if (!Array.isArray(rawVoicePrints)) {
    throw new Error('工程文件字段 customVoicePrints 必须是数组。');
  }

  const validatedVoicePrints: KvoxProjectFile['customVoicePrints'] = rawVoicePrints.map(
    (entry, index) => {
      if (!isRecord(entry) || !isRecord(entry.data)) {
        throw new Error(`工程文件第 ${index + 1} 条自定义声纹记录结构无效。`);
      }
      const normalized = serializeVoicePrint(deserializeVoicePrint(entry.data));
      const source =
        entry.source === 'mic' || entry.source === 'json' || entry.source === 'wav'
          ? entry.source
          : 'json';
      const ep = isRecord(entry.extractParams) ? entry.extractParams : {};
      return {
        id: typeof entry.id === 'string' && entry.id.trim() ? entry.id : normalized.id,
        label: typeof entry.label === 'string' && entry.label.trim() ? entry.label : normalized.id,
        source,
        createdAt:
          typeof entry.createdAt === 'string' ? entry.createdAt : new Date().toISOString(),
        data: normalized,
        extractParams: {
          targetSampleRate: finiteOr(ep.targetSampleRate, normalized.sampleRate),
          f0MinHz: finiteOr(ep.f0MinHz, 75),
          f0MaxHz: finiteOr(ep.f0MaxHz, 520),
          residualMix: finiteOr(ep.residualMix, normalized.residualMix),
          cavityMix: finiteOr(ep.cavityMix, normalized.cavityMix),
          flutterCents: finiteOr(ep.flutterCents, normalized.flutterCents),
          airShelfDb: finiteOr(ep.airShelfDb, 0),
        },
      };
    }
  );

  const activeTab: StudioTab =
    typeof parsed.activeTab === 'string' &&
    (VALID_TABS as readonly string[]).includes(parsed.activeTab)
      ? (parsed.activeTab as StudioTab)
      : 'speech';

  return {
    ...(parsed as unknown as KvoxProjectFile),
    schema: PROJECT_SCHEMA,
    activeTab,
    singing: {
      ...(parsed.singing as unknown as KvoxProjectFile['singing']),
      tracks: validatedTracks as unknown as KvoxProjectFile['singing']['tracks'],
    },
    customVoicePrints: validatedVoicePrints,
    japaneseLexicon: validatedLexicon,
    plan: isRecord(parsed.plan) ? (parsed.plan as unknown as KvoxProjectFile['plan']) : null,
  };
}
