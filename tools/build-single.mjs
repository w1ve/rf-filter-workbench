// One-file distribution: NSIS installer on Windows, DMG on macOS, AppImage on Linux.
import { spawnSync } from "node:child_process";

const target = process.platform === "win32" ? "nsis" : process.platform === "darwin" ? "dmg" : "appimage";
const names = {
  nsis: "Windows single-file EXE installer",
  dmg: "macOS single-file DMG",
  appimage: "Linux single-file AppImage",
};

console.log(`Building the ${names[target]}...`);
const result = spawnSync("npm", ["run", "tauri", "--", "build", "--bundles", target], {
  stdio: "inherit",
  shell: true,
});
process.exit(result.status ?? 1);
