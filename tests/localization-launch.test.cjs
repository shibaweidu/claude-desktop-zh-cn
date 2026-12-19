const {test}=require('node:test');
const assert=require('node:assert/strict');
const {launchFailure}=require('../assets/localization/launch.cjs');

test('macOS launch errors preserve diagnostics and explain how to rebuild the copy',()=>{
  for(const detail of ['Launchd job spawn failed','RBSRequestErrorDomain Code=5','NSPOSIXErrorDomain Code=153','Code=163','受管副本启动后退出（SIGKILL）。','未能连接受管副本']){
    const error=launchFailure(detail,'darwin');
    assert.ok(error.message.startsWith(detail));
    assert.match(error.message,/重新制作中文副本/);
    assert.match(error.message,/签名权限或隔离属性/);
  }
});

test('Windows launch errors do not suggest macOS signing repairs',()=>{
  const error=launchFailure('spawn ENOENT','win32');
  assert.equal(error.message,'spawn ENOENT');
});
