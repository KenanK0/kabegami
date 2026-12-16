// Helpers for .github/workflows/release.yml.
//
//   node scripts/release.mjs check <tag>           fails unless every version is the tag's
//   node scripts/release.mjs latest <tag> <folder>  writes the updater's latest.json next to the
//                                                  signed installer

import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const REPOSITORY = "https://github.com/KenanK0/kabegami";
const [command, tag, folder] = process.argv.slice(2);
if (!/^v\d+\.\d+\.\d+$/.test(tag ?? "")) fail(`"${tag}" is not a version tag (v1.2.3)`);
const version = tag.slice(1);

function fail(message) {
  console.error(message);
  process.exit(1);
}

if (command === "check") {
  const versions = {
    "Cargo.toml": /^version = "(.+)"$/m.exec(readFileSync("Cargo.toml", "utf8"))?.[1],
    "package.json": JSON.parse(readFileSync("package.json", "utf8")).version,
    "src-tauri/tauri.conf.json": JSON.parse(readFileSync("src-tauri/tauri.conf.json", "utf8")).version,
  };
  for (const [file, found] of Object.entries(versions)) {
    if (found !== version) fail(`${file} says ${found}, the tag says ${version}`);
  }
} else if (command === "latest") {
  const files = readdirSync(folder);
  const installer = files.find((f) => f.endsWith(`_${version}_x64-setup.exe`));
  if (!installer || !files.includes(`${installer}.sig`)) fail(`no signed installer for ${version} in ${folder}`);
  const latest = {
    version,
    pub_date: new Date().toISOString(),
    platforms: {
      "windows-x86_64": {
        signature: readFileSync(join(folder, `${installer}.sig`), "utf8").trim(),
        url: `${REPOSITORY}/releases/download/${tag}/${installer}`,
      },
    },
  };
  writeFileSync(join(folder, "latest.json"), JSON.stringify(latest, null, 2) + "\n");
} else {
  fail(`unknown command "${command}"`);
}
