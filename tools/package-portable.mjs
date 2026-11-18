#!/usr/bin/env node

// Arma una distribución portátil: programa + content/ en la misma carpeta.
// Es la vía recomendada en Windows, donde los instaladores MSI (WiX) y NSIS
// no admiten datos de más de 2 GB, y sirve igual en Linux y macOS.
//
//   npm run tauri:build:app      (compila sin instalador)
//   npm run package:portable     (arma release/himnario-adventista-<os>-<arch>/)
//
// Compilación cruzada para Windows desde macOS/Linux (ver docs/building.md):
//   npm run tauri:build:windows
//   npm run package:portable -- --target x86_64-pc-windows-msvc
//
// macOS (el .app sin contenido adentro, con content/ a su lado):
//   npm run tauri:build:mac
//   npm run package:portable:mac
//
// --zip deja además un .zip de la carpeta (en macOS con `ditto`, que conserva
// la estructura del .app).

import { copyFile, link, mkdir, readdir, rm, stat, writeFile } from "node:fs/promises";
import { execFileSync } from "node:child_process";
import { arch, platform } from "node:os";
import { basename, dirname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const appRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const targetFlag = process.argv.indexOf("--target");
const target = targetFlag >= 0 ? process.argv[targetFlag + 1] : null;
const mac = process.argv.includes("--mac");
const zip = process.argv.includes("--zip");
const windows = target ? target.includes("windows") : platform() === "win32";
const exeName = mac ? "Himnario Adventista.app" : windows ? "himnario-adventista.exe" : "himnario-adventista";
const binary = mac
  ? join(appRoot, "src-tauri", "target", "release", "bundle", "macos", exeName)
  : target
    ? join(appRoot, "src-tauri", "target", target, "release", exeName)
    : join(appRoot, "src-tauri", "target", "release", exeName);
const label = target
  ? { "x86_64-pc-windows-msvc": "windows-x64", "aarch64-pc-windows-msvc": "windows-arm64" }[target] ?? target
  : mac
    ? `macos-${arch()}`
    : `${platform()}-${arch()}`;
const content = join(appRoot, "content");
const out = join(appRoot, "release", `himnario-adventista-${label}`);

async function linkOrCopy(source, target) {
  try {
    await link(source, target);
  } catch {
    await copyFile(source, target);
  }
}

async function copyTree(source, target) {
  await mkdir(target, { recursive: true });
  for (const entry of await readdir(source, { withFileTypes: true })) {
    const from = join(source, entry.name);
    const to = join(target, entry.name);
    if (entry.isDirectory()) await copyTree(from, to);
    else if (!/\.(mkv|mp4|mov|avi|webm)$/i.test(entry.name)) await linkOrCopy(from, to);
  }
}

try {
  await stat(binary);
} catch {
  const build = mac ? "tauri:build:mac" : target ? "tauri:build:windows" : "tauri:build:app";
  console.error(`No existe ${relative(appRoot, binary)}. Ejecute primero: npm run ${build}`);
  process.exit(1);
}
try {
  await stat(join(content, "catalog.json"));
} catch {
  console.error("No existe content/catalog.json. Ejecute primero: npm run content:build");
  process.exit(1);
}

await rm(out, { recursive: true, force: true });
await mkdir(out, { recursive: true });
if (mac) {
  if ((await readdir(join(binary, "Contents", "Resources"))).includes("content")) {
    console.error("El .app trae el contenido adentro. Compílelo sin él: npm run tauri:build:mac");
    process.exit(1);
  }
  // ditto conserva enlaces, permisos y atributos del paquete .app.
  execFileSync("ditto", [binary, join(out, exeName)]);
} else {
  await copyFile(binary, join(out, exeName));
}
await copyTree(content, join(out, "content"));
const notes = mac
  ? [
      "macOS: la primera vez, clic derecho sobre el programa → Abrir (no está firmado).",
      "Si dice que no encuentra el contenido, mueva la carpeta completa (por ejemplo a",
      "Aplicaciones o Documentos) y vuelva a abrirlo, o use «Elegir carpeta de contenido…».",
      "También puede copiar «content» a ~/Library/Application Support/org.himnario.desktop/.",
    ]
  : [
      "Windows: requiere Microsoft Edge WebView2 (incluido en Windows 11; en Windows 10",
      "se instala desde https://developer.microsoft.com/microsoft-edge/webview2/).",
      "Linux: requiere libwebkit2gtk-4.1 y libasound2 (ver docs/building.md).",
    ];
await writeFile(
  join(out, "LEEME.txt"),
  [
    "Himnario Adventista — distribución portátil",
    "",
    `1. Mantenga juntos ${exeName} y la carpeta «content».`,
    `2. Abra ${exeName}.`,
    "",
    "La misma carpeta «content» sirve en Windows, macOS y Linux.",
    "",
    ...notes,
    "",
  ].join("\r\n"),
);
console.log(`Distribución portátil lista en ${relative(appRoot, out)}`);
if (zip) {
  const archive = `${out}.zip`;
  await rm(archive, { force: true });
  // Sin compresión: el audio y las imágenes ya están comprimidos.
  if (mac) execFileSync("ditto", ["-c", "-k", "--zlibCompressionLevel", "0", "--keepParent", out, archive]);
  else execFileSync("zip", ["-0", "-r", "-q", archive, basename(out), "-x", "*.DS_Store"], { cwd: dirname(out) });
  console.log(`Zip listo en ${relative(appRoot, archive)}`);
}
