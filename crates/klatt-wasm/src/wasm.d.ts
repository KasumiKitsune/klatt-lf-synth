/**
 * klatt-lf-synth v0.8.0 — Complete TypeScript Declarations for the External-WASM Entry Point (`klatt-lf-synth/wasm`)
 */

export * from './types.js';

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

/** Return `true` if the external WebAssembly module has been initialized via `init()` or `initSync()`. */
export declare function isInitialized(): boolean;
/**
 * Synchronously compile & instantiate the external `.wasm` binary (e.g. `initSync({ module: bytes })`).
 * Must be called before invoking synthesis APIs if `await init(...)` was not called.
 */
export declare function initSync(
  module: { module: BufferSource | WebAssembly.Module } | BufferSource | WebAssembly.Module
): unknown;
/**
 * Asynchronously load & instantiate the external `klatt_lf_synth.wasm` binary.
 * When omitted, fetches `new URL('./klatt_lf_synth.wasm', import.meta.url)`.
 * Also accepts a `URL | string | Response | ArrayBuffer | Uint8Array | WebAssembly.Module`
 * or `{ module_or_path }` / `{ module }`.
 */
export declare function init(
  moduleOrPath?:
    | { module_or_path?: InitInput | Promise<InitInput>; module?: InitInput | Promise<InitInput> }
    | InitInput
    | Promise<InitInput>
): Promise<unknown>;
export default init;
