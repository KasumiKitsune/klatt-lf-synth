import type {
  AutoDoubleTrackOptions,
  CodeSwitchSpan,
  CompileSingingResult,
  DecodedWavAudio,
  EnsembleOptions,
  ExtractVoicePrintOptions,
  GroundTruth,
  JapaneseLexiconEntry,
  MidiImportOptions,
  SingOptions,
  SingResult,
  SingingGroundTruth,
  StereoSingResult,
  SynthesisOutput,
  SynthesisPlan,
  SynthesizeIpaResult,
  SynthesizePlanOptions,
  SynthesizeResult,
  VocalScore,
  VoicePrint,
} from 'klatt-lf-synth';
import type {
  CatalogData,
  JapaneseLexiconRow,
  WorkerRequest,
  WorkerResponse,
} from '../types/studio';

type WorkerRequestPayload = WorkerRequest extends infer R
  ? R extends WorkerRequest
    ? Omit<R, 'id'>
    : never
  : never;

type EnsembleWorkerParts = Extract<WorkerRequest, { type: 'singEnsemble' }>['parts'];
type EnsembleClientPart = Omit<EnsembleWorkerParts[number], 'options'> & {
  options: SingOptions | Record<string, unknown>;
};

interface PendingCall {
  resolve: (value: unknown) => void;
  reject: (reason: Error) => void;
}

let workerInstance: Worker | null = null;
let initPromise: Promise<CatalogData> | null = null;
let nextRequestId = 1;
const pending = new Map<number, PendingCall>();

function resetWorkerWithError(message: string): void {
  const err = new Error(message);
  for (const [, call] of pending) {
    call.reject(err);
  }
  pending.clear();
  if (workerInstance) {
    workerInstance.terminate();
    workerInstance = null;
  }
  initPromise = null;
}

function getWorker(): Worker {
  if (!workerInstance) {
    const worker = new Worker(new URL('./klatt.worker.ts', import.meta.url), {
      type: 'module',
    });

    worker.onmessage = (event: MessageEvent<WorkerResponse>) => {
      const res = event.data;
      if (!res || typeof res.id !== 'number') return;
      const entry = pending.get(res.id);
      if (!entry) return;
      pending.delete(res.id);
      if (res.ok) {
        entry.resolve(res.data);
      } else {
        entry.reject(new Error(res.error || '声学引擎 Worker 执行失败'));
      }
    };

    worker.onerror = (event: ErrorEvent) => {
      const detail = event.message || '未知运行时错误';
      resetWorkerWithError(`声学引擎 Worker 异常终止：${detail}`);
    };

    worker.onmessageerror = () => {
      resetWorkerWithError('声学引擎 Worker 消息反序列化失败');
    };

    workerInstance = worker;
  }
  return workerInstance;
}

function invoke<T>(payload: WorkerRequestPayload): Promise<T> {
  return new Promise<T>((resolve, reject) => {
    const id = nextRequestId++;
    const worker = getWorker();
    pending.set(id, {
      resolve: resolve as (value: unknown) => void,
      reject,
    });
    try {
      worker.postMessage({ ...payload, id } as WorkerRequest);
    } catch (err) {
      pending.delete(id);
      reject(err instanceof Error ? err : new Error(String(err)));
    }
  });
}

export const klattClient = {
  init(): Promise<CatalogData> {
    if (!initPromise) {
      initPromise = invoke<CatalogData>({ type: 'init' }).catch((err) => {
        initPromise = null;
        throw err;
      });
    }
    return initPromise;
  },

  segmentCodeSwitch(text: string): Promise<CodeSwitchSpan[]> {
    return invoke<CodeSwitchSpan[]>({ type: 'segmentCodeSwitch', text });
  },

  hanziToPinyin(text: string): Promise<string> {
    return invoke<string>({ type: 'hanziToPinyin', text });
  },

  checkIpa(input: string, xsampa: string): Promise<{ isValid: boolean; convertedIpa: string }> {
    return invoke<{ isValid: boolean; convertedIpa: string }>({
      type: 'checkIpa',
      input,
      xsampa,
    });
  },

  synthesizeSpeech(
    input: string | Record<string, string | undefined>,
    options: Record<string, unknown>
  ): Promise<SynthesizeResult> {
    return invoke<SynthesizeResult>({ type: 'synthesizeSpeech', input, options });
  },

  synthesizeIpa(input: string, options: Record<string, unknown>): Promise<SynthesizeIpaResult> {
    return invoke<SynthesizeIpaResult>({ type: 'synthesizeIpa', input, options });
  },

  parseSingingDsl(dsl: string, defaultBpm?: number, defaultLang?: string): Promise<VocalScore> {
    return invoke<VocalScore>({ type: 'parseSingingDsl', dsl, defaultBpm, defaultLang });
  },

  compileSinging(score: VocalScore | string, options?: SingOptions): Promise<CompileSingingResult> {
    return invoke<CompileSingingResult>({
      type: 'compileSinging',
      score,
      options: options as Record<string, unknown> | undefined,
    });
  },

  singSolo(score: VocalScore, options: SingOptions): Promise<SingResult> {
    return invoke<SingResult>({
      type: 'singSolo',
      score,
      options: options as Record<string, unknown>,
    });
  },

  singAdt(
    score: VocalScore,
    baseOptions: SingOptions,
    adtOptions: AutoDoubleTrackOptions
  ): Promise<StereoSingResult> {
    return invoke<StereoSingResult>({
      type: 'singAdt',
      score,
      baseOptions: baseOptions as Record<string, unknown>,
      adtOptions,
    });
  },

  singEnsemble(parts: EnsembleClientPart[], options: EnsembleOptions): Promise<StereoSingResult> {
    return invoke<StereoSingResult>({
      type: 'singEnsemble',
      parts: parts as EnsembleWorkerParts,
      options,
    });
  },

  importMidiVocal(smfBytes: Uint8Array, options: MidiImportOptions): Promise<VocalScore> {
    return invoke<VocalScore>({ type: 'importMidiVocal', smfBytes, options });
  },

  synthesizeFromPlan(
    plan: SynthesisPlan,
    options: SynthesizePlanOptions
  ): Promise<SynthesisOutput> {
    return invoke<SynthesisOutput>({
      type: 'synthesizeFromPlan',
      plan,
      options: options as Record<string, unknown>,
    });
  },

  decodeWav(wavBytes: Uint8Array): Promise<DecodedWavAudio> {
    return invoke<DecodedWavAudio>({ type: 'decodeWav', wavBytes });
  },

  extractVoicePrint(
    pcm: Float32Array,
    sampleRate: number,
    options: ExtractVoicePrintOptions
  ): Promise<VoicePrint> {
    return invoke<VoicePrint>({
      type: 'extractVoicePrint',
      pcm,
      sampleRate,
      options: options as Record<string, unknown>,
    });
  },

  syncJapaneseLexicon(rows: JapaneseLexiconRow[]): Promise<{ hasLexicon: boolean }> {
    const entries: Record<string, JapaneseLexiconEntry> = {};
    for (const row of rows) {
      const surface = row.surface.trim();
      const kana = row.kana.trim();
      if (!surface || !kana) continue;
      entries[surface] =
        row.accent !== null && Number.isFinite(row.accent)
          ? { kana, accent: Math.trunc(row.accent) }
          : { kana };
    }
    return invoke<{ hasLexicon: boolean }>({ type: 'syncJapaneseLexicon', entries });
  },

  loadJapaneseDict(
    dictBytes: Uint8Array
  ): Promise<{ hasDict: boolean; jpreprocessEnabled: boolean }> {
    return invoke<{ hasDict: boolean; jpreprocessEnabled: boolean }>({
      type: 'loadJapaneseDict',
      dictBytes,
    });
  },

  clearJapaneseDict(): Promise<{ hasDict: boolean; jpreprocessEnabled: boolean }> {
    return invoke<{ hasDict: boolean; jpreprocessEnabled: boolean }>({
      type: 'clearJapaneseDict',
    });
  },

  exportWav(
    pcm: Float32Array,
    sampleRate: number,
    bitDepth: 16 | 32,
    dither: boolean
  ): Promise<Uint8Array> {
    return invoke<Uint8Array>({ type: 'exportWav', pcm, sampleRate, bitDepth, dither });
  },

  exportWavStereo(
    left: Float32Array,
    right: Float32Array,
    sampleRate: number,
    dither: boolean
  ): Promise<Uint8Array> {
    return invoke<Uint8Array>({ type: 'exportWavStereo', left, right, sampleRate, dither });
  },

  exportAnnotations(
    kind: 'textgrid' | 'tsv' | 'lrc' | 'ass',
    groundTruth: GroundTruth | SingingGroundTruth,
    options: Record<string, unknown> = {}
  ): Promise<string> {
    return invoke<string>({ type: 'exportAnnotations', kind, groundTruth, options });
  },
};
