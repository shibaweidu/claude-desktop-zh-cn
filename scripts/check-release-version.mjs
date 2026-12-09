import {readFileSync} from 'node:fs';
import assert from 'node:assert/strict';
const read = path => readFileSync(new URL('../' + path, import.meta.url), 'utf8');
const version = JSON.parse(read('package.json')).version;
assert.equal(JSON.parse(read('src-tauri/tauri.conf.json')).version, version);
assert.equal(JSON.parse(read('package-lock.json')).version, version);
for (const path of ['crates/assistant-core/Cargo.toml', 'src-tauri/Cargo.toml']) {
  assert.equal(read(path).match(/^version = "([^"]+)"/m)?.[1], version, path);
}
const tag = process.argv[2];
if (tag) assert.equal(tag, 'v' + version, 'Release tag must match the application version');
console.log(`Release manifests match v${version}`);
