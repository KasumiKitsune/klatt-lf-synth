/**
 * klatt-lf-synth v0.7.4 — Complete TypeScript Declarations for the Single-File Synchronous WASM Package
 */

export * from './types.js';

/** Lazily initialize the embedded WebAssembly module synchronously (called automatically by all APIs). */
export declare function ensureInit(): unknown;
/** Optional synchronous initializer (wasm-bindgen compatibility). */
export declare function initSync(
  module?: { module?: BufferSource | WebAssembly.Module } | BufferSource | WebAssembly.Module
): unknown;
/** Optional async initializer (wasm-bindgen compatibility; not required for synchronous usage). */
export declare function init(moduleOrPath?: unknown): Promise<unknown>;
export default init;
