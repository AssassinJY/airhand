// Synchronize fork product versions, including the local packages in each independent lockfile.
import { readFileSync, writeFileSync } from "node:fs";

const version = process.argv[2] ?? "";
const match = /^0\.4\.3-sun\.([1-9]\d*)$/.exec(version);
if (!match || Number(match[1]) > 2100000000 - 40399) {
  throw new Error("Expected 0.4.3-sun.N with a positive Android-compatible build number");
}
const revision = match[1];
const root = new URL("../../", import.meta.url);

function update(file, pattern, replacement) {
  const url = new URL(file, root);
  const text = readFileSync(url, "utf8");
  if (!pattern.test(text)) throw new Error(`Version field missing in ${file}`);
  writeFileSync(url, text.replace(pattern, (_, prefix) => prefix + replacement));
}

for (const file of ["Cargo.toml", "crates/airhand-link/Cargo.toml", "crates/airhand-mobile/Cargo.toml",
  "crates/airhand-proto/Cargo.toml", "client/src-tauri/Cargo.toml", "android/native/Cargo.toml",
  "ios/native/Cargo.toml", "web/Cargo.toml"]) {
  update(file, /^(version = ")[^"]+/m, version);
}
for (const file of ["Cargo.lock", "client/src-tauri/Cargo.lock", "android/native/Cargo.lock",
  "ios/native/Cargo.lock", "web/Cargo.lock"]) {
  update(file, /^(name = "airhand(?:-(?:server|web|link|proto|mobile|android|ios))?"\r?\nversion = ")[^"]+/gm, version);
}
for (const file of ["client/package.json", "client/src-tauri/tauri.conf.json"]) {
  update(file, /^(  "version": ")[^"]+/m, version);
}
update("client/package-lock.json", /^(  "version": ")[^"]+/m, version);
update("client/package-lock.json", /("": \{\s*"name": "[^"]+",\s*"version": ")[^"]+/, version);
update("android/app/build.gradle.kts", /^(val appVersion = ")[^"]+/m, version);
update("ios/project.yml", /^(\s*MARKETING_VERSION: ")[^"]+/m, "0.4.3");
update("ios/project.yml", /^(\s*AIRHAND_VERSION: ")[^"]+/m, version);
update("ios/project.yml", /^(\s*CURRENT_PROJECT_VERSION: ")[^"]+/m, revision);
