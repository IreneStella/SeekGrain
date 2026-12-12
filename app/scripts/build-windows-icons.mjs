import { spawnSync } from "node:child_process";
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const icons = fileURLToPath(new URL("../src-tauri/icons/", import.meta.url));
const cli = fileURLToPath(new URL("../node_modules/@tauri-apps/cli/tauri.js", import.meta.url));
const temp = mkdtempSync(join(tmpdir(), "seekgrain-icons-"));
try {
  const run = spawnSync(process.execPath, [cli, "icon", join(icons, "seekgrain.svg"), "--output", temp], { stdio: "inherit" });
  if (run.status !== 0) throw new Error("Tauri icon generation failed");
  for (const name of ["32x32.png", "64x64.png", "128x128.png", "128x128@2x.png", "icon.png", "icon.ico"]) {
    copyFileSync(join(temp, name), join(icons, name));
  }
} finally {
  rmSync(temp, { recursive: true, force: true });
}

// The social preview embeds the master so it can be used as a standalone project asset.
const brand = fileURLToPath(new URL("../../docs/brand/", import.meta.url));
mkdirSync(brand, { recursive: true });
const master = readFileSync(join(icons, "seekgrain.svg"), "utf8")
  .replace('width="512" height="512"', 'x="148" y="192" width="256" height="256"');
writeFileSync(join(brand, "seekgrain-social.svg"), `<svg xmlns="http://www.w3.org/2000/svg" width="1280" height="640" viewBox="0 0 1280 640">
  <title>寻微 · SeekGrain</title>
  <rect width="1280" height="640" fill="#faf7f2"/>
  ${master.trim()}
  <g fill="#403330" font-family="Segoe UI, Microsoft YaHei UI, sans-serif">
    <text x="482" y="304" font-size="64" font-weight="600">寻微</text>
    <text x="477" y="407" font-size="104" font-weight="600" letter-spacing="-4">SeekGrain</text>
  </g>
</svg>\n`);
