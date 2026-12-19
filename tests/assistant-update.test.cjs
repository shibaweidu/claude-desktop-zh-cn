const {test} = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const ts = require('typescript');
function setup() {
  const button = {}, host = {};
  const calls = [], timers = [];
  global.document = {querySelector: selector => selector === '#assistant-check' ? button : host};
  global.window = {setInterval: (callback, delay) => timers.push({callback, delay})};
  const bridge = {
    assistantUpdate: async () => ({currentVersion:'0.2.1', latestVersion:'0.2.2', available:true}),
    openLink: async kind => calls.push(kind),
    onAssistantUpdate: async () => {},
    downloadAssistantUpdate: async () => {calls.push('download');return {stage:'ready',downloaded:100,total:100,version:'0.2.2'}},
    installAssistantUpdate: async () => calls.push('install'),
  };
  const exports = {};
  const code = ts.transpileModule(fs.readFileSync('src/assistant-update.ts', 'utf8'), {
    compilerOptions:{module:ts.ModuleKind.CommonJS, target:ts.ScriptTarget.ES2022}
  }).outputText;
  new Function('require', 'exports', code)(() => ({bridge}), exports);
  return {ui:new exports.AssistantUpdateUI('0.2.1'), bridge, button, host, calls, timers};
}
test('startup and periodic checks notify without opening the browser', async () => {
  const s = setup(); let count = 0;
  const check = s.bridge.assistantUpdate;
  s.bridge.assistantUpdate = async () => {count++; return check()};
  s.ui.init(); await new Promise(setImmediate);
  assert.equal(count, 1); assert.equal(s.host.hidden, false);
  assert.match(s.host.innerHTML, /v0.2.2 已发布/);
  assert.deepEqual(s.calls, []);
  assert.equal(s.timers[0].delay, 6 * 60 * 60 * 1000);
  s.timers[0].callback(); await new Promise(setImmediate); assert.equal(count, 2);
  await s.ui.upgrade(); assert.deepEqual(s.calls, ['download']);
  assert.match(s.host.innerHTML, /重启并完成升级/);
  await s.ui.install(); assert.deepEqual(s.calls, ['download','install']);
});
test('dismissal persists for the same version, new versions and manual checks can show again', async () => {
  const s = setup(); await s.ui.check(); s.ui.dismiss(); assert.equal(s.host.hidden, true);
  await s.ui.check(); assert.equal(s.host.hidden, true);
  await s.ui.check(true); assert.equal(s.host.hidden, false);
  s.ui.dismiss();
  s.bridge.assistantUpdate = async () => ({currentVersion:'0.2.1', latestVersion:'0.2.3', available:true});
  await s.ui.check(); assert.equal(s.host.hidden, false); assert.match(s.host.innerHTML, /0.2.3/);
});
test('failed checks are retryable and never claim the app is up to date', async () => {
  const s = setup(); s.bridge.assistantUpdate = async () => {throw Error('<network unavailable>')};
  await s.ui.check(true);
  assert.equal(s.button.disabled, false); assert.match(s.button.textContent, /失败/);
  assert.match(s.host.innerHTML, /&lt;network unavailable&gt;/);
  assert.doesNotMatch(s.host.innerHTML, /已是最新版本/);
  s.bridge.assistantUpdate = async () => ({currentVersion:'0.2.1', latestVersion:'0.2.1', available:false});
  await s.ui.check(true); assert.match(s.host.innerHTML, /已是最新版本/);
});
test('overlapping checks are coalesced and an idle successful auto check stays quiet', async () => {
  const s = setup(); let resolve; let count = 0;
  s.bridge.assistantUpdate = () => {count++; return new Promise(done => {resolve = done})};
  const pending = s.ui.check(); await s.ui.check(true);
  assert.equal(count, 1); assert.equal(s.button.disabled, true);
  resolve({currentVersion:'0.2.1', latestVersion:'0.2.1', available:false}); await pending;
  assert.equal(s.host.hidden, true); assert.equal(s.button.disabled, false);
});

test('failed downloads can retry and blocked restarts keep the ready package', async () => {
  const s=setup(); await s.ui.check();
  s.bridge.downloadAssistantUpdate=async()=>{throw Error('checksum mismatch')};
  await s.ui.upgrade(); assert.equal(s.ui.working,false); assert.equal(s.ui.task,null);
  assert.match(s.host.innerHTML,/checksum mismatch/); assert.deepEqual(s.calls,[]);
  assert.doesNotMatch(s.button.textContent,/检测失败/);
  assert.match(s.host.innerHTML,/重试下载/);
  assert.match(s.host.innerHTML,/打开下载页/);
  s.bridge.downloadAssistantUpdate=async()=>({stage:'ready',downloaded:100,total:100,version:'0.2.2'});
  await s.ui.upgrade();
  s.bridge.installAssistantUpdate=async()=>{throw Error('busy')};
  await s.ui.install(); assert.equal(s.ui.task.stage,'ready');assert.equal(s.ui.working,false);
  assert.match(s.host.innerHTML,/busy/);
});

test('manual download fallback opens the assistant release page',async()=>{
  const s=setup();await s.ui.openDownloadPage();assert.deepEqual(s.calls,['assistant-release']);
});

test('official API fallback progress is visible while downloading',async()=>{
  const s=setup();
  s.ui.task={stage:'retrying',downloaded:0,total:100,version:'0.2.3'};
  s.ui.render();
  assert.match(s.host.innerHTML,/备用下载连接/);
});
