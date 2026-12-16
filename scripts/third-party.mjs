// Writes the licences of everything inside the app: Rust crates, and what the pages are made of.
//
//   node scripts/third-party.mjs <file>

import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";

const out = process.argv[2];
if (!out) {
  console.error("usage: node scripts/third-party.mjs <file>");
  process.exit(1);
}
const IN_THE_PAGES = ["svelte", "@tauri-apps/api", "@fontsource-variable/newsreader"];

/** The licence files of a package's folder. */
function licences(folder) {
  return readdirSync(folder, { withFileTypes: true })
    .filter((f) => f.isFile() && /^(licen[cs]e|copying|notice|copyright|unlicense)/i.test(f.name))
    .map((f) => readFileSync(join(folder, f.name), "utf8").replaceAll("\r\n", "\n").trim());
}

// The systems of the app being built.
const PLATFORMS =
  process.platform === "darwin" ? ["aarch64-apple-darwin", "x86_64-apple-darwin"] : ["x86_64-pc-windows-msvc"];
const metadata = JSON.parse(
  execFileSync("cargo", ["metadata", "--format-version", "1", "--locked", ...PLATFORMS.flatMap((p) => ["--filter-platform", p])], {
    encoding: "utf8",
    maxBuffer: 256 * 1024 * 1024,
  }),
);
const byId = new Map(metadata.packages.map((p) => [p.id, p]));
const nodes = new Map(metadata.resolve.nodes.map((n) => [n.id, n]));

// What is linked into the app: not the build scripts' and the tests' own dependencies.
const linked = new Set();
const todo = metadata.packages.filter((p) => p.name === "kabegami").map((p) => p.id);
while (todo.length) {
  const id = todo.pop();
  if (linked.has(id)) continue;
  linked.add(id);
  for (const dep of nodes.get(id).deps) {
    if (dep.dep_kinds.some((k) => k.kind === null)) todo.push(dep.pkg);
  }
}

const packages = [...linked]
  .map((id) => byId.get(id))
  .filter((p) => p.source)
  .map((p) => ({ name: p.name, version: p.version, license: p.license, url: p.repository, folder: dirname(p.manifest_path) }));
for (const name of IN_THE_PAGES) {
  const folder = join("node_modules", name);
  const p = JSON.parse(readFileSync(join(folder, "package.json"), "utf8"));
  const url = typeof p.repository === "string" ? p.repository : p.repository?.url;
  packages.push({ name, version: p.version, license: p.license, url, folder });
}
packages.sort((a, b) => a.name.localeCompare(b.name));

// Many packages share the very same text: it appears once.
const texts = new Map();
let without = 0;
for (const p of packages) {
  const found = existsSync(p.folder) ? licences(p.folder) : [];
  if (!found.length) without += 1;
  for (const text of found.length ? found : [`(No licence file in the package: ${p.license ?? "unknown"}.)`]) {
    if (!texts.has(text)) texts.set(text, []);
    texts.get(text).push(p);
  }
}

const line = "=".repeat(80);
const parts = ["Kabegami is made with the following software, under the licences below.\n"];
for (const [text, users] of texts) {
  parts.push(line, ...users.map((p) => `${p.name} ${p.version} (${p.license ?? "unknown"}) ${p.url ?? ""}`.trim()), "", text, "");
}
mkdirSync(dirname(out), { recursive: true });
writeFileSync(out, parts.join("\n"));
console.log(`${packages.length} packages, ${texts.size} licence texts, ${without} without one: ${out}`);
