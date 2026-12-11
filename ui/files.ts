// File access through Tauri dialogs, with a browser fallback for the demo.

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
 */
export async function pickSaveFile(
  defaultName: string,
  extensions: string[],
  content: string | null,
  filterName = "Data files",
): Promise<string | null> {
  if (isTauri) {
    const path = await save({
      defaultPath: defaultName,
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
