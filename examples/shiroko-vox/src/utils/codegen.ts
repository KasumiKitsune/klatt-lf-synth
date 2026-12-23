import type { PhoneticsPrinciples, SynthesisPlan, VocalScore } from 'klatt-lf-synth';
import { INITIAL_IPA, INITIAL_SPEECH, type StudioStore } from '../store/useStudioStore';
import type {
  ChoirTrack,
  CodeExportTarget,
  JapaneseLexiconRow,
  VoicePrintAssignment,
} from '../types/studio';
import { DEFAULT_ADT, DEFAULT_ENSEMBLE, DEFAULT_PRINCIPLES } from './constants';
import { vocalScoreToDsl } from './dsl';

export interface CodeGenOptions {
  onlyChanged: boolean;
  includeLexicon: boolean;
  includeVoicePrint: boolean;
  /** 声道实验室计划中将每个控制点单行压缩并舍入浮点尾噪（默认 true） */
  compactPlan?: boolean;
}

function roundClean(value: number, factor = 10000): number {
  if (!Number.isFinite(value)) return value;
  const rounded = Math.round(value * factor) / factor;
  return Object.is(rounded, -0) ? 0 : rounded;
}

function cleanJsonValue(val: unknown): unknown {
  if (typeof val === 'number') return roundClean(val);
  if (Array.isArray(val)) return val.map(cleanJsonValue);
  if (val && typeof val === 'object') {
    const out: Record<string, unknown> = {};
    for (const [k, v] of Object.entries(val as Record<string, unknown>)) {
      if (v !== undefined) out[k] = cleanJsonValue(v);
    }
    return out;
  }
  return val;
}

/** 将 SynthesisPlan 格式化为紧凑可读 JSON：每个 knot / closure / consonant 占 1 行，去除浮点尾噪 */
export function formatSynthesisPlanJson(plan: SynthesisPlan, compact = true): string {
  if (!compact) return JSON.stringify(plan, null, 2);
  const entries = Object.entries(plan as unknown as Record<string, unknown>).filter(
    ([, v]) => v !== undefined
  );
  const lines: string[] = ['{'];
  entries.forEach(([key, rawVal], idx) => {
    const comma = idx < entries.length - 1 ? ',' : '';
    const k = JSON.stringify(key);
    if ((key === 'knots' || key === 'stopClosures' || key === 'consonants') && Array.isArray(rawVal)) {
      if (rawVal.length === 0) {
        lines.push(`  ${k}: []${comma}`);
      } else {
        lines.push(`  ${k}: [`);
        rawVal.forEach((item, itemIdx) => {
          const ic = itemIdx < rawVal.length - 1 ? ',' : '';
          lines.push(`    ${JSON.stringify(cleanJsonValue(item))}${ic}`);
        });
        lines.push(`  ]${comma}`);
      }
    } else if (key === 'landmarks' && Array.isArray(rawVal)) {
      if (rawVal.length === 0) {
        lines.push(`  ${k}: []${comma}`);
      } else {
        const nums = rawVal.map((n) => (typeof n === 'number' ? String(roundClean(n)) : JSON.stringify(n)));
        lines.push(`  ${k}: [${nums.join(', ')}]${comma}`);
      }
    } else {
      lines.push(`  ${k}: ${JSON.stringify(cleanJsonValue(rawVal))}${comma}`);
    }
  });
  lines.push('}');
  return lines.join('\n');
}

export interface CodeHighlightToken {
  text: string;
  className: string;
}

type CodeGenState = Pick<
  StudioStore,
  | 'projectName'
  | 'activeTab'
  | 'sampleRate'
  | 'oversample'
  | 'principles'
  | 'speech'
  | 'ipa'
  | 'singing'
  | 'customVoicePrints'
  | 'japaneseLexicon'
  | 'planLab'
>;

const SIGN_NOTE_ZH =
  '注意：tension（>0 发紧/强混，<0 松弛）与 rd_bias（<0 发紧/强混，>0 气声/松弛）符号方向相反';

const SIGN_NOTE_TS_ZH =
  '注意：tension（>0 发紧/强混，<0 松弛）与 rdBias（<0 发紧/强混，>0 气声/松弛）符号方向相反';

const PRINCIPLE_SNAKE: Record<keyof PhoneticsPrinciples, string> = {
  openPhaseBreath: 'open_phase_breath',
  fastLandmarks: 'fast_landmarks',
  piriformNotch: 'piriform_notch',
  unvoicedPostMix: 'unvoiced_post_mix',
  eddyFlutter: 'eddy_flutter',
  allPassPhase: 'all_pass_phase',
  studioVoicePrint: 'studio_voice_print',
};

function numDiff(a: number, b: number): boolean {
  return Math.abs(a - b) > 1e-6;
}

function getSafeFileSlug(name: string, fallback: string): string {
  const cleaned = name
    .trim()
    .toLowerCase()
    .replace(/[^\p{L}\p{N}_-]+/gu, '_')
    .replace(/^_+|_+$/g, '');
  return cleaned || fallback;
}

function getValidLexiconRows(rows: JapaneseLexiconRow[]): JapaneseLexiconRow[] {
  return rows.filter((r) => r.surface.trim() && r.kana.trim());
}

function isCustomVoicePrint(assignment: VoicePrintAssignment): boolean {
  return assignment !== 'studio' && assignment !== 'none' && !assignment.startsWith('studio:');
}

function getAudibleTracks(tracks: ChoirTrack[], activeTrackId: string): ChoirTrack[] {
  const hasSolo = tracks.some((t) => t.solo);
  const audible = hasSolo ? tracks.filter((t) => t.solo) : tracks.filter((t) => !t.mute);
  if (audible.length > 0) return audible;
  const active = tracks.find((t) => t.id === activeTrackId) ?? tracks[0];
  return active ? [active] : [];
}

function scoreHasTension(score: VocalScore): boolean {
  if (score.automation?.tension?.points?.some((p) => numDiff(p.value, 0))) return true;
  return score.notes.some((n) => typeof n.tension === 'number' && numDiff(n.tension, 0));
}

function scoreHasRdBias(score: VocalScore): boolean {
  return typeof score.rdBias === 'number' && numDiff(score.rdBias, 0);
}

function getChangedPrinciples(
  principles: PhoneticsPrinciples,
  onlyChanged: boolean
): Partial<PhoneticsPrinciples> | null {
  const keys = Object.keys(DEFAULT_PRINCIPLES) as Array<keyof PhoneticsPrinciples>;
  const out: Partial<PhoneticsPrinciples> = {};
  let count = 0;
  for (const key of keys) {
    if (!onlyChanged || principles[key] !== DEFAULT_PRINCIPLES[key]) {
      out[key] = principles[key];
      count++;
    }
  }
  return count > 0 ? out : null;
}

function pyStr(value: string): string {
  return JSON.stringify(value);
}

function pyTripleStr(value: string): string {
  const escaped = value.replace(/\\/g, '\\\\').replace(/"""/g, '\\"\\"\\"');
  return `"""\n${escaped}\n"""`;
}

function pyLiteral(value: unknown, indent = 0): string {
  if (value === null || value === undefined) return 'None';
  if (typeof value === 'boolean') return value ? 'True' : 'False';
  if (typeof value === 'number') return Number.isFinite(value) ? String(value) : '0';
  if (typeof value === 'string') return pyStr(value);
  const pad = ' '.repeat(indent);
  const inner = ' '.repeat(indent + 4);
  if (Array.isArray(value)) {
    if (value.length === 0) return '[]';
    const primitiveOnly = value.every(
      (v) => v === null || typeof v === 'number' || typeof v === 'boolean' || typeof v === 'string'
    );
    if (primitiveOnly && value.length <= 6) {
      return `[${value.map((v) => pyLiteral(v)).join(', ')}]`;
    }
    return `[\n${value.map((v) => `${inner}${pyLiteral(v, indent + 4)},`).join('\n')}\n${pad}]`;
  }
  if (typeof value === 'object') {
    const entries = Object.entries(value as Record<string, unknown>).filter(
      ([, v]) => v !== undefined
    );
    if (entries.length === 0) return '{}';
    const compact =
      entries.length <= 3 &&
      entries.every(
        ([, v]) => v === null || typeof v === 'number' || typeof v === 'boolean' || typeof v === 'string'
      );
    if (compact) {
      return `{${entries.map(([k, v]) => `${pyStr(k)}: ${pyLiteral(v)}`).join(', ')}}`;
    }
    return `{\n${entries
      .map(([k, v]) => `${inner}${pyStr(k)}: ${pyLiteral(v, indent + 4)},`)
      .join('\n')}\n${pad}}`;
  }
  return 'None';
}

function tsTemplateStr(value: string): string {
  const escaped = value.replace(/\\/g, '\\\\').replace(/`/g, '\\`').replace(/\$\{/g, '\\${');
  return `\`\n${escaped}\n\``;
}

function tsKey(key: string): string {
  return /^[A-Za-z_$][A-Za-z0-9_$]*$/.test(key) ? key : JSON.stringify(key);
}

function tsLiteral(value: unknown, indent = 0): string {
  if (value === null) return 'null';
  if (value === undefined) return 'undefined';
  if (typeof value === 'boolean' || typeof value === 'number') return String(value);
  if (typeof value === 'string') return JSON.stringify(value);
  const pad = ' '.repeat(indent);
  const inner = ' '.repeat(indent + 2);
  if (Array.isArray(value)) {
    if (value.length === 0) return '[]';
    const simple = value.every(
      (v) => v === null || typeof v === 'number' || typeof v === 'boolean' || typeof v === 'string'
    );
    if (simple && value.length <= 6) {
      return `[${value.map((v) => tsLiteral(v)).join(', ')}]`;
    }
    return `[\n${value.map((v) => `${inner}${tsLiteral(v, indent + 2)},`).join('\n')}\n${pad}]`;
  }
  if (typeof value === 'object') {
    const entries = Object.entries(value as Record<string, unknown>).filter(
      ([, v]) => v !== undefined
    );
    if (entries.length === 0) return '{}';
    const compact =
      entries.length <= 3 &&
      entries.every(
        ([, v]) => v === null || typeof v === 'number' || typeof v === 'boolean' || typeof v === 'string'
      );
    if (compact) {
      return `{ ${entries.map(([k, v]) => `${tsKey(k)}: ${tsLiteral(v)}`).join(', ')} }`;
    }
    return `{\n${entries
      .map(([k, v]) => `${inner}${tsKey(k)}: ${tsLiteral(v, indent + 2)},`)
      .join('\n')}\n${pad}}`;
  }
  return 'undefined';
}

function activeSpeechInput(state: CodeGenState): string | Record<string, string> {
  const { speech } = state;
  if (!speech.useStructured) return speech.text;
  const obj: Record<string, string> = {};
  for (const field of ['text', 'pinyin', 'kana', 'romaji', 'ipa', 'xsampa', 'arpabet'] as const) {
    const trimmed = speech.structured[field].trim();
    if (trimmed) obj[field] = trimmed;
  }
  return Object.keys(obj).length > 0 ? obj : speech.text;
}

function resolvePythonSpeechInput(state: CodeGenState): {
  text: string;
  langOverride?: string;
  formatOverride?: string;
  note?: string;
} {
  const { speech } = state;
  if (!speech.useStructured) {
    return { text: speech.text };
  }
  const fields = ['text', 'pinyin', 'kana', 'romaji', 'ipa', 'xsampa', 'arpabet'] as const;
  for (const field of fields) {
    const trimmed = speech.structured[field].trim();
    if (!trimmed) continue;
    if (field === 'text') {
      return { text: trimmed, note: '结构化输入已展平为 Python 字符串（text）' };
    }
    if (field === 'pinyin') {
      return { text: trimmed, langOverride: 'zh', note: '结构化输入已展平为 Python 字符串（pinyin -> lang="zh"）' };
    }
    if (field === 'kana' || field === 'romaji') {
      return { text: trimmed, langOverride: 'ja', note: `结构化输入已展平为 Python 字符串（${field} -> lang="ja"）` };
    }
    if (field === 'arpabet') {
      return { text: trimmed, langOverride: 'en', note: '结构化输入已展平为 Python 字符串（arpabet -> lang="en"）' };
    }
    if (field === 'xsampa') {
      return {
        text: trimmed,
        langOverride: 'ipa',
        formatOverride: 'xsampa',
        note: '结构化输入已展平为 Python 字符串（xsampa -> lang="ipa", format="xsampa"）',
      };
    }
    return {
      text: trimmed,
      langOverride: 'ipa',
      formatOverride: 'ipa',
      note: '结构化输入已展平为 Python 字符串（ipa -> lang="ipa", format="ipa"）',
    };
  }
  return { text: speech.text };
}

function collectActiveVoicePrintAssignments(state: CodeGenState): VoicePrintAssignment[] {
  if (state.activeTab === 'speech' || state.activeTab === 'voiceprint') {
    return [state.speech.voicePrintId];
  }
  if (state.activeTab === 'ipa') {
    return [state.ipa.voicePrintId];
  }
  if (state.activeTab === 'plan') {
    return [state.planLab.voicePrintId];
  }
  return getAudibleTracks(state.singing.tracks, state.singing.activeTrackId).map(
    (t) => t.voicePrintId
  );
}

function generatePythonCode(state: CodeGenState, opts: CodeGenOptions): string {
  const { onlyChanged } = opts;
  const lines: string[] = [
    `# Generated by Shiroko Vox — ${state.projectName}`,
    'from pathlib import Path',
  ];

  if (state.activeTab === 'plan' && state.planLab.plan) {
    lines.push('import json');
  }
  lines.push('import klatt_lf_synth as klatt');
  lines.push('');

  const validLex = opts.includeLexicon ? getValidLexiconRows(state.japaneseLexicon) : [];
  if (validLex.length > 0) {
    lines.push('# 注册自定义日语读音与音高核词典');
    lines.push('klatt.register_japanese_lexicon({');
    for (const row of validLex) {
      const entry =
        row.accent !== null && Number.isFinite(row.accent)
          ? `{"kana": ${pyStr(row.kana.trim())}, "accent": ${Math.trunc(row.accent)}}`
          : `{"kana": ${pyStr(row.kana.trim())}}`;
      lines.push(`    ${pyStr(row.surface.trim())}: ${entry},`);
    }
    lines.push('})');
    lines.push('');
  }

  const vpAssignments = collectActiveVoicePrintAssignments(state);
  const customVpVarById = new Map<string, string>();
  if (opts.includeVoicePrint) {
    let vpIdx = 0;
    for (const id of vpAssignments) {
      if (!isCustomVoicePrint(id) || customVpVarById.has(id)) continue;
      const rec = state.customVoicePrints.find((r) => r.id === id);
      const varName = vpIdx === 0 ? 'custom_vp' : `custom_vp_${vpIdx + 1}`;
      vpIdx++;
      customVpVarById.set(id, varName);
      const p = rec?.extractParams;
      lines.push(`# 请将下方路径替换为参考人声 WAV 文件（对应声纹：${rec?.label ?? id}）`);
      lines.push(
        `ref_pcm_${vpIdx}, ref_sr_${vpIdx} = klatt.decode_wav(Path("reference_${vpIdx}.wav").read_bytes())`
      );
      lines.push(`${varName} = klatt.extract_voice_print(`);
      lines.push(`    ref_pcm_${vpIdx},`);
      lines.push(`    ref_sr_${vpIdx},`);
      lines.push(`    id=${pyStr(rec?.data.id ?? id)},`);
      if (p) {
        lines.push(`    target_sample_rate=${p.targetSampleRate},`);
        lines.push(`    f0_min_hz=${p.f0MinHz},`);
        lines.push(`    f0_max_hz=${p.f0MaxHz},`);
        lines.push(`    residual_mix=${p.residualMix},`);
        lines.push(`    cavity_mix=${p.cavityMix},`);
        lines.push(`    flutter_cents=${p.flutterCents},`);
        lines.push(`    air_shelf_db=${p.airShelfDb},`);
      }
      lines.push(')');
      lines.push('');
    }
  }

  const pyVoicePrintExpr = (assignment: VoicePrintAssignment): string | null => {
    if (assignment === 'studio') return null;
    if (assignment === 'none') return 'False';
    if (assignment.startsWith('studio:')) {
      return `klatt.get_studio_voice_print(${pyStr(assignment.slice(7))})`;
    }
    const varName = customVpVarById.get(assignment);
    return varName ?? null;
  };

  const principlesDiff = getChangedPrinciples(state.principles, onlyChanged);
  const pyPrinciplesLiteral = principlesDiff
    ? pyLiteral(
        Object.fromEntries(
          Object.entries(principlesDiff).map(([k, v]) => [
            PRINCIPLE_SNAKE[k as keyof PhoneticsPrinciples],
            v,
          ])
        ),
        4
      )
    : null;

  const slug = getSafeFileSlug(state.projectName, state.activeTab);

  if (state.activeTab === 'speech' || state.activeTab === 'voiceprint') {
    const s = state.speech;
    const pyInput = resolvePythonSpeechInput(state);
    const effectiveLang = pyInput.langOverride ?? s.lang;
    const effectiveFormat = pyInput.formatOverride ?? s.format;
    const args: Array<{ line: string; comment?: string }> = [];
    const addArg = (key: string, val: unknown, changed: boolean, comment?: string) => {
      if (!onlyChanged || changed) {
        args.push({ line: `    ${key}=${pyLiteral(val, 4)},`, comment });
      }
    };

    addArg('lang', effectiveLang, effectiveLang !== INITIAL_SPEECH.lang || Boolean(pyInput.langOverride));
    addArg('voice', s.voice, !onlyChanged || true);
    if (s.f0 !== null) addArg('f0', s.f0, true);
    addArg('f0_scale', s.f0Scale, numDiff(s.f0Scale, INITIAL_SPEECH.f0Scale));
    addArg('f0_span', s.f0Span, numDiff(s.f0Span, INITIAL_SPEECH.f0Span));
    addArg(
      'rd_bias',
      s.rdBias,
      numDiff(s.rdBias, INITIAL_SPEECH.rdBias),
      SIGN_NOTE_ZH
    );
    addArg('vt_scale', s.vtScale, numDiff(s.vtScale, INITIAL_SPEECH.vtScale));
    addArg('speed', s.speed, numDiff(s.speed, INITIAL_SPEECH.speed));
    addArg('vot_bias_ms', s.votBiasMs, numDiff(s.votBiasMs, INITIAL_SPEECH.votBiasMs));
    addArg('nasal_bias', s.nasalBias, numDiff(s.nasalBias, INITIAL_SPEECH.nasalBias));

    const formantChanged =
      numDiff(s.f1Scale, 1) || numDiff(s.f2Scale, 1) || numDiff(s.f3Scale, 1);
    if (!onlyChanged || formantChanged) {
      addArg(
        'vowel_formant_shift',
        { f1_scale: s.f1Scale, f2_scale: s.f2Scale, f3_scale: s.f3Scale },
        true
      );
    }

    addArg('tone_sandhi', s.toneSandhi, s.toneSandhi !== INITIAL_SPEECH.toneSandhi);
    addArg(
      'lexical_neutral_tone',
      s.lexicalNeutralTone,
      s.lexicalNeutralTone !== INITIAL_SPEECH.lexicalNeutralTone
    );
    addArg('devoicing', s.devoicing, s.devoicing !== INITIAL_SPEECH.devoicing);
    addArg('declination', s.declination, s.declination !== INITIAL_SPEECH.declination);
    addArg('tone_range_st', s.toneRangeSt, numDiff(s.toneRangeSt, INITIAL_SPEECH.toneRangeSt));
    addArg(
      'format',
      effectiveFormat,
      effectiveFormat !== INITIAL_SPEECH.format || Boolean(pyInput.formatOverride)
    );
    addArg(
      'tone_diacritic_mode',
      s.toneDiacriticMode,
      s.toneDiacriticMode !== INITIAL_SPEECH.toneDiacriticMode
    );
    addArg(
      'tone_number_mode',
      s.toneNumberMode,
      s.toneNumberMode !== INITIAL_SPEECH.toneNumberMode
    );
    addArg(
      'concave_circumflex_mode',
      s.concaveCircumflexMode,
      s.concaveCircumflexMode !== INITIAL_SPEECH.concaveCircumflexMode
    );
    addArg('sandhi_mode', s.sandhiMode, s.sandhiMode !== INITIAL_SPEECH.sandhiMode);
    if (s.noiseFloorDb !== null) addArg('noise_floor_db', s.noiseFloorDb, true);
    addArg('seed', s.seed, s.seed !== INITIAL_SPEECH.seed);
    addArg('sample_rate', state.sampleRate, true);
    addArg('oversample', state.oversample, state.oversample !== 4);

    if (pyPrinciplesLiteral) {
      args.push({ line: `    principles=${pyPrinciplesLiteral},` });
    }
    const vpExpr = pyVoicePrintExpr(s.voicePrintId);
    if (vpExpr) {
      args.push({ line: `    voice_print=${vpExpr},` });
    }

    if (pyInput.note) {
      lines.push(`# ${pyInput.note}`);
    }
    lines.push('res = klatt.synthesize(');
    lines.push(`    ${pyStr(pyInput.text)},`);
    for (const a of args) {
      lines.push(a.comment ? `${a.line}  # ${a.comment}` : a.line);
    }
    lines.push(')');
    lines.push(
      `wav = klatt.encode_wav(res.pcm, sample_rate=${state.sampleRate}, bit_depth=16, dither=True)`
    );
    lines.push(`Path(${pyStr(`${slug}.wav`)}).write_bytes(wav)`);
    return lines.join('\n');
  }

  if (state.activeTab === 'ipa') {
    const p = state.ipa;
    const args: Array<{ line: string; comment?: string }> = [];
    const addArg = (key: string, val: unknown, changed: boolean, comment?: string) => {
      if (!onlyChanged || changed) {
        args.push({ line: `    ${key}=${pyLiteral(val, 4)},`, comment });
      }
    };

    addArg('format', p.format, p.format !== INITIAL_IPA.format);
    addArg('voice', p.voice, true);
    if (p.f0 !== null) addArg('f0', p.f0, true);
    addArg('vt_scale', p.vtScale, numDiff(p.vtScale, INITIAL_IPA.vtScale));
    addArg('speed', p.speed, numDiff(p.speed, INITIAL_IPA.speed));
    addArg('rd_bias', p.rdBias, numDiff(p.rdBias, INITIAL_IPA.rdBias), SIGN_NOTE_ZH);
    addArg(
      'tone_diacritic_mode',
      p.toneDiacriticMode,
      p.toneDiacriticMode !== INITIAL_IPA.toneDiacriticMode
    );
    addArg(
      'tone_number_mode',
      p.toneNumberMode,
      p.toneNumberMode !== INITIAL_IPA.toneNumberMode
    );
    addArg(
      'concave_circumflex_mode',
      p.concaveCircumflexMode,
      p.concaveCircumflexMode !== INITIAL_IPA.concaveCircumflexMode
    );
    addArg('tone_range_st', p.toneRangeSt, numDiff(p.toneRangeSt, INITIAL_IPA.toneRangeSt));
    addArg('declination', p.declination, p.declination !== INITIAL_IPA.declination);
    addArg('sandhi_mode', p.sandhiMode, p.sandhiMode !== INITIAL_IPA.sandhiMode);

    const formantChanged =
      numDiff(p.f1Scale, 1) || numDiff(p.f2Scale, 1) || numDiff(p.f3Scale, 1);
    if (!onlyChanged || formantChanged) {
      addArg(
        'vowel_formant_shift',
        { f1_scale: p.f1Scale, f2_scale: p.f2Scale, f3_scale: p.f3Scale },
        true
      );
    }
    if (p.noiseFloorDb !== null) addArg('noise_floor_db', p.noiseFloorDb, true);
    addArg('seed', p.seed, p.seed !== INITIAL_IPA.seed);
    addArg('sample_rate', state.sampleRate, true);
    addArg('oversample', state.oversample, state.oversample !== 4);
    if (pyPrinciplesLiteral) args.push({ line: `    principles=${pyPrinciplesLiteral},` });
    const vpExpr = pyVoicePrintExpr(p.voicePrintId);
    if (vpExpr) args.push({ line: `    voice_print=${vpExpr},` });

    lines.push('res = klatt.synthesize_ipa(');
    lines.push(`    ${pyStr(p.input)},`);
    for (const a of args) {
      lines.push(a.comment ? `${a.line}  # ${a.comment}` : a.line);
    }
    lines.push(')');
    lines.push(
      `wav = klatt.encode_wav(res.pcm, sample_rate=${state.sampleRate}, bit_depth=16, dither=True)`
    );
    lines.push(`Path(${pyStr(`${slug}_ipa.wav`)}).write_bytes(wav)`);
    return lines.join('\n');
  }

  if (state.activeTab === 'singing') {
    const audible = getAudibleTracks(state.singing.tracks, state.singing.activeTrackId);
    const anySignSensitive = audible.some(
      (t) => scoreHasTension(t.score) || scoreHasRdBias(t.score)
    );
    if (anySignSensitive) {
      lines.push(`# ${SIGN_NOTE_ZH}`);
    }

    const emitScoreBlock = (varName: string, track: ChoirTrack) => {
      const dsl = vocalScoreToDsl(track.score, { key: track.key });
      lines.push(`${varName} = klatt.parse_singing_dsl(${pyTripleStr(dsl)})`);
      if (track.score.automation && Object.keys(track.score.automation).length > 0) {
        lines.push(`${varName}["automation"] = ${pyLiteral(track.score.automation)}`);
      }
      if (track.score.humanize && Object.keys(track.score.humanize).length > 0) {
        lines.push(`${varName}["humanize"] = ${pyLiteral(track.score.humanize)}`);
      }
      if (track.score.pitchOverride) {
        lines.push(`${varName}["pitchOverride"] = ${pyLiteral(track.score.pitchOverride)}`);
      }
      if (typeof track.score.transposeSemitones === 'number' && track.score.transposeSemitones !== 0) {
        lines.push(`${varName}["transposeSemitones"] = ${track.score.transposeSemitones}`);
      }
      if (typeof track.score.vtScale === 'number' && numDiff(track.score.vtScale, 1)) {
        lines.push(`${varName}["vtScale"] = ${track.score.vtScale}`);
      }
      if (typeof track.score.rdBias === 'number' && numDiff(track.score.rdBias, 0)) {
        lines.push(`${varName}["rdBias"] = ${track.score.rdBias}  # ${SIGN_NOTE_ZH}`);
      }
      lines.push('');
    };

    if (audible.length === 1) {
      const track = audible[0];
      emitScoreBlock('score', track);
      const baseArgs: string[] = [
        `    voice=${pyStr(track.voice)},`,
        `    style=${pyStr(track.style)},`,
        `    sample_rate=${state.sampleRate},`,
      ];
      if (!onlyChanged || state.oversample !== 4) {
        baseArgs.push(`    oversample=${state.oversample},`);
      }
      if (!onlyChanged || track.clearNoiseFloor) {
        baseArgs.push(`    clear_noise_floor=${track.clearNoiseFloor ? 'True' : 'False'},`);
      }
      if (typeof track.score.leadSilenceSec === 'number' && Number.isFinite(track.score.leadSilenceSec)) {
        baseArgs.push(`    lead_silence_sec=${track.score.leadSilenceSec},`);
      }
      if (typeof track.score.rdBias === 'number' && (!onlyChanged || numDiff(track.score.rdBias, 0))) {
        baseArgs.push(`    rd_bias=${track.score.rdBias},  # ${SIGN_NOTE_ZH}`);
      }
      if (pyPrinciplesLiteral) baseArgs.push(`    principles=${pyPrinciplesLiteral},`);
      const vpExpr = pyVoicePrintExpr(track.voicePrintId);
      if (vpExpr) baseArgs.push(`    voice_print=${vpExpr},`);

      if (state.singing.adtEnabled) {
        const adt = state.singing.adt;
        const adtArgs: string[] = [];
        if (!onlyChanged || adt.copies !== DEFAULT_ADT.copies) {
          adtArgs.push(`    copies=${adt.copies},`);
        }
        if (!onlyChanged || numDiff(adt.spreadPan, DEFAULT_ADT.spreadPan)) {
          adtArgs.push(`    spread_pan=${adt.spreadPan},`);
        }
        if (!onlyChanged || numDiff(adt.maxDelayMs, DEFAULT_ADT.maxDelayMs)) {
          adtArgs.push(`    max_delay_ms=${adt.maxDelayMs},`);
        }
        if (!onlyChanged || numDiff(adt.detuneCents, DEFAULT_ADT.detuneCents)) {
          adtArgs.push(`    detune_cents=${adt.detuneCents},`);
        }
        if (!onlyChanged || numDiff(adt.formantSpread, DEFAULT_ADT.formantSpread)) {
          adtArgs.push(`    formant_spread=${adt.formantSpread},`);
        }
        if (!onlyChanged || adt.includeCenterLead !== DEFAULT_ADT.includeCenterLead) {
          adtArgs.push(`    include_center_lead=${adt.includeCenterLead ? 'True' : 'False'},`);
        }
        if (!onlyChanged || numDiff(adt.doubleGainDb, DEFAULT_ADT.doubleGainDb)) {
          adtArgs.push(`    double_gain_db=${adt.doubleGainDb},`);
        }

        lines.push('res = klatt.sing_auto_double_track(');
        lines.push('    score,');
        lines.push(...baseArgs);
        lines.push(...adtArgs);
        lines.push(')');
        lines.push(
          `wav = klatt.encode_wav_stereo(res.pcm_left, res.pcm_right, sample_rate=${state.sampleRate}, dither=True)`
        );
        lines.push(`Path(${pyStr(`${slug}_adt.wav`)}).write_bytes(wav)`);
      } else {
        lines.push('res = klatt.sing(');
        lines.push('    score,');
        lines.push(...baseArgs);
        lines.push(')');
        lines.push(
          `wav = klatt.encode_wav(res.pcm, sample_rate=${state.sampleRate}, bit_depth=16, dither=True)`
        );
        lines.push(`Path(${pyStr(`${slug}.wav`)}).write_bytes(wav)`);
      }
      return lines.join('\n');
    }

    audible.forEach((track, idx) => {
      lines.push(`# 声部 ${idx + 1}：${track.name}`);
      emitScoreBlock(`score_${idx + 1}`, track);
    });

    lines.push('parts = [');
    audible.forEach((track, idx) => {
      lines.push('    {');
      lines.push(`        "score": score_${idx + 1},`);
      lines.push(`        "voice": ${pyStr(track.voice)},`);
      lines.push(`        "style": ${pyStr(track.style)},`);
      lines.push(`        "gainDb": ${track.gainDb},`);
      lines.push(`        "pan": ${track.pan},`);
      if (!onlyChanged || track.timingJitterMs !== 0) {
        lines.push(`        "timingJitterMs": ${track.timingJitterMs},`);
      }
      if (!onlyChanged || track.pitchDetuneCents !== 0) {
        lines.push(`        "pitchDetuneCents": ${track.pitchDetuneCents},`);
      }
      if (!onlyChanged || track.vtScaleJitter !== 0) {
        lines.push(`        "vtScaleJitter": ${track.vtScaleJitter},`);
      }
      if (!onlyChanged || track.seedOffset !== 0) {
        lines.push(`        "seedOffset": ${track.seedOffset},`);
      }
      const partOptEntries: string[] = [];
      if (!onlyChanged || track.clearNoiseFloor) {
        partOptEntries.push(`"clearNoiseFloor": ${track.clearNoiseFloor ? 'True' : 'False'}`);
      }
      if (!onlyChanged || state.oversample !== 4) {
        partOptEntries.push(`"oversample": ${state.oversample}`);
      }
      if (principlesDiff) {
        partOptEntries.push(`"principles": ${pyLiteral(principlesDiff)}`);
      }
      const vpExpr = pyVoicePrintExpr(track.voicePrintId);
      if (vpExpr) {
        partOptEntries.push(`"voicePrint": ${vpExpr}`);
      }
      if (partOptEntries.length > 0) {
        lines.push(`        "options": {${partOptEntries.join(', ')}},`);
      }
      lines.push('    },');
    });
    lines.push(']');
    lines.push('');

    const ens = state.singing.ensemble;
    lines.push('res = klatt.sing_ensemble(');
    lines.push('    parts,');
    lines.push(`    sample_rate=${state.sampleRate},`);
    if (!onlyChanged || ens.includeStems !== DEFAULT_ENSEMBLE.includeStems) {
      lines.push(`    include_stems=${ens.includeStems ? 'True' : 'False'},`);
    }
    if (!onlyChanged || numDiff(ens.normalizePeak, DEFAULT_ENSEMBLE.normalizePeak)) {
      lines.push(`    normalize_peak=${ens.normalizePeak},`);
    }
    if (!onlyChanged || ens.baseSeed !== DEFAULT_ENSEMBLE.baseSeed) {
      lines.push(`    base_seed=${ens.baseSeed},`);
    }
    lines.push(')');
    lines.push(
      `wav = klatt.encode_wav_stereo(res.pcm_left, res.pcm_right, sample_rate=${state.sampleRate}, dither=True)`
    );
    lines.push(`Path(${pyStr(`${slug}_ensemble.wav`)}).write_bytes(wav)`);
    return lines.join('\n');
  }

  // Plan Lab
  if (state.planLab.plan) {
    const planJson = formatSynthesisPlanJson(state.planLab.plan, opts.compactPlan !== false);
    lines.push(`plan = json.loads(${pyTripleStr(planJson)})`);
  } else {
    lines.push('# 尚未载入参数计划；先运行一次 synthesize 获取 plan');
    lines.push('plan = klatt.synthesize("你好，Shiroko Vox。").plan');
  }
  lines.push('res = klatt.synthesize_from_plan(');
  lines.push('    plan,');
  lines.push(`    sample_rate=${state.sampleRate},`);
  if (!onlyChanged || state.oversample !== 4) {
    lines.push(`    oversample=${state.oversample},`);
  }
  if (pyPrinciplesLiteral) lines.push(`    principles=${pyPrinciplesLiteral},`);
  const vpExpr = pyVoicePrintExpr(state.planLab.voicePrintId);
  if (vpExpr) lines.push(`    voice_print=${vpExpr},`);
  lines.push(')');
  lines.push(
    `wav = klatt.encode_wav(res.pcm, sample_rate=${state.sampleRate}, bit_depth=16, dither=True)`
  );
  lines.push(`Path(${pyStr(`${slug}_plan.wav`)}).write_bytes(wav)`);
  return lines.join('\n');
}

function generateTypeScriptCode(
  state: CodeGenState,
  opts: CodeGenOptions,
  browserWasm: boolean
): string {
  const { onlyChanged } = opts;
  const imports = new Set<string>();
  const body: string[] = [];

  const validLex = opts.includeLexicon ? getValidLexiconRows(state.japaneseLexicon) : [];
  if (validLex.length > 0) {
    imports.add('registerJapaneseLexicon');
    body.push('// 注册自定义日语读音与音高核词典');
    const lexObj: Record<string, { kana: string; accent?: number }> = {};
    for (const row of validLex) {
      lexObj[row.surface.trim()] =
        row.accent !== null && Number.isFinite(row.accent)
          ? { kana: row.kana.trim(), accent: Math.trunc(row.accent) }
          : { kana: row.kana.trim() };
    }
    body.push(`registerJapaneseLexicon(${tsLiteral(lexObj, 0)});`);
    body.push('');
  }

  let needsReadFile = false;
  const vpAssignments = collectActiveVoicePrintAssignments(state);
  const customVpVarById = new Map<string, string>();
  if (opts.includeVoicePrint) {
    let vpIdx = 0;
    for (const id of vpAssignments) {
      if (!isCustomVoicePrint(id) || customVpVarById.has(id)) continue;
      const rec = state.customVoicePrints.find((r) => r.id === id);
      const varName = vpIdx === 0 ? 'customVp' : `customVp${vpIdx + 1}`;
      vpIdx++;
      customVpVarById.set(id, varName);
      imports.add('decodeWav');
      imports.add('extractVoicePrint');
      body.push(`// 请替换为参考人声 WAV（对应声纹：${rec?.label ?? id}）`);
      if (browserWasm) {
        body.push(
          `const refBytes${vpIdx} = new Uint8Array(await (await fetch('/reference_${vpIdx}.wav')).arrayBuffer());`
        );
      } else {
        needsReadFile = true;
        body.push(`const refBytes${vpIdx} = new Uint8Array(readFileSync('reference_${vpIdx}.wav'));`);
      }
      body.push(`const refAudio${vpIdx} = decodeWav(refBytes${vpIdx});`);
      const vpOpts = rec
        ? { id: rec.data.id, ...rec.extractParams }
        : { id };
      body.push(
        `const ${varName} = extractVoicePrint(refAudio${vpIdx}.pcm, refAudio${vpIdx}.sampleRate, ${tsLiteral(vpOpts, 0)});`
      );
      body.push('');
    }
  }

  const tsVoicePrintExpr = (assignment: VoicePrintAssignment): string | null => {
    if (assignment === 'studio') return null;
    if (assignment === 'none') return 'false';
    if (assignment.startsWith('studio:')) {
      imports.add('getStudioVoicePrint');
      return `getStudioVoicePrint(${JSON.stringify(assignment.slice(7))})`;
    }
    return customVpVarById.get(assignment) ?? null;
  };

  const principlesDiff = getChangedPrinciples(state.principles, onlyChanged);
  const slug = getSafeFileSlug(state.projectName, state.activeTab);
  let isStereoOutput = false;
  let outFile = `${slug}.wav`;

  const pushOptObj = (
    targetLines: string[],
    entries: Array<{ key: string; expr: string; comment?: string }>,
    indent = 2
  ) => {
    const pad = ' '.repeat(indent);
    for (const e of entries) {
      targetLines.push(e.comment ? `${pad}${e.key}: ${e.expr}, // ${e.comment}` : `${pad}${e.key}: ${e.expr},`);
    }
  };

  if (state.activeTab === 'speech' || state.activeTab === 'voiceprint') {
    imports.add('synthesize');
    const s = state.speech;
    const entries: Array<{ key: string; expr: string; comment?: string }> = [];
    const add = (key: string, val: unknown, changed: boolean, comment?: string) => {
      if (!onlyChanged || changed) entries.push({ key, expr: tsLiteral(val, 2), comment });
    };
    add('lang', s.lang, s.lang !== INITIAL_SPEECH.lang);
    add('voice', s.voice, true);
    if (s.f0 !== null) add('f0', s.f0, true);
    add('f0Scale', s.f0Scale, numDiff(s.f0Scale, INITIAL_SPEECH.f0Scale));
    add('f0Span', s.f0Span, numDiff(s.f0Span, INITIAL_SPEECH.f0Span));
    add('rdBias', s.rdBias, numDiff(s.rdBias, INITIAL_SPEECH.rdBias), SIGN_NOTE_TS_ZH);
    add('vtScale', s.vtScale, numDiff(s.vtScale, INITIAL_SPEECH.vtScale));
    add('speed', s.speed, numDiff(s.speed, INITIAL_SPEECH.speed));
    add('votBiasMs', s.votBiasMs, numDiff(s.votBiasMs, INITIAL_SPEECH.votBiasMs));
    add('nasalBias', s.nasalBias, numDiff(s.nasalBias, INITIAL_SPEECH.nasalBias));
    const formantChanged =
      numDiff(s.f1Scale, 1) || numDiff(s.f2Scale, 1) || numDiff(s.f3Scale, 1);
    if (!onlyChanged || formantChanged) {
      add(
        'vowelFormantShift',
        { f1Scale: s.f1Scale, f2Scale: s.f2Scale, f3Scale: s.f3Scale },
        true
      );
    }
    add('toneSandhi', s.toneSandhi, s.toneSandhi !== INITIAL_SPEECH.toneSandhi);
    add(
      'lexicalNeutralTone',
      s.lexicalNeutralTone,
      s.lexicalNeutralTone !== INITIAL_SPEECH.lexicalNeutralTone
    );
    add('devoicing', s.devoicing, s.devoicing !== INITIAL_SPEECH.devoicing);
    add('declination', s.declination, s.declination !== INITIAL_SPEECH.declination);
    add('toneRangeSt', s.toneRangeSt, numDiff(s.toneRangeSt, INITIAL_SPEECH.toneRangeSt));
    add('format', s.format, s.format !== INITIAL_SPEECH.format);
    add(
      'toneDiacriticMode',
      s.toneDiacriticMode,
      s.toneDiacriticMode !== INITIAL_SPEECH.toneDiacriticMode
    );
    add('toneNumberMode', s.toneNumberMode, s.toneNumberMode !== INITIAL_SPEECH.toneNumberMode);
    add(
      'concaveCircumflexMode',
      s.concaveCircumflexMode,
      s.concaveCircumflexMode !== INITIAL_SPEECH.concaveCircumflexMode
    );
    add('sandhiMode', s.sandhiMode, s.sandhiMode !== INITIAL_SPEECH.sandhiMode);
    if (s.noiseFloorDb !== null) add('noiseFloorDb', s.noiseFloorDb, true);
    add('seed', s.seed, s.seed !== INITIAL_SPEECH.seed);
    add('sampleRate', state.sampleRate, true);
    add('oversample', state.oversample, state.oversample !== 4);
    if (principlesDiff) add('principles', principlesDiff, true);
    const vpExpr = tsVoicePrintExpr(s.voicePrintId);
    if (vpExpr) entries.push({ key: 'voicePrint', expr: vpExpr });

    body.push(`const res = synthesize(${tsLiteral(activeSpeechInput(state), 0)}, {`);
    pushOptObj(body, entries, 2);
    body.push('});');
  } else if (state.activeTab === 'ipa') {
    imports.add('synthesizeIpa');
    const p = state.ipa;
    const entries: Array<{ key: string; expr: string; comment?: string }> = [];
    const add = (key: string, val: unknown, changed: boolean, comment?: string) => {
      if (!onlyChanged || changed) entries.push({ key, expr: tsLiteral(val, 2), comment });
    };
    add('format', p.format, p.format !== INITIAL_IPA.format);
    add('voice', p.voice, true);
    if (p.f0 !== null) add('f0', p.f0, true);
    add('vtScale', p.vtScale, numDiff(p.vtScale, INITIAL_IPA.vtScale));
    add('speed', p.speed, numDiff(p.speed, INITIAL_IPA.speed));
    add('rdBias', p.rdBias, numDiff(p.rdBias, INITIAL_IPA.rdBias), SIGN_NOTE_TS_ZH);
    add(
      'toneDiacriticMode',
      p.toneDiacriticMode,
      p.toneDiacriticMode !== INITIAL_IPA.toneDiacriticMode
    );
    add('toneNumberMode', p.toneNumberMode, p.toneNumberMode !== INITIAL_IPA.toneNumberMode);
    add(
      'concaveCircumflexMode',
      p.concaveCircumflexMode,
      p.concaveCircumflexMode !== INITIAL_IPA.concaveCircumflexMode
    );
    add('toneRangeSt', p.toneRangeSt, numDiff(p.toneRangeSt, INITIAL_IPA.toneRangeSt));
    add('declination', p.declination, p.declination !== INITIAL_IPA.declination);
    add('sandhiMode', p.sandhiMode, p.sandhiMode !== INITIAL_IPA.sandhiMode);
    const formantChanged =
      numDiff(p.f1Scale, 1) || numDiff(p.f2Scale, 1) || numDiff(p.f3Scale, 1);
    if (!onlyChanged || formantChanged) {
      add('formantShift', { f1Scale: p.f1Scale, f2Scale: p.f2Scale, f3Scale: p.f3Scale }, true);
    }
    if (p.noiseFloorDb !== null) add('noiseFloorDb', p.noiseFloorDb, true);
    add('seed', p.seed, p.seed !== INITIAL_IPA.seed);
    add('sampleRate', state.sampleRate, true);
    add('oversample', state.oversample, state.oversample !== 4);
    if (principlesDiff) add('principles', principlesDiff, true);
    const vpExpr = tsVoicePrintExpr(p.voicePrintId);
    if (vpExpr) entries.push({ key: 'voicePrint', expr: vpExpr });

    outFile = `${slug}_ipa.wav`;
    body.push(`const res = synthesizeIpa(${JSON.stringify(p.input)}, {`);
    pushOptObj(body, entries, 2);
    body.push('});');
  } else if (state.activeTab === 'singing') {
    imports.add('parseSingingDsl');
    const audible = getAudibleTracks(state.singing.tracks, state.singing.activeTrackId);
    if (audible.some((t) => scoreHasTension(t.score) || scoreHasRdBias(t.score))) {
      body.push(`// ${SIGN_NOTE_TS_ZH}`);
    }

    const emitScore = (varName: string, track: ChoirTrack) => {
      const dsl = vocalScoreToDsl(track.score, { key: track.key });
      body.push(`const ${varName} = parseSingingDsl(${tsTemplateStr(dsl)});`);
      if (track.score.automation && Object.keys(track.score.automation).length > 0) {
        body.push(`${varName}.automation = ${tsLiteral(track.score.automation, 0)};`);
      }
      if (track.score.humanize && Object.keys(track.score.humanize).length > 0) {
        body.push(`${varName}.humanize = ${tsLiteral(track.score.humanize, 0)};`);
      }
      if (track.score.pitchOverride) {
        body.push(`${varName}.pitchOverride = ${tsLiteral(track.score.pitchOverride, 0)};`);
      }
      if (typeof track.score.transposeSemitones === 'number' && track.score.transposeSemitones !== 0) {
        body.push(`${varName}.transposeSemitones = ${track.score.transposeSemitones};`);
      }
      if (typeof track.score.vtScale === 'number' && numDiff(track.score.vtScale, 1)) {
        body.push(`${varName}.vtScale = ${track.score.vtScale};`);
      }
      if (typeof track.score.rdBias === 'number' && numDiff(track.score.rdBias, 0)) {
        body.push(`${varName}.rdBias = ${track.score.rdBias}; // ${SIGN_NOTE_TS_ZH}`);
      }
      body.push('');
    };

    if (audible.length === 1) {
      const track = audible[0];
      emitScore('score', track);
      const baseEntries: Array<{ key: string; expr: string; comment?: string }> = [
        { key: 'voice', expr: JSON.stringify(track.voice) },
        { key: 'style', expr: JSON.stringify(track.style) },
        { key: 'sampleRate', expr: String(state.sampleRate) },
      ];
      if (!onlyChanged || state.oversample !== 4) {
        baseEntries.push({ key: 'oversample', expr: String(state.oversample) });
      }
      if (!onlyChanged || track.clearNoiseFloor) {
        baseEntries.push({ key: 'clearNoiseFloor', expr: String(track.clearNoiseFloor) });
      }
      if (typeof track.score.leadSilenceSec === 'number' && Number.isFinite(track.score.leadSilenceSec)) {
        baseEntries.push({ key: 'leadSilenceSec', expr: String(track.score.leadSilenceSec) });
      }
      if (typeof track.score.rdBias === 'number' && (!onlyChanged || numDiff(track.score.rdBias, 0))) {
        baseEntries.push({
          key: 'rdBias',
          expr: String(track.score.rdBias),
          comment: SIGN_NOTE_TS_ZH,
        });
      }
      if (principlesDiff) {
        baseEntries.push({ key: 'principles', expr: tsLiteral(principlesDiff, 2) });
      }
      const vpExpr = tsVoicePrintExpr(track.voicePrintId);
      if (vpExpr) baseEntries.push({ key: 'voicePrint', expr: vpExpr });

      if (state.singing.adtEnabled) {
        imports.add('singAutoDoubleTrack');
        isStereoOutput = true;
        outFile = `${slug}_adt.wav`;
        const adt = state.singing.adt;
        const adtObj: Record<string, unknown> = {};
        for (const key of Object.keys(DEFAULT_ADT) as Array<keyof typeof DEFAULT_ADT>) {
          const val = adt[key];
          const def = DEFAULT_ADT[key];
          const changed =
            typeof val === 'number' && typeof def === 'number' ? numDiff(val, def) : val !== def;
          if (!onlyChanged || changed) adtObj[key] = val;
        }
        body.push('const res = singAutoDoubleTrack(');
        body.push('  score,');
        body.push('  {');
        pushOptObj(body, baseEntries, 4);
        body.push('  },');
        body.push(`  ${tsLiteral(adtObj, 2)}`);
        body.push(');');
      } else {
        imports.add('sing');
        body.push('const res = sing(score, {');
        pushOptObj(body, baseEntries, 2);
        body.push('});');
      }
    } else {
      imports.add('singEnsemble');
      isStereoOutput = true;
      outFile = `${slug}_ensemble.wav`;
      audible.forEach((track, idx) => {
        body.push(`// 声部 ${idx + 1}：${track.name}`);
        emitScore(`score${idx + 1}`, track);
      });

      const ens = state.singing.ensemble;
      const ensObj: Record<string, unknown> = { sampleRate: state.sampleRate };
      if (!onlyChanged || ens.includeStems !== DEFAULT_ENSEMBLE.includeStems) {
        ensObj.includeStems = ens.includeStems;
      }
      if (!onlyChanged || numDiff(ens.normalizePeak, DEFAULT_ENSEMBLE.normalizePeak)) {
        ensObj.normalizePeak = ens.normalizePeak;
      }
      if (!onlyChanged || ens.baseSeed !== DEFAULT_ENSEMBLE.baseSeed) {
        ensObj.baseSeed = ens.baseSeed;
      }

      body.push('const res = singEnsemble(');
      body.push('  [');
      audible.forEach((track, idx) => {
        const partEntries: Array<{ key: string; expr: string }> = [
          { key: 'score', expr: `score${idx + 1}` },
          { key: 'voice', expr: JSON.stringify(track.voice) },
          { key: 'style', expr: JSON.stringify(track.style) },
          { key: 'gainDb', expr: String(track.gainDb) },
          { key: 'pan', expr: String(track.pan) },
        ];
        if (!onlyChanged || track.timingJitterMs !== 0) {
          partEntries.push({ key: 'timingJitterMs', expr: String(track.timingJitterMs) });
        }
        if (!onlyChanged || track.pitchDetuneCents !== 0) {
          partEntries.push({ key: 'pitchDetuneCents', expr: String(track.pitchDetuneCents) });
        }
        if (!onlyChanged || track.vtScaleJitter !== 0) {
          partEntries.push({ key: 'vtScaleJitter', expr: String(track.vtScaleJitter) });
        }
        if (!onlyChanged || track.seedOffset !== 0) {
          partEntries.push({ key: 'seedOffset', expr: String(track.seedOffset) });
        }
        const optParts: string[] = [];
        if (!onlyChanged || track.clearNoiseFloor) {
          optParts.push(`clearNoiseFloor: ${track.clearNoiseFloor}`);
        }
        if (!onlyChanged || state.oversample !== 4) {
          optParts.push(`oversample: ${state.oversample}`);
        }
        if (principlesDiff) {
          optParts.push(`principles: ${tsLiteral(principlesDiff, 6)}`);
        }
        const vpExpr = tsVoicePrintExpr(track.voicePrintId);
        if (vpExpr) optParts.push(`voicePrint: ${vpExpr}`);
        if (optParts.length > 0) {
          partEntries.push({ key: 'options', expr: `{ ${optParts.join(', ')} }` });
        }
        body.push('    {');
        pushOptObj(body, partEntries, 6);
        body.push('    },');
      });
      body.push('  ],');
      body.push(`  ${tsLiteral(ensObj, 2)}`);
      body.push(');');
    }
  } else {
    imports.add('synthesizeFromPlan');
    outFile = `${slug}_plan.wav`;
    if (state.planLab.plan) {
      const planJson = formatSynthesisPlanJson(state.planLab.plan, opts.compactPlan !== false);
      body.push(`const plan = ${planJson};`);
    } else {
      imports.add('synthesize');
      body.push('// 尚未载入参数计划；先运行一次 synthesize 获取 plan');
      body.push(`const { plan } = synthesize(${JSON.stringify('你好，Shiroko Vox。')});`);
    }
    const entries: Array<{ key: string; expr: string }> = [
      { key: 'sampleRate', expr: String(state.sampleRate) },
    ];
    if (!onlyChanged || state.oversample !== 4) {
      entries.push({ key: 'oversample', expr: String(state.oversample) });
    }
    if (principlesDiff) {
      entries.push({ key: 'principles', expr: tsLiteral(principlesDiff, 2) });
    }
    const vpExpr = tsVoicePrintExpr(state.planLab.voicePrintId);
    if (vpExpr) entries.push({ key: 'voicePrint', expr: vpExpr });
    body.push('const res = synthesizeFromPlan(plan, {');
    pushOptObj(body, entries, 2);
    body.push('});');
  }

  body.push('');
  if (browserWasm) {
    if (isStereoOutput) {
      body.push('const ctx = new AudioContext();');
      body.push("if (ctx.state === 'suspended') await ctx.resume();");
      body.push('const buf = ctx.createBuffer(2, res.pcmLeft.length, res.sampleRate);');
      body.push('buf.getChannelData(0).set(res.pcmLeft);');
      body.push('buf.getChannelData(1).set(res.pcmRight);');
      body.push('const src = ctx.createBufferSource();');
      body.push('src.buffer = buf;');
      body.push('src.connect(ctx.destination);');
      body.push('src.start();');
    } else {
      imports.add('playPcm');
      body.push('await playPcm(res.pcm, res.sampleRate);');
    }
  } else if (isStereoOutput) {
    imports.add('encodeWavStereo');
    body.push(
      `const wav = encodeWavStereo(res.pcmLeft, res.pcmRight, ${state.sampleRate}, true);`
    );
    body.push(`writeFileSync(${JSON.stringify(outFile)}, wav);`);
  } else {
    imports.add('encodeWav');
    body.push(
      `const wav = encodeWav(res.pcm, { sampleRate: ${state.sampleRate}, bitDepth: 16, dither: true });`
    );
    body.push(`writeFileSync(${JSON.stringify(outFile)}, wav);`);
  }

  const header: string[] = [`// Generated by Shiroko Vox — ${state.projectName}`];
  const sortedImports = Array.from(imports).sort();
  if (browserWasm) {
    const pkg = imports.has('playPcm') ? 'klatt-lf-synth/browser-wasm' : 'klatt-lf-synth/wasm';
    header.push(`import init, { ${sortedImports.join(', ')} } from '${pkg}';`);
    header.push(`import wasmUrl from 'klatt-lf-synth/klatt_lf_synth.wasm?url';`);
    header.push('');
    header.push('await init(wasmUrl);');
  } else {
    const fsNames = needsReadFile ? 'readFileSync, writeFileSync' : 'writeFileSync';
    header.push(`import { ${fsNames} } from 'node:fs';`);
    header.push(`import { ${sortedImports.join(', ')} } from 'klatt-lf-synth';`);
  }
  header.push('');

  return [...header, ...body].join('\n');
}

function generateJsonPayload(state: CodeGenState, compactPlan = true): string {
  if (state.activeTab === 'speech' || state.activeTab === 'voiceprint') {
    const s = state.speech;
    return JSON.stringify(
      {
        input: activeSpeechInput(state),
        options: {
          lang: s.lang,
          voice: s.voice,
          f0: s.f0,
          f0Scale: s.f0Scale,
          f0Span: s.f0Span,
          rdBias: s.rdBias,
          vtScale: s.vtScale,
          speed: s.speed,
          votBiasMs: s.votBiasMs,
          nasalBias: s.nasalBias,
          vowelFormantShift: { f1Scale: s.f1Scale, f2Scale: s.f2Scale, f3Scale: s.f3Scale },
          toneSandhi: s.toneSandhi,
          lexicalNeutralTone: s.lexicalNeutralTone,
          devoicing: s.devoicing,
          declination: s.declination,
          toneRangeSt: s.toneRangeSt,
          format: s.format,
          toneDiacriticMode: s.toneDiacriticMode,
          toneNumberMode: s.toneNumberMode,
          concaveCircumflexMode: s.concaveCircumflexMode,
          sandhiMode: s.sandhiMode,
          noiseFloorDb: s.noiseFloorDb,
          seed: s.seed,
          sampleRate: state.sampleRate,
          oversample: state.oversample,
          principles: state.principles,
        },
      },
      null,
      2
    );
  }

  if (state.activeTab === 'ipa') {
    const p = state.ipa;
    return JSON.stringify(
      {
        input: p.input,
        options: {
          format: p.format,
          voice: p.voice,
          f0: p.f0,
          vtScale: p.vtScale,
          speed: p.speed,
          rdBias: p.rdBias,
          toneDiacriticMode: p.toneDiacriticMode,
          toneNumberMode: p.toneNumberMode,
          concaveCircumflexMode: p.concaveCircumflexMode,
          toneRangeSt: p.toneRangeSt,
          declination: p.declination,
          sandhiMode: p.sandhiMode,
          formantShift: { f1Scale: p.f1Scale, f2Scale: p.f2Scale, f3Scale: p.f3Scale },
          noiseFloorDb: p.noiseFloorDb,
          seed: p.seed,
          sampleRate: state.sampleRate,
          oversample: state.oversample,
          principles: state.principles,
        },
      },
      null,
      2
    );
  }

  if (state.activeTab === 'plan') {
    return state.planLab.plan
      ? formatSynthesisPlanJson(state.planLab.plan, compactPlan)
      : JSON.stringify({ notice: '尚未载入 SynthesisPlan，请先合成语音或歌声后送入计划实验室。' }, null, 2);
  }

  const audible = getAudibleTracks(state.singing.tracks, state.singing.activeTrackId);
  if (audible.length === 1) {
    if (state.singing.adtEnabled) {
      return JSON.stringify(
        {
          score: audible[0].score,
          adt: state.singing.adt,
          sampleRate: state.sampleRate,
          oversample: state.oversample,
        },
        null,
        2
      );
    }
    return JSON.stringify(audible[0].score, null, 2);
  }

  return JSON.stringify(
    {
      parts: audible.map((t) => ({
        name: t.name,
        voice: t.voice,
        style: t.style,
        gainDb: t.gainDb,
        pan: t.pan,
        timingJitterMs: t.timingJitterMs,
        pitchDetuneCents: t.pitchDetuneCents,
        vtScaleJitter: t.vtScaleJitter,
        seedOffset: t.seedOffset,
        clearNoiseFloor: t.clearNoiseFloor,
        score: t.score,
      })),
      ensemble: { ...state.singing.ensemble, sampleRate: state.sampleRate },
    },
    null,
    2
  );
}

function generateDslOutput(state: CodeGenState): string {
  const tracks = state.singing.tracks;
  if (tracks.length <= 1) {
    const track = tracks[0];
    if (!track) return '';
    return vocalScoreToDsl(track.score, { key: track.key });
  }
  return tracks
    .map((track, idx) => {
      const status = track.mute ? ' [MUTE]' : track.solo ? ' [SOLO]' : '';
      const header = `# === 声部 ${idx + 1}: ${track.name}${status} (${track.voice} / ${track.style}, pan=${track.pan}, gain=${track.gainDb} dB) ===`;
      return `${header}\n${vocalScoreToDsl(track.score, { key: track.key })}`;
    })
    .join('\n\n');
}

export function generateCode(
  target: CodeExportTarget,
  state: CodeGenState,
  opts: CodeGenOptions
): string {
  switch (target) {
    case 'python':
      return generatePythonCode(state, opts);
    case 'ts-esm':
      return generateTypeScriptCode(state, opts, false);
    case 'browser-wasm':
      return generateTypeScriptCode(state, opts, true);
    case 'json':
      return generateJsonPayload(state, opts.compactPlan !== false);
    case 'dsl':
      return generateDslOutput(state);
  }
}

const PY_KEYWORDS = new Set([
  'from',
  'import',
  'as',
  'def',
  'return',
  'if',
  'else',
  'elif',
  'for',
  'in',
  'with',
  'while',
  'try',
  'except',
  'True',
  'False',
  'None',
  'and',
  'or',
  'not',
]);

const TS_KEYWORDS = new Set([
  'import',
  'export',
  'from',
  'as',
  'const',
  'let',
  'var',
  'function',
  'return',
  'async',
  'await',
  'new',
  'if',
  'else',
  'for',
  'of',
  'in',
  'true',
  'false',
  'null',
  'undefined',
  'type',
  'interface',
]);

const DSL_ORNAMENTS = new Set([
  'shakuri',
  'scoop',
  'kobushi',
  'falloff',
  'doit',
  'portamento',
  'legato',
  'staccato',
  'sigh',
  'br',
]);

function pushToken(line: CodeHighlightToken[], text: string, className: string): void {
  if (!text) return;
  const last = line[line.length - 1];
  if (last && last.className === className) {
    last.text += text;
  } else {
    line.push({ text, className });
  }
}

function scanQuoted(line: string, start: number, quote: string): number {
  let i = start + 1;
  while (i < line.length) {
    if (line[i] === '\\') {
      i += 2;
      continue;
    }
    if (line[i] === quote) return i + 1;
    i++;
  }
  return line.length;
}

function tokenizeDslLine(line: string): CodeHighlightToken[] {
  const tokens: CodeHighlightToken[] = [];
  const trimmed = line.trimStart();
  if (trimmed.startsWith('#') || trimmed.startsWith('//')) {
    pushToken(tokens, line, 'tok-com');
    return tokens;
  }

  let i = 0;
  while (i < line.length) {
    const ch = line[i];

    if (ch === '#') {
      pushToken(tokens, line.slice(i), 'tok-com');
      break;
    }

    if (ch === '@') {
      const m = line.slice(i).match(/^@[a-zA-Z]+/);
      if (m) {
        pushToken(tokens, m[0], 'tok-dir');
        i += m[0].length;
        continue;
      }
    }

    if (ch === '|') {
      pushToken(tokens, '|', 'tok-dir');
      i++;
      continue;
    }

    if (line.startsWith('->', i)) {
      pushToken(tokens, '->', 'tok-dir');
      i += 2;
      continue;
    }

    // Leading grace note, e.g. (F#4)
    if (ch === '(') {
      const m = line.slice(i).match(/^\([^)\s]+\)/);
      if (m) {
        pushToken(tokens, m[0], 'tok-orn');
        i += m[0].length;
        continue;
      }
    }

    // Bracket ornaments & per-note attributes [...]
    if (ch === '[') {
      const close = line.indexOf(']', i + 1);
      const end = close === -1 ? line.length : close + 1;
      const inner = line.slice(i + 1, close === -1 ? line.length : close);
      pushToken(tokens, '[', 'tok-orn');
      const parts = inner.split(',');
      parts.forEach((part, idx) => {
        if (idx > 0) pushToken(tokens, ',', '');
        const eq = part.indexOf('=');
        if (eq !== -1) {
          const k = part.slice(0, eq);
          const v = part.slice(eq + 1);
          pushToken(tokens, k, 'tok-key');
          pushToken(tokens, '=', '');
          const vTrim = v.trim();
          const vClass = /^[+-]?\d+(?:\.\d+)?$/.test(vTrim) ? 'tok-num' : 'tok-str';
          pushToken(tokens, v, vClass);
        } else {
          const cls = DSL_ORNAMENTS.has(part.trim().toLowerCase()) ? 'tok-orn' : 'tok-key';
          pushToken(tokens, part, cls);
        }
      });
      if (close !== -1) pushToken(tokens, ']', 'tok-orn');
      i = end;
      continue;
    }

    // Cent bend offset attached to pitch, e.g. -30c / +25c
    if (ch === '+' || ch === '-') {
      const bend = line.slice(i).match(/^[+-]\d+(?:\.\d+)?c\b/i);
      if (bend) {
        pushToken(tokens, bend[0], 'tok-orn');
        i += bend[0].length;
        continue;
      }
    }

    // Duration slash + number, e.g. /1.5
    if (ch === '/') {
      const dur = line.slice(i).match(/^\/\d+(?:\.\d+)?/);
      if (dur) {
        pushToken(tokens, '/', '');
        pushToken(tokens, dur[0].slice(1), 'tok-num');
        i += dur[0].length;
        continue;
      }
    }

    if (ch === '~' || ch === '^') {
      pushToken(tokens, ch, 'tok-orn');
      i++;
      continue;
    }

    const brMatch = line.slice(i).match(/^br(?=\s|$|\|)/);
    if (brMatch && (i === 0 || /\s/.test(line[i - 1]))) {
      pushToken(tokens, brMatch[0], 'tok-orn');
      i += brMatch[0].length;
      continue;
    }

    const numMatch = line.slice(i).match(/^-?\d+(?:\.\d+)?/);
    if (numMatch && (i === 0 || /[\s>/]/.test(line[i - 1]))) {
      pushToken(tokens, numMatch[0], 'tok-num');
      i += numMatch[0].length;
      continue;
    }

    const wordMatch = line.slice(i).match(/^([A-Ga-g][#♯b♭]?-?\d)/);
    if (wordMatch && (i === 0 || /[\s)|]/.test(line[i - 1]))) {
      pushToken(tokens, wordMatch[0], 'tok-fn');
      i += wordMatch[0].length;
      continue;
    }

    pushToken(tokens, ch, '');
    i++;
  }

  return tokens;
}

function tokenizeJsonLine(line: string): CodeHighlightToken[] {
  const tokens: CodeHighlightToken[] = [];
  let i = 0;
  while (i < line.length) {
    const ch = line[i];
    if (ch === '"') {
      const end = scanQuoted(line, i, '"');
      const rest = line.slice(end).trimStart();
      pushToken(tokens, line.slice(i, end), rest.startsWith(':') ? 'tok-key' : 'tok-str');
      i = end;
      continue;
    }
    const num = line.slice(i).match(/^-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?/);
    if (num) {
      pushToken(tokens, num[0], 'tok-num');
      i += num[0].length;
      continue;
    }
    const kw = line.slice(i).match(/^(?:true|false|null)\b/);
    if (kw) {
      pushToken(tokens, kw[0], 'tok-kw');
      i += kw[0].length;
      continue;
    }
    pushToken(tokens, ch, '');
    i++;
  }
  return tokens;
}

export function highlightCodeTokens(code: string, language: string): CodeHighlightToken[][] {
  const lang = language.toLowerCase();
  const lines = code.split('\n');

  if (lang === 'dsl') {
    return lines.map(tokenizeDslLine);
  }
  if (lang === 'json') {
    return lines.map(tokenizeJsonLine);
  }

  const isPython = lang === 'python' || lang === 'py';
  const keywords = isPython ? PY_KEYWORDS : TS_KEYWORDS;
  let multilineDelim: string | null = null;

  return lines.map((line) => {
    const tokens: CodeHighlightToken[] = [];
    let i = 0;

    while (i < line.length) {
      if (multilineDelim) {
        const closeIdx = line.indexOf(multilineDelim, i);
        if (closeIdx === -1) {
          pushToken(tokens, line.slice(i), 'tok-str');
          break;
        }
        const end = closeIdx + multilineDelim.length;
        pushToken(tokens, line.slice(i, end), 'tok-str');
        multilineDelim = null;
        i = end;
        continue;
      }

      const ch = line[i];

      if (isPython && ch === '#') {
        pushToken(tokens, line.slice(i), 'tok-com');
        break;
      }
      if (!isPython && line.startsWith('//', i)) {
        pushToken(tokens, line.slice(i), 'tok-com');
        break;
      }

      if (isPython && (line.startsWith('"""', i) || line.startsWith("'''", i))) {
        const delim = line.slice(i, i + 3);
        const closeIdx = line.indexOf(delim, i + 3);
        if (closeIdx === -1) {
          pushToken(tokens, line.slice(i), 'tok-str');
          multilineDelim = delim;
          break;
        }
        pushToken(tokens, line.slice(i, closeIdx + 3), 'tok-str');
        i = closeIdx + 3;
        continue;
      }

      if (!isPython && ch === '`') {
        let j = i + 1;
        let closed = false;
        while (j < line.length) {
          if (line[j] === '\\') {
            j += 2;
            continue;
          }
          if (line[j] === '`') {
            j++;
            closed = true;
            break;
          }
          j++;
        }
        pushToken(tokens, line.slice(i, j), 'tok-str');
        if (!closed) multilineDelim = '`';
        i = j;
        continue;
      }

      if (ch === '"' || ch === "'") {
        const end = scanQuoted(line, i, ch);
        const rest = line.slice(end).trimStart();
        pushToken(tokens, line.slice(i, end), rest.startsWith(':') ? 'tok-key' : 'tok-str');
        i = end;
        continue;
      }

      const num = line.slice(i).match(/^-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?/);
      if (num && (i === 0 || !/[A-Za-z0-9_$]/.test(line[i - 1]))) {
        pushToken(tokens, num[0], 'tok-num');
        i += num[0].length;
        continue;
      }

      const ident = line.slice(i).match(/^[A-Za-z_$][A-Za-z0-9_$]*/);
      if (ident) {
        const word = ident[0];
        const end = i + word.length;
        const after = line.slice(end);
        const afterTrim = after.trimStart();
        let cls = '';
        if (keywords.has(word)) {
          cls = 'tok-kw';
        } else if (afterTrim.startsWith('(')) {
          cls = 'tok-fn';
        } else if (
          (isPython && /^=[^=]/.test(afterTrim)) ||
          (!isPython && after.startsWith(':'))
        ) {
          cls = 'tok-key';
        }
        pushToken(tokens, word, cls);
        i = end;
        continue;
      }

      pushToken(tokens, ch, '');
      i++;
    }

    return tokens;
  });
}
