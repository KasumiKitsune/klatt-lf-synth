import type {
  EnsembleOptions,
  PhoneticsVoice,
  SingOptions,
  SingingGroundTruth,
  SingingNote,
  SingingPresetItem,
  SynthesisCurves,
  SynthesisPlan,
  VocalScore,
  VowelFormantShift,
} from 'klatt-lf-synth';
import { sanitizeConcaveMode, sanitizeSandhiMode, useStudioStore, type StudioStore } from '../store/useStudioStore';
import type { AudioBufferSnapshot, ChoirTrack, StudioTab, VoicePrintAssignment } from '../types/studio';
import { DEFAULT_SPEECH_TEXT, ENSEMBLE_TEMPLATES } from '../utils/constants';
import { extractKeyFromDsl } from '../utils/dsl';
import { audioPlayer } from './audioPlayer';
import { klattClient } from './klattClient';

let synthSeq = 0;
let templateLoadSeq = 0;
const parseSeqByTrack = new Map<string, number>();
const compileSeqByTrack = new Map<string, number>();

const TAB_STATUS_LABEL: Record<StudioTab, string> = {
  speech: '正在合成多语种语音…',
  ipa: '正在合成国际音标语音…',
  singing: '正在合成歌唱音频…',
  plan: '正在从参数计划合成…',
  voiceprint: '正在试听选中声纹…',
};

function stripUndefined(obj: Record<string, unknown>): Record<string, unknown> {
  const out: Record<string, unknown> = {};
  for (const [key, value] of Object.entries(obj)) {
    if (value !== undefined) {
      out[key] = value;
    }
  }
  return out;
}

function buildFormantShift(
  f1Scale: number,
  f2Scale: number,
  f3Scale: number
): VowelFormantShift | undefined {
  if (
    Math.abs(f1Scale - 1) <= 1e-4 &&
    Math.abs(f2Scale - 1) <= 1e-4 &&
    Math.abs(f3Scale - 1) <= 1e-4
  ) {
    return undefined;
  }
  return { f1Scale, f2Scale, f3Scale };
}

function mixStereoToMono(left: Float32Array, right: Float32Array): Float32Array {
  const len = Math.max(left.length, right.length);
  const mono = new Float32Array(len);
  for (let i = 0; i < len; i++) {
    const l = i < left.length ? left[i] : 0;
    const r = i < right.length ? right[i] : 0;
    mono[i] = 0.5 * (l + r);
  }
  return mono;
}

function truncateTitle(text: string, fallback: string, maxLen = 28): string {
  const cleaned = text.replace(/\s+/g, ' ').trim();
  if (!cleaned) return fallback;
  return cleaned.length > maxLen ? `${cleaned.slice(0, maxLen)}…` : cleaned;
}

function describeVoicePrint(state: StudioStore, assignment: string): string {
  if (assignment === 'studio') return '棚录默认';
  if (assignment === 'none') return '关闭声纹';
  if (assignment.startsWith('studio:')) return `内置 ${assignment.slice(7)}`;
  const custom = state.customVoicePrints.find((r) => r.id === assignment);
  return custom ? custom.label : assignment;
}

function buildTrackSingOptions(track: ChoirTrack, state: StudioStore): SingOptions {
  return stripUndefined({
    voice: track.voice,
    style: track.style,
    sampleRate: state.sampleRate,
    oversample: state.oversample,
    principles: { ...state.principles },
    clearNoiseFloor: track.clearNoiseFloor,
    voicePrint: state.resolveVoicePrintArg(track.voicePrintId),
  }) as SingOptions;
}

function setTrackCompiledGtSilently(
  updates: Map<string, SingingGroundTruth>,
  expectedParseSeqs?: Map<string, number>
): void {
  if (updates.size === 0) return;
  const fresh = new Map<string, SingingGroundTruth>();
  for (const [trackId, gt] of updates) {
    if (expectedParseSeqs) {
      const expected = expectedParseSeqs.get(trackId);
      if (expected !== undefined && (parseSeqByTrack.get(trackId) ?? 0) !== expected) {
        continue;
      }
    }
    fresh.set(trackId, gt);
  }
  if (fresh.size === 0) return;
  useStudioStore.setState((s) => ({
    singing: {
      ...s.singing,
      tracks: s.singing.tracks.map((track) => {
        const gt = fresh.get(track.id);
        return gt ? { ...track, compiledGt: gt } : track;
      }),
    },
  }));
}

function reconcileSingleNote(prev: SingingNote, next: SingingNote): SingingNote {
  const merged: SingingNote = { ...next };
  if (merged.consonantVelocity === undefined && prev.consonantVelocity !== undefined) {
    merged.consonantVelocity = prev.consonantVelocity;
  }
  if (merged.vibrato === undefined && prev.vibrato !== undefined) {
    merged.vibrato =
      typeof prev.vibrato === 'object' && prev.vibrato !== null ? { ...prev.vibrato } : prev.vibrato;
  }
  if (merged.ornament === undefined && prev.ornament !== undefined) {
    merged.ornament = prev.ornament;
  }
  if (
    merged.durationSec === undefined &&
    prev.durationSec !== undefined &&
    merged.beats === prev.beats
  ) {
    merged.durationSec = prev.durationSec;
  }
  if (merged.ornaments && prev.ornaments && prev.ornaments.length > 0) {
    const prevByKind = new Map(prev.ornaments.map((o) => [o.kind, o]));
    merged.ornaments = merged.ornaments.map((orn) => {
      const old = prevByKind.get(orn.kind);
      if (!old || old.kind !== orn.kind) return orn;
      const definedNew = stripUndefined(orn as unknown as Record<string, unknown>);
      return { ...old, ...definedNew } as typeof orn;
    });
  }
  return merged;
}

function notesMatchSignature(a: SingingNote, b: SingingNote): boolean {
  return (a.pitch ?? null) === (b.pitch ?? null) && (a.lyric ?? '') === (b.lyric ?? '') && a.beats === b.beats;
}

function reconcileParsedNotes(prevNotes: SingingNote[], nextNotes: SingingNote[]): SingingNote[] {
  if (prevNotes.length === 0 || nextNotes.length === 0) return nextNotes;
  if (prevNotes.length === nextNotes.length) {
    return nextNotes.map((next, i) => reconcileSingleNote(prevNotes[i], next));
  }
  const out = nextNotes.slice();
  let prefix = 0;
  const minLen = Math.min(prevNotes.length, nextNotes.length);
  while (prefix < minLen && notesMatchSignature(prevNotes[prefix], nextNotes[prefix])) {
    out[prefix] = reconcileSingleNote(prevNotes[prefix], nextNotes[prefix]);
    prefix++;
  }
  let suffix = 0;
  while (
    suffix < minLen - prefix &&
    notesMatchSignature(
      prevNotes[prevNotes.length - 1 - suffix],
      nextNotes[nextNotes.length - 1 - suffix]
    )
  ) {
    const prevIdx = prevNotes.length - 1 - suffix;
    const nextIdx = nextNotes.length - 1 - suffix;
    out[nextIdx] = reconcileSingleNote(prevNotes[prevIdx], nextNotes[nextIdx]);
    suffix++;
  }
  return out;
}

function buildSpeechRequestPayload(
  state: StudioStore,
  cfg?: { voicePrintOverride?: VoicePrintAssignment; audition?: boolean }
): {
  input: string | Record<string, string | undefined>;
  titleSource: string;
  options: Record<string, unknown>;
  effectiveVoicePrintId: VoicePrintAssignment;
} {
  const { speech, sampleRate, oversample, principles } = state;
  const isAudition = Boolean(cfg?.audition);
  let input: string | Record<string, string | undefined>;
  let titleSource = speech.text;
  let effectiveLang = speech.lang;

  if (isAudition) {
    if (speech.useStructured && speech.lang !== 'ipa') {
      const structuredPayload: Record<string, string> = {};
      const fields = ['text', 'pinyin', 'kana', 'romaji', 'ipa', 'xsampa', 'arpabet'] as const;
      for (const field of fields) {
        const val = speech.structured[field].trim();
        if (val) structuredPayload[field] = val;
      }
      const keys = Object.keys(structuredPayload);
      if (keys.length > 0) {
        input = structuredPayload;
        titleSource = structuredPayload[keys[0]];
      } else {
        input = speech.text.trim() || DEFAULT_SPEECH_TEXT;
        titleSource = input;
        effectiveLang = 'auto';
      }
    } else if (!speech.text.trim() || speech.lang === 'ipa') {
      input = DEFAULT_SPEECH_TEXT;
      titleSource = DEFAULT_SPEECH_TEXT;
      effectiveLang = 'auto';
    } else {
      input = speech.text;
      titleSource = speech.text;
    }
  } else if (speech.useStructured) {
    const structuredPayload: Record<string, string> = {};
    const fields = ['text', 'pinyin', 'kana', 'romaji', 'ipa', 'xsampa', 'arpabet'] as const;
    for (const field of fields) {
      const val = speech.structured[field].trim();
      if (val) structuredPayload[field] = val;
    }
    const keys = Object.keys(structuredPayload);
    if (keys.length === 0) {
      throw new Error('请至少填写一项结构化输入字段后再合成。');
    }
    input = structuredPayload;
    titleSource = structuredPayload[keys[0]];
  } else {
    if (!speech.text.trim()) {
      throw new Error('请先输入需要合成的语音文本。');
    }
    input = speech.text;
  }

  const effectiveVoicePrintId = cfg?.voicePrintOverride ?? speech.voicePrintId;
  let effectiveVoice: PhoneticsVoice | undefined = speech.voice;
  if (isAudition) {
    if (effectiveVoicePrintId.startsWith('studio:')) {
      effectiveVoice = effectiveVoicePrintId.slice(7) as PhoneticsVoice;
    } else if (effectiveVoicePrintId !== 'studio' && effectiveVoicePrintId !== 'none') {
      // Custom VoicePrint: omit base voice so klatt-dsp selects the closest voice from f0MedianHz.
      effectiveVoice = undefined;
    }
  }

  const f0Scale =
    isAudition || Math.abs(speech.f0Scale - 1) <= 1e-4 ? undefined : speech.f0Scale;
  const vtScale =
    isAudition || Math.abs(speech.vtScale - 1) <= 1e-4 ? undefined : speech.vtScale;

  const options = stripUndefined({
    lang: effectiveLang,
    voice: effectiveVoice,
    f0: isAudition ? undefined : (speech.f0 ?? undefined),
    f0Scale,
    f0Span: speech.f0Span,
    rdBias: speech.rdBias,
    vtScale,
    speed: speech.speed,
    votBiasMs: speech.votBiasMs,
    nasalBias: speech.nasalBias,
    vowelFormantShift: buildFormantShift(speech.f1Scale, speech.f2Scale, speech.f3Scale),
    toneSandhi: speech.toneSandhi,
    lexicalNeutralTone: speech.lexicalNeutralTone,
    devoicing: speech.devoicing,
    declination: speech.declination,
    toneRangeSt: speech.toneRangeSt,
    format: speech.format,
    toneDiacriticMode: speech.toneDiacriticMode,
    toneNumberMode: speech.toneNumberMode,
    concaveCircumflexMode: sanitizeConcaveMode(speech.concaveCircumflexMode) as unknown as NonNullable<
      Parameters<typeof klattClient.synthesizeSpeech>[1]
    >['concaveCircumflexMode'],
    sandhiMode: sanitizeSandhiMode(speech.sandhiMode),
    noiseFloorDb: speech.noiseFloorDb ?? undefined,
    seed: speech.seed,
    sampleRate,
    oversample,
    principles: { ...principles },
    voicePrint: state.resolveVoicePrintArg(effectiveVoicePrintId),
  });

  return { input, titleSource, options, effectiveVoicePrintId };
}

async function ensureEngineInitialized(): Promise<void> {
  const state = useStudioStore.getState();
  if (state.engineReady) return;
  const catalog = await klattClient.init();
  useStudioStore.getState().setEngineReady(catalog);
}

function findSingingPreset(presetId: string): SingingPresetItem | null {
  const groups = useStudioStore.getState().catalog?.singingPresetGroups ?? [];
  for (const group of groups) {
    const hit = group.items.find((item) => item.id === presetId);
    if (hit) return hit;
  }
  return null;
}

export async function synthesizeTab(
  tab: StudioTab,
  autoPlay = false
): Promise<AudioBufferSnapshot | null> {
  const seq = ++synthSeq;
  const store = useStudioStore.getState();
  store.setSynthesizing(true, TAB_STATUS_LABEL[tab]);

  const startedAt = performance.now();

  try {
    await ensureEngineInitialized();
    if (seq !== synthSeq) return null;

    const state = useStudioStore.getState();
    let snapshot: AudioBufferSnapshot;

    if (tab === 'speech' || tab === 'voiceprint') {
      const { input, titleSource, options, effectiveVoicePrintId } = buildSpeechRequestPayload(
        state,
        { audition: tab === 'voiceprint' }
      );
      const res = await klattClient.synthesizeSpeech(input, options);
      if (seq !== synthSeq) return null;

      if (tab === 'speech') {
        useStudioStore.getState().patchSpeech({
          targetGuide: res.groundTruth?.targetGuide ?? null,
        });
      }

      const baseTitle = truncateTitle(titleSource, '语音合成');
      snapshot = {
        sourceTab: tab,
        title:
          tab === 'voiceprint'
            ? `声纹试听 · ${describeVoicePrint(state, effectiveVoicePrintId)}`
            : baseTitle,
        isStereo: false,
        sampleRate: res.sampleRate,
        duration: res.duration,
        pcmMono: res.pcm,
        curves: res.curves,
        groundTruth: res.groundTruth,
        isSingingGt: false,
        plan: res.plan,
        synthMs: Math.round(performance.now() - startedAt),
      };
    } else if (tab === 'ipa') {
      const { ipa, sampleRate, oversample, principles } = state;
      if (!ipa.input.trim()) {
        throw new Error('请先输入国际音标（IPA）或 X-SAMPA 音段串。');
      }

      const options = stripUndefined({
        format: ipa.format,
        voice: ipa.voice,
        f0: ipa.f0 ?? undefined,
        vtScale: Math.abs(ipa.vtScale - 1) <= 1e-4 ? undefined : ipa.vtScale,
        speed: ipa.speed,
        rdBias: ipa.rdBias,
        toneDiacriticMode: ipa.toneDiacriticMode,
        toneNumberMode: ipa.toneNumberMode,
        concaveCircumflexMode: sanitizeConcaveMode(ipa.concaveCircumflexMode) as unknown as NonNullable<
          Parameters<typeof klattClient.synthesizeIpa>[1]
        >['concaveCircumflexMode'],
        toneRangeSt: ipa.toneRangeSt,
        declination: ipa.declination,
        sandhiMode: sanitizeSandhiMode(ipa.sandhiMode),
        formantShift: buildFormantShift(ipa.f1Scale, ipa.f2Scale, ipa.f3Scale),
        noiseFloorDb: ipa.noiseFloorDb ?? undefined,
        seed: ipa.seed,
        sampleRate,
        oversample,
        principles: { ...principles },
        voicePrint: state.resolveVoicePrintArg(ipa.voicePrintId),
      });

      const res = await klattClient.synthesizeIpa(ipa.input, options);
      if (seq !== synthSeq) return null;

      useStudioStore.getState().patchIpa({
        targetGuide: res.groundTruth?.targetGuide ?? null,
        tokens: res.tokens ?? [],
      });

      snapshot = {
        sourceTab: 'ipa',
        title: truncateTitle(ipa.input, 'IPA 语音'),
        isStereo: false,
        sampleRate: res.sampleRate,
        duration: res.duration,
        pcmMono: res.pcm,
        curves: res.curves,
        groundTruth: res.groundTruth,
        isSingingGt: false,
        plan: res.plan,
        synthMs: Math.round(performance.now() - startedAt),
      };
    } else if (tab === 'singing') {
      const { singing, sampleRate } = state;
      const hasSolo = singing.tracks.some((t) => t.solo);
      const audible = hasSolo
        ? singing.tracks.filter((t) => t.solo)
        : singing.tracks.filter((t) => !t.mute);

      if (audible.length === 0) {
        throw new Error('当前所有声部均处于静音状态，请至少开启一个发声声部。');
      }

      const trackParseSeqs = new Map(audible.map((t) => [t.id, parseSeqByTrack.get(t.id) ?? 0]));

      if (audible.length === 1 && !singing.adtEnabled) {
        const track = audible[0];
        const trackOpts = buildTrackSingOptions(track, state);
        const res = await klattClient.singSolo(track.score, trackOpts);
        if (seq !== synthSeq) return null;

        setTrackCompiledGtSilently(new Map([[track.id, res.groundTruth]]), trackParseSeqs);

        snapshot = {
          sourceTab: 'singing',
          title: track.name || '独唱歌声',
          isStereo: false,
          sampleRate: res.sampleRate,
          duration: res.duration,
          pcmMono: res.pcm,
          curves: res.curves,
          groundTruth: res.groundTruth,
          isSingingGt: true,
          plan: res.plan,
          synthMs: Math.round(performance.now() - startedAt),
          bpm: res.meta?.bpm ?? track.score.bpm,
        };
      } else if (audible.length === 1 && singing.adtEnabled) {
        const track = audible[0];
        const trackOpts = buildTrackSingOptions(track, state);
        useStudioStore.getState().setSynthesizing(true, '正在合成 ADT 立体声双轨…');

        const [stereo, compiled] = await Promise.all([
          klattClient.singAdt(track.score, trackOpts, { ...singing.adt }),
          klattClient.compileSinging(track.score, trackOpts),
        ]);
        if (seq !== synthSeq) return null;

        setTrackCompiledGtSilently(new Map([[track.id, compiled.groundTruth]]), trackParseSeqs);

        snapshot = {
          sourceTab: 'singing',
          title: `${track.name || '主唱'} · ADT`,
          isStereo: true,
          sampleRate: stereo.sampleRate,
          duration: stereo.duration,
          pcmMono: mixStereoToMono(stereo.pcmLeft, stereo.pcmRight),
          pcmLeft: stereo.pcmLeft,
          pcmRight: stereo.pcmRight,
          groundTruth: compiled.groundTruth,
          isSingingGt: true,
          plan: compiled.plan,
          synthMs: Math.round(performance.now() - startedAt),
          bpm: compiled.meta?.bpm ?? track.score.bpm,
        };
      } else {
        useStudioStore.getState().setSynthesizing(true, `正在合成 ${audible.length} 声部合唱…`);
        const parts = audible.map((track) => ({
          score: track.score,
          voice: track.voice,
          style: track.style,
          gainDb: track.gainDb,
          pan: track.pan,
          timingJitterMs: track.timingJitterMs,
          pitchDetuneCents: track.pitchDetuneCents,
          vtScaleJitter: track.vtScaleJitter,
          seedOffset: track.seedOffset,
          options: buildTrackSingOptions(track, state),
        }));
        const ensembleOpts: EnsembleOptions = {
          ...singing.ensemble,
          sampleRate,
        };
        const stereo = await klattClient.singEnsemble(parts, ensembleOpts);
        if (seq !== synthSeq) return null;

        const refIndex = Math.max(
          0,
          audible.findIndex((t) => t.id === singing.activeTrackId)
        );
        const refTrack = audible[refIndex];

        let stems: AudioBufferSnapshot['stems'];
        let refGt: SingingGroundTruth | undefined;
        let refPlan: SynthesisPlan | undefined;
        let refCurves: SynthesisCurves | undefined;
        let refBpm = refTrack.score.bpm;
        const gtUpdates = new Map<string, SingingGroundTruth>();

        if (stereo.stems && stereo.stems.length > 0) {
          stems = stereo.stems.slice(0, audible.length).map((stem, i) => {
            const track = audible[i];
            gtUpdates.set(track.id, stem.groundTruth);
            return {
              trackId: track.id,
              name: track.name,
              pcm: stem.pcm,
              sampleRate: stem.sampleRate,
              groundTruth: stem.groundTruth,
            };
          });
          const refStem = stereo.stems[refIndex] ?? stereo.stems[0];
          if (refStem) {
            refGt = refStem.groundTruth;
            refPlan = refStem.plan;
            refCurves = refStem.curves;
            refBpm = refStem.meta?.bpm ?? refBpm;
          }
        } else {
          const compiled = await klattClient.compileSinging(
            refTrack.score,
            buildTrackSingOptions(refTrack, state)
          );
          if (seq !== synthSeq) return null;
          refGt = compiled.groundTruth;
          refPlan = compiled.plan;
          refBpm = compiled.meta?.bpm ?? refBpm;
          gtUpdates.set(refTrack.id, compiled.groundTruth);
        }

        setTrackCompiledGtSilently(gtUpdates, trackParseSeqs);

        snapshot = {
          sourceTab: 'singing',
          title: `多声部合唱 (${audible.length} 轨)`,
          isStereo: true,
          sampleRate: stereo.sampleRate,
          duration: stereo.duration,
          pcmMono: mixStereoToMono(stereo.pcmLeft, stereo.pcmRight),
          pcmLeft: stereo.pcmLeft,
          pcmRight: stereo.pcmRight,
          curves: refCurves,
          groundTruth: refGt,
          isSingingGt: true,
          plan: refPlan,
          synthMs: Math.round(performance.now() - startedAt),
          bpm: refBpm,
          stems,
        };
      }
    } else {
      const { planLab, sampleRate, oversample, principles } = state;
      if (!planLab.plan) {
        throw new Error('请先从语音或歌唱结果载入一份参数计划（SynthesisPlan）。');
      }

      const res = await klattClient.synthesizeFromPlan(
        planLab.plan,
        stripUndefined({
          sampleRate,
          oversample,
          principles: { ...principles },
          voicePrint: state.resolveVoicePrintArg(planLab.voicePrintId),
        })
      );
      if (seq !== synthSeq) return null;

      snapshot = {
        sourceTab: 'plan',
        title: truncateTitle(planLab.sourceLabel, '参数计划合成'),
        isStereo: false,
        sampleRate: res.sampleRate,
        duration: res.duration,
        pcmMono: res.pcm,
        curves: res.curves,
        isSingingGt: Boolean(planLab.plan.isSinging),
        plan: planLab.plan,
        synthMs: Math.round(performance.now() - startedAt),
      };
    }

    const latest = useStudioStore.getState();
    latest.setAudio(snapshot);
    audioPlayer.load(snapshot);
    audioPlayer.setVolume(latest.masterVolume);
    audioPlayer.setLoop(latest.loopEnabled, null, null);
    latest.setSynthesizing(
      false,
      `就绪 · ${snapshot.duration.toFixed(2)}s（${snapshot.synthMs} ms）`
    );

    if (autoPlay) {
      await audioPlayer.play(0);
    }

    return snapshot;
  } catch (err) {
    if (seq !== synthSeq) return null;
    const message = err instanceof Error ? err.message : String(err);
    const latest = useStudioStore.getState();
    latest.setSynthesizing(false, '合成失败');
    latest.pushToast(`合成失败：${message}`, 'error');
    return null;
  }
}

export function synthesizeActiveTab(autoPlay = false): Promise<AudioBufferSnapshot | null> {
  return synthesizeTab(useStudioStore.getState().activeTab, autoPlay);
}

export async function synthesizeVoicePrintAudition(voicePrintId: string): Promise<void> {
  const seq = ++synthSeq;
  const store = useStudioStore.getState();
  store.setSynthesizing(true, TAB_STATUS_LABEL.voiceprint);
  const startedAt = performance.now();

  try {
    await ensureEngineInitialized();
    if (seq !== synthSeq) return;

    const state = useStudioStore.getState();
    const { input, options } = buildSpeechRequestPayload(state, {
      voicePrintOverride: voicePrintId as VoicePrintAssignment,
      audition: true,
    });
    const res = await klattClient.synthesizeSpeech(input, options);
    if (seq !== synthSeq) return;

    const snapshot: AudioBufferSnapshot = {
      sourceTab: 'voiceprint',
      title: `声纹试听 · ${describeVoicePrint(state, voicePrintId)}`,
      isStereo: false,
      sampleRate: res.sampleRate,
      duration: res.duration,
      pcmMono: res.pcm,
      curves: res.curves,
      groundTruth: res.groundTruth,
      isSingingGt: false,
      plan: res.plan,
      synthMs: Math.round(performance.now() - startedAt),
    };

    const latest = useStudioStore.getState();
    latest.setAudio(snapshot);
    audioPlayer.load(snapshot);
    audioPlayer.setVolume(latest.masterVolume);
    audioPlayer.setLoop(latest.loopEnabled, null, null);
    latest.setSynthesizing(
      false,
      `就绪 · ${snapshot.duration.toFixed(2)}s（${snapshot.synthMs} ms）`
    );

    await audioPlayer.play(0);
  } catch (err) {
    if (seq !== synthSeq) return;
    const message = err instanceof Error ? err.message : String(err);
    const latest = useStudioStore.getState();
    latest.setSynthesizing(false, '合成失败');
    latest.pushToast(`声纹试听失败：${message}`, 'error');
  }
}

export async function loadSingingPreset(presetId: string): Promise<void> {
  const loadSeq = ++templateLoadSeq;
  await ensureEngineInitialized();
  if (loadSeq !== templateLoadSeq) return;
  const preset = findSingingPreset(presetId);
  if (!preset) {
    useStudioStore.getState().pushToast(`未找到曲谱预设：${presetId}`, 'warn');
    return;
  }

  try {
    const score = await klattClient.parseSingingDsl(preset.dsl, preset.bpm, preset.lang);
    if (loadSeq !== templateLoadSeq) return;
    const state = useStudioStore.getState();
    const key = preset.key ?? extractKeyFromDsl(preset.dsl, 'C4');
    let compiledGt: SingingGroundTruth | null = null;
    try {
      const compiled = await klattClient.compileSinging(score, {
        voice: score.voice ?? preset.voice,
        style: score.style ?? preset.style,
        sampleRate: state.sampleRate,
      });
      if (loadSeq !== templateLoadSeq) return;
      compiledGt = compiled.groundTruth;
    } catch (compileErr) {
      console.warn('[Shiroko Vox] compileSinging failed while loading preset:', compileErr);
      compiledGt = null;
    }

    if (loadSeq !== templateLoadSeq) return;

    const leadTrack: ChoirTrack = {
      id: 'track-lead',
      name: preset.title || '主唱 Lead',
      colorIndex: 0,
      voice: score.voice ?? preset.voice,
      style: score.style ?? preset.style,
      gainDb: 0,
      pan: 0,
      timingJitterMs: 0,
      pitchDetuneCents: 0,
      vtScaleJitter: 0,
      seedOffset: 0,
      mute: false,
      solo: false,
      visibleGhost: true,
      voicePrintId: 'studio',
      clearNoiseFloor: true,
      key,
      dsl: preset.dsl,
      score,
      parseError: null,
      compiledGt,
    };

    const latest = useStudioStore.getState();
    latest.setTracks([leadTrack], leadTrack.id, true);
    latest.patchSinging({
      activePresetId: preset.id,
      adtEnabled: false,
      arrangerExpanded: false,
      selectedNoteIndices: [],
    });
    latest.pushToast(`已载入预设曲谱：${preset.title}`, 'success');
  } catch (err) {
    if (loadSeq !== templateLoadSeq) return;
    const message = err instanceof Error ? err.message : String(err);
    useStudioStore.getState().pushToast(`载入预设失败：${message}`, 'error');
  }
}

export async function applyEnsembleTemplate(templateId: string): Promise<void> {
  const loadSeq = ++templateLoadSeq;
  const template = ENSEMBLE_TEMPLATES.find((t) => t.id === templateId);
  if (!template) {
    useStudioStore.getState().pushToast(`未找到编排模板：${templateId}`, 'warn');
    return;
  }

  try {
    await ensureEngineInitialized();
    if (loadSeq !== templateLoadSeq) return;
    const sampleRate = useStudioStore.getState().sampleRate;

    const tracks = await Promise.all(
      template.parts.map(async (part, idx): Promise<ChoirTrack> => {
        const score = await klattClient.parseSingingDsl(part.dsl);
        let compiledGt: SingingGroundTruth | null = null;
        try {
          const compiled = await klattClient.compileSinging(score, {
            voice: part.voice,
            style: part.style,
            sampleRate,
          });
          compiledGt = compiled.groundTruth;
        } catch (compileErr) {
          console.warn('[Shiroko Vox] compileSinging failed while applying ensemble template:', compileErr);
          compiledGt = null;
        }
        return {
          id: `track-${template.id}-${idx + 1}`,
          name: part.name,
          colorIndex: idx,
          voice: part.voice,
          style: part.style,
          gainDb: part.gainDb,
          pan: part.pan,
          timingJitterMs: part.timingJitterMs,
          pitchDetuneCents: part.pitchDetuneCents,
          vtScaleJitter: part.vtScaleJitter,
          seedOffset: part.seedOffset,
          mute: false,
          solo: false,
          visibleGhost: true,
          voicePrintId: 'studio',
          clearNoiseFloor: true,
          key: part.key || extractKeyFromDsl(part.dsl, 'C4'),
          dsl: part.dsl,
          score,
          parseError: null,
          compiledGt,
        };
      })
    );

    if (loadSeq !== templateLoadSeq) return;

    const latest = useStudioStore.getState();
    latest.setTracks(tracks, tracks[0]?.id, true);
    latest.patchSinging({
      adtEnabled: template.adtEnabled,
      arrangerExpanded: tracks.length > 1,
      activePresetId: null,
      selectedNoteIndices: [],
    });
    latest.pushToast(`已套用编排模板：${template.title}`, 'success');
  } catch (err) {
    if (loadSeq !== templateLoadSeq) return;
    const message = err instanceof Error ? err.message : String(err);
    useStudioStore.getState().pushToast(`套用编排模板失败：${message}`, 'error');
  }
}

export async function parseAndUpdateTrackDsl(trackId: string, dsl: string): Promise<void> {
  const store = useStudioStore.getState();
  const existing = store.singing.tracks.find((t) => t.id === trackId);
  if (!existing) return;

  store.updateTrack(trackId, (t) => ({ ...t, dsl }), false);

  const seq = (parseSeqByTrack.get(trackId) ?? 0) + 1;
  parseSeqByTrack.set(trackId, seq);

  try {
    await ensureEngineInitialized();
    const defaultLang = typeof existing.score.lang === 'string' ? existing.score.lang : undefined;
    const parsed = await klattClient.parseSingingDsl(dsl, existing.score.bpm, defaultLang);
    if (parseSeqByTrack.get(trackId) !== seq) return;

    useStudioStore.setState((s) => ({
      singing: {
        ...s.singing,
        tracks: s.singing.tracks.map((track) => {
          if (track.id !== trackId) return track;
          // Retain non-DSL score settings, continuous lanes, and per-note metadata edited in the inspector.
          const mergedScore: VocalScore = {
            ...parsed,
            notes: reconcileParsedNotes(track.score.notes, parsed.notes),
            timeSig: parsed.timeSig ?? track.score.timeSig,
            f1Tracking: parsed.f1Tracking ?? track.score.f1Tracking,
            autoDynamics: parsed.autoDynamics ?? track.score.autoDynamics,
            transposeSemitones: parsed.transposeSemitones ?? track.score.transposeSemitones,
            vtScale: parsed.vtScale ?? track.score.vtScale,
            rdBias: parsed.rdBias ?? track.score.rdBias,
            noiseFloorDb: parsed.noiseFloorDb ?? track.score.noiseFloorDb,
            seed: parsed.seed ?? track.score.seed,
            vibrato: parsed.vibrato ?? track.score.vibrato,
            humanize: parsed.humanize ?? track.score.humanize,
            automation: parsed.automation ?? track.score.automation,
            pitchOverride: parsed.pitchOverride ?? track.score.pitchOverride,
          };
          return {
            ...track,
            score: mergedScore,
            key: extractKeyFromDsl(dsl, track.key),
            voice: parsed.voice ?? track.voice,
            style: parsed.style ?? track.style,
            parseError: null,
          };
        }),
      },
    }));
  } catch (err) {
    if (parseSeqByTrack.get(trackId) !== seq) return;
    const message = err instanceof Error ? err.message : String(err);
    // Only record parseError; preserve the last valid visual score intact.
    useStudioStore.setState((s) => ({
      singing: {
        ...s.singing,
        tracks: s.singing.tracks.map((track) =>
          track.id === trackId ? { ...track, parseError: message } : track
        ),
      },
    }));
  }
}

export async function compileTrackGroundTruth(trackId: string): Promise<void> {
  const seq = (compileSeqByTrack.get(trackId) ?? 0) + 1;
  compileSeqByTrack.set(trackId, seq);
  const parseSeq = parseSeqByTrack.get(trackId) ?? 0;

  try {
    await ensureEngineInitialized();
    const state = useStudioStore.getState();
    const track = state.singing.tracks.find((t) => t.id === trackId);
    if (!track) return;

    const compiled = await klattClient.compileSinging(
      track.score,
      buildTrackSingOptions(track, state)
    );
    if (compileSeqByTrack.get(trackId) !== seq || (parseSeqByTrack.get(trackId) ?? 0) !== parseSeq) {
      return;
    }

    setTrackCompiledGtSilently(new Map([[trackId, compiled.groundTruth]]));
  } catch (err) {
    // Non-fatal background alignment refresh; keep last valid compiledGt.
    console.warn('[Shiroko Vox] compileTrackGroundTruth failed:', err);
  }
}
