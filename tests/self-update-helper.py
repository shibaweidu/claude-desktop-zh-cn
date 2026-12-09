"""Exercise real helper replacement and rollback with disposable native programs."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

app = Path(sys.argv[1]).resolve()
base = Path(tempfile.mkdtemp(prefix="claude-update-test-")).resolve()
windows = sys.platform == "win32"
source = base / "probe.rs"
source.write_text('fn main(){let a:Vec<_>=std::env::args().collect();if a.get(1).map(|s|s.as_str())==Some("--assistant-update-ready"){std::fs::write(&a[2],"ready").unwrap();}}')
stub = base / ("probe.exe" if windows else "probe")
subprocess.run(["rustc", str(source), "-o", str(stub)], check=True, capture_output=True)
for name, success in [("success", True), ("rollback", False)]:
    parent = base / name
    parent.mkdir()
    root = parent / ".claude-assistant-update-test"
    root.mkdir()
    helper = root / ("assistant-update-helper.exe" if windows else "assistant-update-helper")
    shutil.copy2(app, helper)
    target = parent / ("assistant.exe" if windows else "Assistant.app")
    payload = root / ("payload.exe" if windows else "Payload.app")
    target_exe = target if windows else target / "Contents/MacOS/claude-cn-assistant"
    payload_exe = payload if windows else payload / "Contents/MacOS/claude-cn-assistant"
    target_exe.parent.mkdir(parents=True, exist_ok=True)
    payload_exe.parent.mkdir(parents=True, exist_ok=True)
    old = stub.read_bytes() + b"old version"
    target_exe.write_bytes(old)
    payload_exe.write_bytes(stub.read_bytes() if success else b"invalid executable")
    target_exe.chmod(0o755)
    payload_exe.chmod(0o755)
    plan = {"target": str(target), "payload": str(payload), "backup": str(root / "previous"),
            "executable_hash": hashlib.sha256(payload_exe.read_bytes()).hexdigest()}
    (root / "plan.json").write_text(json.dumps(plan), encoding="utf-8")
    subprocess.run([str(helper), "--apply-assistant-update", str(root / "plan.json")],
                   timeout=80, check=True, creationflags=subprocess.CREATE_NO_WINDOW if windows else 0)
    result = (root / "result.log").read_text(encoding="utf-8")
    backup_exe = root / "previous" if windows else root / "previous/Contents/MacOS/claude-cn-assistant"
    if success:
        assert (root / "ready").exists() and backup_exe.read_bytes() == old, result
        assert target_exe.read_bytes() == stub.read_bytes(), result
    else:
        assert target_exe.read_bytes() == old and payload_exe.exists(), result
        assert not (root / "previous").exists(), result
    print(name + ": PASS")
print("Test artifacts: " + str(base))
