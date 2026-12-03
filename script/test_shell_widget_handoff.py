#!/usr/bin/env python3
"""直接运行 bootstrap 中的真实解码函数及外部搜索调用链。"""

import json
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import unittest


BOOTSTRAP = Path(__file__).resolve().parents[1] / "app/assets/bundled/bootstrap"


def zsh_function(name):
    source = (BOOTSTRAP / "zsh_body.sh").read_text()
    match = re.search(
        rf"^  (?:function )?{name} \(\) \{{\n.*?^  \}}$", source, re.M | re.S
    )
    if match is None:
        raise AssertionError(f"bootstrap 缺少 {name}")
    return match.group()


def run_zsh(body, *args, env=None):
    return subprocess.run(
        ["zsh", "-f", "-c", body, "zap-widget-test", *args],
        env=env,
        capture_output=True,
        timeout=10,
    )


class ZshWidgetTests(unittest.TestCase):
    def decode(self, value):
        return run_zsh(
            zsh_function("warp_hex_decode_string") + '\nwarp_hex_decode_string "$1"',
            value,
        )

    def test_empty_buffer(self):
        result = self.decode("")
        self.assertEqual((result.returncode, result.stdout, result.stderr), (0, b"", b""))

    def test_chinese_whitespace_and_literal_shell_syntax(self):
        for value in ["中文 路径", "a\t中\nb\n", "$(printf unexpected); `whoami` \\ %"]:
            with self.subTest(value=value):
                result = self.decode(value.encode().hex())
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual(result.stdout, value.encode())
                self.assertEqual(result.stderr, b"")

    def test_invalid_hex_is_rejected(self):
        for value in ["1", "zz", "ab;echo"]:
            with self.subTest(value=value):
                result = self.decode(value)
                self.assertNotEqual(result.returncode, 0)
                self.assertEqual(result.stdout, b"")

    def run_history_widget(self, cancelled=False, cursor=5, expected_query="中文abc"):
        with tempfile.TemporaryDirectory(prefix="zap-widget-") as directory:
            capture = Path(directory) / "fzf-args.txt"
            # 仅替换外部选择器与输出传输；解码和调用函数均来自真实 bootstrap。
            body = zsh_function("warp_hex_decode_string") + "\n"
            body += zsh_function("warp_run_external_ctrl_r_widget") + r'''
fc () { printf '1 printf ZAP_TEST\n'; }
fzf () {
  printf '%s\n' "$@" > "$ZAP_QUERY_CAPTURE"
  if [[ "$ZAP_CANCEL" == 1 ]]; then return 130; fi
  printf 'picked\n'
}
warp_escape_json () { printf '%s' "$1"; }
warp_send_json_message () { printf '%s' "$1"; }
_WARP_EXTERNAL_CTRL_R_WIDGET=fzf-history-widget
WARP_SESSION_ID=7
warp_run_external_ctrl_r_widget "$1"
'''
            env = {
                "PATH": "/usr/bin:/bin",
                "LC_ALL": "en_US.UTF-8",
                "ZAP_QUERY_CAPTURE": str(capture),
                "ZAP_CANCEL": "1" if cancelled else "0",
            }
            result = run_zsh(body, f"{cursor}:" + "中文abcXYZ".encode().hex(), env=env)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stderr, b"")
            self.assertIn(f"--query={expected_query}", capture.read_text().splitlines())
            return json.loads(result.stdout)

    def test_fzf_receives_query_before_unicode_cursor(self):
        self.assertEqual(
            self.run_history_widget()["value"], {"buffer": "picked", "session_id": 7}
        )

    def test_fzf_cancel_reports_empty_selection(self):
        self.assertEqual(self.run_history_widget(True)["value"]["buffer"], "")

    def test_fzf_cursor_at_start_uses_empty_query(self):
        self.assertEqual(
            self.run_history_widget(cursor=0, expected_query="")["value"]["buffer"], "picked"
        )


@unittest.skipUnless(shutil.which("fish"), "本机未安装 fish")
class FishDecoderTests(unittest.TestCase):
    def test_chinese_and_newlines(self):
        source = (BOOTSTRAP / "fish.sh").read_text()
        function = re.search(
            r"^function warp_hex_decode_string\n.*?^end$", source, re.M | re.S
        )
        self.assertIsNotNone(function)
        for value in ["", "中文 路径", "a\t中\nb\n", "$(printf unexpected) \\ %"]:
            with self.subTest(value=value):
                result = subprocess.run(
                    [
                        "fish", "--no-config", "-c",
                        function.group() + '\nwarp_hex_decode_string "$argv[1]"',
                        value.encode().hex(),
                    ],
                    capture_output=True,
                    timeout=10,
                )
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual(result.stdout, value.encode() + b"\n")


if __name__ == "__main__":
    unittest.main(verbosity=2)
