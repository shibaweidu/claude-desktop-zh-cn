const {test} = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const ts = require('typescript');

function setup() {
  const timers = [], calls = [];
  global.window = {setInterval: callback => timers.push(callback)};
  const bridge = {
    nodeRuntime: async () => ({stage:'checking',message:'正在检查',downloaded:0,total:0}),
    prepareNodeRuntime: async () => {calls.push('prepare');return {stage:'ready',message:'Node.js v22.24.0 已就绪',downloaded:0,total:0}},
  };
  const exports = {};
  const code = ts.transpileModule(fs.readFileSync('src/node-runtime.ts','utf8'), {
    compilerOptions:{module:ts.ModuleKind.CommonJS,target:ts.ScriptTarget.ES2022}
  }).outputText;
  new Function('require','exports',code)(()=>({bridge}),exports);
  return {ui:new exports.NodeRuntimeUI(()=>{}),bridge,timers,calls};
}

test('startup reads background preparation state and polls without starting duplicate installs', async () => {
  const s=setup(); s.ui.init(); await new Promise(setImmediate);
  assert.match(s.ui.view(),/正在检查/); assert.deepEqual(s.calls,[]);
  s.bridge.nodeRuntime=async()=>({stage:'downloading',message:'正在下载',downloaded:1048576,total:2097152});
  s.timers[0](); await new Promise(setImmediate);
  assert.match(s.ui.view(),/1.0 \/ 2.0 MB/); assert.match(s.ui.view(),/max="2097152"/);
  s.bridge.nodeRuntime=async()=>({stage:'ready',message:'Node.js v22.24.0 已就绪',downloaded:0,total:0});
  await s.ui.refresh(); assert.equal(s.ui.view(),''); assert.match(s.ui.view(true),/已就绪/);
});

test('failed automatic installation exposes retry, escapes errors, then shows success', async () => {
  const s=setup();
  s.bridge.nodeRuntime=async()=>({stage:'failed',message:'下载失败 <offline>',downloaded:0,total:0});
  await s.ui.refresh(); assert.match(s.ui.view(),/重试自动安装/); assert.match(s.ui.view(),/&lt;offline&gt;/);
  s.bridge.prepareNodeRuntime=async()=>{
    const ready={stage:'ready',message:'已就绪',downloaded:0,total:0};
    s.bridge.nodeRuntime=async()=>ready; return ready;
  };
  await s.ui.retry(); assert.equal(s.ui.busy,false); assert.equal(s.ui.view(),'');
});

test('overlapping retries coalesce and failed retries remain actionable', async () => {
  const s=setup(); let reject;
  s.bridge.nodeRuntime=async()=>({stage:'failed',message:'网络不可用',downloaded:0,total:0});
  s.bridge.prepareNodeRuntime=()=>{s.calls.push('prepare');return new Promise((_,fail)=>{reject=fail})};
  const pending=s.ui.retry(); await s.ui.retry(); assert.deepEqual(s.calls,['prepare']);
  reject(Error('offline')); await pending;
  assert.equal(s.ui.busy,false); assert.match(s.ui.view(),/重试自动安装/);
});

test('unknown download size uses indeterminate progress; bridge errors remain visible', async () => {
  const s=setup();
  s.bridge.nodeRuntime=async()=>({stage:'downloading',message:'下载中',downloaded:1024,total:0});
  await s.ui.refresh(); assert.doesNotMatch(s.ui.view(),/max="0"|value=/);
  s.bridge.nodeRuntime=async()=>{throw Error('<disconnected>')};
  await s.ui.refresh(); assert.match(s.ui.view(),/&lt;disconnected&gt;/); assert.match(s.ui.view(),/重试自动安装/);
});
