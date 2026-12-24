"""Run a downstream Python script with piped output, like a CI runner."""

from pathlib import Path
import shutil
import subprocess
import sys


def test_downstream_ci(tmp_path, monkeypatch):
    monkeypatch.setenv("CI", "true")
    monkeypatch.setenv("PYTHONUTF8", "1")
    monkeypatch.setenv("SILANTUI_HOME", str(tmp_path / "home"))
    script = Path(__file__).resolve().parents[1] / "examples" / "ci_check.py"
    shutil.copy(script, tmp_path)
    (tmp_path / "a.json").write_text('{"enabled": true}', encoding="utf-8")
    cmd = [sys.executable, "-B", "ci_check.py", "a.json", "b.json"]
    for data, code in [('{"enabled": false}', 0), ("[]", 1)]:
        (tmp_path / "b.json").write_text(data, encoding="utf-8")
        result = subprocess.run(cmd, cwd=tmp_path, capture_output=True, encoding="utf-8")
        assert result.returncode == code, result.stderr
        assert not result.stderr
        assert "Configuration checks" in result.stdout
        assert "Step 01" in result.stdout
        assert result.stdout.count("2/2") == 1
        assert "\x1b" not in result.stdout and "\r" not in result.stdout
        if code:
            assert "b.json" in result.stdout and "1 of 2 files failed" in result.stdout
        else:
            assert "All configuration files passed" in result.stdout
    assert not (tmp_path / "home" / "logs").exists()
