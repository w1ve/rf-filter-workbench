// File access through Tauri dialogs, with a browser fallback for the demo.

import { documentDir, homeDir, join } from "@tauri-apps/api/path";
import { open, save } from "@tauri-apps/plugin-dialog";
import { call, isTauri } from "./api";

export interface PickedFile {
  path: string;
  name: string;
  text: string;
}

function baseName(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}

/**
 * Absolute default path for a save dialog. A bare file name would let the
 * system reuse its last folder, which can be a virtual search folder that
 * refuses to save. Start in `dir` instead, or in Documents when it is null.
 * If Documents is not available, use the home folder. If no real folder can
 * be found, fail with a clear error instead of opening the dialog.
 */
async function saveDefaultPath(name: string, dir: string | null): Promise<string> {
  if (/^(?:[a-zA-Z]:[\\/]|\\\\)/.test(name)) return name;
  let base = dir && dir.trim() ? dir : null;
  if (!base) {
    for (const read of [documentDir, homeDir]) {
      try {
        base = await read();
      } catch {
        base = null;
      }
      if (base) break;
    }
  }
  if (!base) throw new Error("No real folder is available for the save dialog.");
  try {
    return await join(base, name);
  } catch {
    throw new Error(`Cannot build a save path in ${base}.`);
  }
}

export async function pickOpenFile(
  extensions: string[],
  filterName = "Data files",
): Promise<PickedFile | null> {
  if (isTauri) {
    const selected = await open({
      multiple: false,
      directory: false,
      filters: [{ name: filterName, extensions }],
    });
    if (!selected) return null;
    const path =
      typeof selected === "string" ? selected : ((selected as unknown as { path?: string }).path ?? "");
    if (!path) return null;
    const text = await call<string>("read_import", { path });
    return { path, name: baseName(path), text };
  }
  return new Promise((resolve) => {
    const input = document.createElement("input");
    input.type = "file";
    input.accept = extensions.map((e) => `.${e}`).join(",");
    input.onchange = async () => {
      const file = input.files?.[0];
      if (!file) {
        resolve(null);
        return;
      }
      resolve({ path: file.name, name: file.name, text: await file.text() });
    };
    input.click();
  });
}

/**
 * Ask for a save path. With `content` it also writes the file through
 * `write_export`; with `null` the caller writes it itself (the project save uses
 * `save_project`, so the engine keeps ownership of the format).
 *
 * `defaultDir` is the folder the dialog starts in. Pass `null` to start in
 * Documents. Omit it to keep the system's last-used folder.
 */
export async function pickSaveFile(
  defaultName: string,
  extensions: string[],
  content: string | null,
  filterName = "Data files",
  defaultDir?: string | null,
): Promise<string | null> {
  if (isTauri) {
    const defaultPath =
      defaultDir === undefined ? defaultName : await saveDefaultPath(defaultName, defaultDir);
    const path = await save({
      defaultPath,
      filters: [{ name: filterName, extensions }],
    });
    if (!path) return null;
    const resolved = typeof path === "string" ? path : ((path as unknown as { path?: string }).path ?? "");
    if (!resolved) return null;
    if (content !== null) await call<string>("write_export", { path: resolved, content });
    return resolved;
  }
  if (content === null) return null;
  const { download } = await import("./format");
  download(defaultName, content);
  return defaultName;
}

/** Ask for a file to read; the caller decides how to read it. */
export async function pickOpenPath(extensions: string[], filterName = "Data files"): Promise<string | null> {
  if (!isTauri) return null;
  const selected = await open({
    multiple: false,
    directory: false,
    filters: [{ name: filterName, extensions }],
  });
  if (!selected) return null;
  return typeof selected === "string" ? selected : ((selected as unknown as { path?: string }).path ?? null);
}

export async function pickDirectory(): Promise<string | null> {
  if (!isTauri) return null;
  const selected = await open({ directory: true, multiple: false });
  if (!selected) return null;
  return typeof selected === "string" && selected
    ? selected
    : ((selected as unknown as { path?: string }).path ?? null);
}
