import wasmUrl from 'klatt-lf-synth/klatt_lf_synth.wasm?url';
import {
  clearJapaneseDict,
  clearJapaneseLexicon,
  compileSinging,
  decodeWav,
  encodeWav,
  encodeWavStereo,
  extractVoicePrint,
  getPresets,
  getSingingPresetGroups,
  getStudioVoicePrints,
  getVoiceProfiles,
  groundTruthToTextGrid,
  groundTruthToTsv,
  hanziToPinyin,
  hasJapaneseDict,
  hasJapaneseLexicon,
  importMidiVocal,
  init,
  isInitialized,
  isJpreprocessEnabled,
  isUniversalIpaString,
  loadJapaneseDictBytes,
  parseSingingDsl,
  registerJapaneseLexicon,
  segmentCodeSwitchedUtterance,
  sing,
  singAutoDoubleTrack,
  singEnsemble,
  singingGroundTruthToAss,
  singingGroundTruthToLrc,
  synthesize,
  synthesizeFromPlan,
  synthesizeIpa,
  version,
  xsampaToIpa,
  type AssExportOptions,
  type ChoirPart,
  type ExtractVoicePrintOptions,
  type LrcExportOptions,
  type SingOptions,
  type SingingGroundTruth,
  type SynthesizeIpaOptions,
  type SynthesizeOptions,
  type SynthesizePlanOptions,
  type TextGridExportOptions,
  type TsvExportOptions,
} from 'klatt-lf-synth/wasm';
import type { CatalogData, WorkerRequest, WorkerResponse } from '../types/studio';

const workerScope = self as unknown as DedicatedWorkerGlobalScope;

let initPromise: Promise<void> | null = null;
let wasmMemory: WebAssembly.Memory | null = null;

async function ensureWasmReady(): Promise<void> {
  if (isInitialized()) return;
  if (!initPromise) {
    initPromise = (async () => {
      let exportsObj: unknown;
      try {
        exportsObj = await init(wasmUrl);
      } catch (primaryErr) {
        try {
          exportsObj = await init({ module_or_path: wasmUrl });
        } catch {
          throw primaryErr;
        }
      }
      if (
        exportsObj &&
        typeof exportsObj === 'object' &&
        'memory' in exportsObj &&
        (exportsObj as { memory?: unknown }).memory instanceof WebAssembly.Memory
      ) {
        wasmMemory = (exportsObj as { memory: WebAssembly.Memory }).memory;
      }
    })().catch((err) => {
      initPromise = null;
      throw err;
    });
  }
  await initPromise;
}

function isArrayBufferView(value: unknown): value is ArrayBufferView {
  return ArrayBuffer.isView(value);
}

function cloneTypedArray(view: ArrayBufferView): ArrayBufferView {
  if (view instanceof Float32Array) return view.slice();
  if (view instanceof Uint8Array) return view.slice();
  if (view instanceof Float64Array) return view.slice();
  if (view instanceof Int16Array) return view.slice();
  if (view instanceof Int32Array) return view.slice();
  if (view instanceof Uint16Array) return view.slice();
  if (view instanceof Uint32Array) return view.slice();
  if (view instanceof Int8Array) return view.slice();
  if (view instanceof Uint8ClampedArray) return view.slice();
  const copy = new Uint8Array(view.byteLength);
  copy.set(new Uint8Array(view.buffer, view.byteOffset, view.byteLength));
  return new DataView(copy.buffer);
}

/**
 * Recursively gathers unique, standalone ArrayBuffers for zero-copy transfer back to the main thread.
 * Any typed array backed by WebAssembly linear memory, a non-exact subarray slice, a SharedArrayBuffer,
 * or an already-claimed ArrayBuffer is cloned via `.slice()` first so we never detach WASM memory or
 * alias/corrupt sibling fields.
 */
function prepareForTransfer(root: unknown): { payload: unknown; transfer: Transferable[] } {
  const seenBuffers = new Set<ArrayBuffer>();
  const visited = new Map<object, unknown>();
  const transfer: Transferable[] = [];
  const linearMemBuffer = wasmMemory ? wasmMemory.buffer : null;

  const walk = (value: unknown): unknown => {
    if (value === null || typeof value !== 'object') {
      return value;
    }

    if (isArrayBufferView(value)) {
      const buf = value.buffer;
      const isPlainArrayBuffer = buf instanceof ArrayBuffer;
      const isStandalone =
        isPlainArrayBuffer &&
        buf !== linearMemBuffer &&
        value.byteOffset === 0 &&
        buf.byteLength === value.byteLength &&
        !seenBuffers.has(buf);

      const safeView = isStandalone ? value : cloneTypedArray(value);
      const safeBuf = safeView.buffer;
      if (safeBuf instanceof ArrayBuffer && !seenBuffers.has(safeBuf) && safeBuf !== linearMemBuffer) {
        seenBuffers.add(safeBuf);
        transfer.push(safeBuf);
      }
      return safeView;
    }

    if (value instanceof ArrayBuffer) {
      if (value === linearMemBuffer || seenBuffers.has(value)) {
        const copy = value.slice(0);
        seenBuffers.add(copy);
        transfer.push(copy);
        return copy;
      }
      seenBuffers.add(value);
      transfer.push(value);
      return value;
    }

    if (visited.has(value)) {
      return visited.get(value);
    }

    if (Array.isArray(value)) {
      const frozen = Object.isFrozen(value);
      const out = frozen ? new Array<unknown>(value.length) : value;
      visited.set(value, out);
      for (let i = 0; i < value.length; i++) {
        const next = walk(value[i]);
        if (frozen || next !== value[i]) {
          out[i] = next;
        }
      }
      return out;
    }

    const proto = Object.getPrototypeOf(value);
    if (proto !== Object.prototype && proto !== null) {
      return value;
    }

    const record = value as Record<string, unknown>;
    const frozen = Object.isFrozen(record);
    const out: Record<string, unknown> = frozen ? {} : record;
    visited.set(value, out);

    for (const key of Object.keys(record)) {
      const prev = record[key];
      const next = walk(prev);
      if (frozen || next !== prev) {
        out[key] = next;
      }
    }
    return out;
  };

  const payload = walk(root);
  return { payload, transfer };
}

async function handleRequest(req: WorkerRequest): Promise<unknown> {
  await ensureWasmReady();

  switch (req.type) {
    case 'init': {
      const catalog: CatalogData = {
        version: version(),
        voiceProfiles: getVoiceProfiles(),
        speechPresets: getPresets('all'),
        singingPresetGroups: getSingingPresetGroups(),
        studioVoicePrints: getStudioVoicePrints(),
        jpreprocessEnabled: isJpreprocessEnabled(),
        hasJapaneseDict: hasJapaneseDict(),
        hasJapaneseLexicon: hasJapaneseLexicon(),
      };
      return catalog;
    }

    case 'segmentCodeSwitch':
      return segmentCodeSwitchedUtterance(req.text);

    case 'hanziToPinyin':
      return hanziToPinyin(req.text);

    case 'checkIpa':
      return {
        isValid: isUniversalIpaString(req.input),
        convertedIpa: req.xsampa ? xsampaToIpa(req.xsampa) : '',
      };

    case 'synthesizeSpeech':
      return synthesize(req.input, req.options as SynthesizeOptions);

    case 'synthesizeIpa':
      return synthesizeIpa(req.input, req.options as SynthesizeIpaOptions);

    case 'parseSingingDsl':
      return parseSingingDsl(req.dsl, req.defaultBpm, req.defaultLang);

    case 'compileSinging':
      return compileSinging(req.score, req.options as SingOptions | undefined);

    case 'singSolo':
      return sing(req.score, req.options as SingOptions);

    case 'singAdt':
      return singAutoDoubleTrack(req.score, req.baseOptions as SingOptions, req.adtOptions);

    case 'singEnsemble':
      return singEnsemble(req.parts as unknown as ChoirPart[], req.options);

    case 'importMidiVocal':
      return importMidiVocal(req.smfBytes, req.options);

    case 'synthesizeFromPlan':
      return synthesizeFromPlan(req.plan, req.options as SynthesizePlanOptions);

    case 'decodeWav':
      return decodeWav(req.wavBytes);

    case 'extractVoicePrint':
      return extractVoicePrint(req.pcm, req.sampleRate, req.options as ExtractVoicePrintOptions);

    case 'syncJapaneseLexicon':
      clearJapaneseLexicon();
      if (Object.keys(req.entries).length > 0) {
        registerJapaneseLexicon(req.entries);
      }
      return { hasLexicon: hasJapaneseLexicon() };

    case 'loadJapaneseDict':
      loadJapaneseDictBytes(req.dictBytes);
      return {
        hasDict: hasJapaneseDict(),
        jpreprocessEnabled: isJpreprocessEnabled(),
      };

    case 'clearJapaneseDict':
      clearJapaneseDict();
      return {
        hasDict: hasJapaneseDict(),
        jpreprocessEnabled: isJpreprocessEnabled(),
      };

    case 'exportWav':
      return encodeWav(req.pcm, {
        sampleRate: req.sampleRate,
        bitDepth: req.bitDepth,
        dither: req.dither,
      });

    case 'exportWavStereo':
      return encodeWavStereo(req.left, req.right, req.sampleRate, req.dither);

    case 'exportAnnotations': {
      switch (req.kind) {
        case 'textgrid':
          return groundTruthToTextGrid(req.groundTruth, req.options as TextGridExportOptions);
        case 'tsv':
          return groundTruthToTsv(req.groundTruth, req.options as TsvExportOptions);
        case 'lrc':
          return singingGroundTruthToLrc(
            req.groundTruth as SingingGroundTruth,
            req.options as LrcExportOptions
          );
        case 'ass':
          return singingGroundTruthToAss(
            req.groundTruth as SingingGroundTruth,
            req.options as AssExportOptions
          );
        default: {
          const exhaustive: never = req.kind;
          throw new Error(`Unsupported annotation export kind: ${String(exhaustive)}`);
        }
      }
    }

    default: {
      const exhaustive: never = req;
      throw new Error(`Unknown worker request type: ${String((exhaustive as { type?: unknown }).type)}`);
    }
  }
}

workerScope.onmessage = async (event: MessageEvent<WorkerRequest>) => {
  const req = event.data;
  if (!req || typeof req.id !== 'number') return;

  try {
    const rawResult = await handleRequest(req);
    const { payload, transfer } = prepareForTransfer(rawResult);
    const response: WorkerResponse = {
      id: req.id,
      ok: true,
      data: payload,
    };
    workerScope.postMessage(response, transfer);
  } catch (err) {
    const response: WorkerResponse = {
      id: req.id,
      ok: false,
      error: err instanceof Error ? err.message : String(err),
    };
    workerScope.postMessage(response);
  }
};
