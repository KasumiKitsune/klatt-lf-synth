/**
 * Dual-runtime desktop adapter:
 * - Inside Tauri v2 desktop container: calls official JS window/dialog/fs plugins (zero custom Rust logic).
 * - Inside standalone browser dev/preview: degrades cleanly to Web File API / anchor download.
 */

export interface FileFilter {
  name: string;
  extensions: string[];
}

export function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

export function isMacPlatform(): boolean {
  if (typeof navigator === 'undefined') return false;
  return /Mac|iPhone|iPad|iPod/i.test(navigator.platform || navigator.userAgent);
}

export async function setWindowTitle(title: string): Promise<void> {
  document.title = title;
  if (!isTauriRuntime()) return;
  try {
    const { getCurrentWindow } = await import('@tauri-apps/api/window');
    await getCurrentWindow().setTitle(title);
  } catch {
    // Ignore when running outside permitted window
  }
}

export async function startWindowDrag(): Promise<void> {
  if (!isTauriRuntime()) return;
  try {
    const { getCurrentWindow } = await import('@tauri-apps/api/window');
    await getCurrentWindow().startDragging();
  } catch {
    // Ignore
  }
}

export async function minimizeWindow(): Promise<void> {
  if (!isTauriRuntime()) return;
  const { getCurrentWindow } = await import('@tauri-apps/api/window');
  await getCurrentWindow().minimize();
}

export async function toggleMaximizeWindow(): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  const { getCurrentWindow } = await import('@tauri-apps/api/window');
  const win = getCurrentWindow();
  await win.toggleMaximize();
  return win.isMaximized();
}

export async function getIsWindowMaximized(): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  try {
    const { getCurrentWindow } = await import('@tauri-apps/api/window');
    return await getCurrentWindow().isMaximized();
  } catch {
    return false;
  }
}

export async function closeWindow(): Promise<void> {
  if (!isTauriRuntime()) return;
  const { getCurrentWindow } = await import('@tauri-apps/api/window');
  await getCurrentWindow().close();
}

export async function subscribeWindowResize(cb: (maximized: boolean) => void): Promise<() => void> {
  if (!isTauriRuntime()) return () => {};
  try {
    const { getCurrentWindow } = await import('@tauri-apps/api/window');
    const win = getCurrentWindow();
    const unlisten = await win.onResized(async () => {
      cb(await win.isMaximized());
    });
    return unlisten;
  } catch {
    return () => {};
  }
}

function triggerWebDownload(blob: Blob, defaultName: string): void {
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = defaultName;
  document.body.appendChild(a);
  a.click();
  document.body.removeChild(a);
  setTimeout(() => URL.revokeObjectURL(url), 1500);
}

function pickWebFile(accept: string): Promise<File | null> {
  return new Promise((resolve) => {
    const input = document.createElement('input');
    input.type = 'file';
    input.accept = accept;
    input.style.display = 'none';
    const done = (file: File | null) => {
      document.body.removeChild(input);
      resolve(file);
    };
    input.addEventListener('change', () => done(input.files?.[0] ?? null), { once: true });
    input.addEventListener('cancel', () => done(null), { once: true });
    document.body.appendChild(input);
    input.click();
  });
}

export async function saveBinaryFile(
  bytes: Uint8Array,
  defaultName: string,
  filters: FileFilter[],
  mime = 'application/octet-stream'
): Promise<boolean> {
  if (isTauriRuntime()) {
    const { save } = await import('@tauri-apps/plugin-dialog');
    const { writeFile } = await import('@tauri-apps/plugin-fs');
    const path = await save({ defaultPath: defaultName, filters });
    if (!path) return false;
    await writeFile(path, bytes);
    return true;
  }
  const copy = new Uint8Array(bytes.byteLength);
  copy.set(bytes);
  triggerWebDownload(new Blob([copy], { type: mime }), defaultName);
  return true;
}

export async function saveTextFile(
  content: string,
  defaultName: string,
  filters: FileFilter[],
  mime = 'text/plain;charset=utf-8'
): Promise<boolean> {
  if (isTauriRuntime()) {
    const { save } = await import('@tauri-apps/plugin-dialog');
    const { writeTextFile } = await import('@tauri-apps/plugin-fs');
    const path = await save({ defaultPath: defaultName, filters });
    if (!path) return false;
    await writeTextFile(path, content);
    return true;
  }
  triggerWebDownload(new Blob([content], { type: mime }), defaultName);
  return true;
}

export async function openBinaryFile(
  filters: FileFilter[]
): Promise<{ name: string; bytes: Uint8Array } | null> {
  if (isTauriRuntime()) {
    const { open } = await import('@tauri-apps/plugin-dialog');
    const { readFile } = await import('@tauri-apps/plugin-fs');
    const selected = await open({ multiple: false, directory: false, filters });
    if (!selected || typeof selected !== 'string') return null;
    const bytes = await readFile(selected);
    const name = selected.split(/[/\\]/).pop() || selected;
    return { name, bytes };
  }
  const accept = filters.flatMap((f) => f.extensions.map((e) => `.${e}`)).join(',');
  const file = await pickWebFile(accept);
  if (!file) return null;
  return { name: file.name, bytes: new Uint8Array(await file.arrayBuffer()) };
}

export async function openTextFile(
  filters: FileFilter[]
): Promise<{ name: string; content: string } | null> {
  if (isTauriRuntime()) {
    const { open } = await import('@tauri-apps/plugin-dialog');
    const { readTextFile } = await import('@tauri-apps/plugin-fs');
    const selected = await open({ multiple: false, directory: false, filters });
    if (!selected || typeof selected !== 'string') return null;
    const content = await readTextFile(selected);
    const name = selected.split(/[/\\]/).pop() || selected;
    return { name, content };
  }
  const accept = filters.flatMap((f) => f.extensions.map((e) => `.${e}`)).join(',');
  const file = await pickWebFile(accept);
  if (!file) return null;
  return { name: file.name, content: await file.text() };
}

export async function copyToClipboard(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    const ta = document.createElement('textarea');
    ta.value = text;
    ta.style.position = 'fixed';
    ta.style.opacity = '0';
    document.body.appendChild(ta);
    ta.select();
    const ok = document.execCommand('copy');
    document.body.removeChild(ta);
    return ok;
  }
}

export function isEditableElement(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  const tag = target.tagName;
  return tag === 'INPUT' || tag === 'TEXTAREA' || target.isContentEditable;
}
