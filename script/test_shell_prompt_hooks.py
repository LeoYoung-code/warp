#!/usr/bin/env python3
"""在真实 shell 中回归提示符钩子，不改 HOME 或读取用户 rc 文件。"""

import argparse
import json
import os
from pathlib import Path
import pty
import re
import select
import signal
import subprocess
import tempfile
import time


def zsh_function(source, name):
    match = re.search(r"^  function " + name + r"\(\) \{\n.*?^  \}", source, re.M | re.S)
    if not match:
        raise AssertionError(f"未找到生产函数：{name}")
    return match.group(0)


def check_conda(source):
    funcs = "\n".join(zsh_function(source, name) for name in (
        "warp_sync_conda_changeps1",
        "warp_change_prompt_modes_to_ps1",
        "warp_change_prompt_modes_to_warp_prompt",
    ))
    capture = re.search(
        r"^  if \(\( \$\{\+CONDA_CHANGEPS1\} \)\); then\n.*?^  warp_sync_conda_changeps1$",
        source, re.M | re.S,
    )
    if not capture:
        raise AssertionError("未找到生产 conda 配置保存及初始化代码")
    results = []
    for mode in (0, 1):
        for value in (None, "true", "false", ""):
            for nounset in (False, True):
                setting = "unset CONDA_CHANGEPS1" if value is None else f"export CONDA_CHANGEPS1='{value}'"
                script = "\n".join((
                    "function warp_update_prompt_vars() { :; }",
                    "function zle() { :; }",
                    'SAVED_PROMPT="fixture> "; SAVED_RPROMPT=""',
                    f"WARP_HONOR_PS1={mode}", setting,
                    "unset _WARP_USER_CONDA_CHANGEPS1",
                    "setopt nounset" if nounset else ":", funcs, capture.group(0),
                    'print -r -- "STATE=${CONDA_CHANGEPS1-UNSET}"',
                    "warp_change_prompt_modes_to_ps1",
                    'print -r -- "STATE=${CONDA_CHANGEPS1-UNSET}"',
                    "warp_change_prompt_modes_to_warp_prompt",
                    'print -r -- "STATE=${CONDA_CHANGEPS1-UNSET}"',
                    "warp_change_prompt_modes_to_ps1",
                    'print -r -- "STATE=${CONDA_CHANGEPS1-UNSET}"',
                ))
                run = subprocess.run(["zsh", "-f", "-c", script], text=True, capture_output=True)
                original = "UNSET" if value is None else value
                expected = [original if mode else "false", original, "false", original]
                observed = re.findall(r"^STATE=(.*)$", run.stdout, re.M)
                results.append({
                    "kind": "conda", "mode": mode, "user_value": value, "nounset": nounset,
                    "passed": run.returncode == 0 and observed == expected,
                    "expected": expected, "observed": observed, "stderr": run.stderr,
                })
    return results


def read_prompt(fd):
    data = b""
    until = time.monotonic() + 10
    while time.monotonic() < until:
        if select.select([fd], [], [], .1)[0]:
            data += os.read(fd, 65536)
            if data.endswith(b"__PROMPT__ "):
                return data.decode(errors="replace")
    raise AssertionError("等待 Bash 提示符超时：" + data.decode(errors="replace"))


def check_bash(source, binary, trace, trailing, subshell, temp_dir):
    # 仅加载生产 bash-preexec 定义；提示符与事件标记属于隔离的 PTY 夹具。
    definitions, separator, _ = source.partition(" function install_bashpreexec()")
    if not separator:
        raise AssertionError("未找到生产 bash-preexec 定义边界")
    rc = definitions + """
define_bashpreexec_functions
unset HISTFILE
PS1='__PROMPT__ '
PS2='__CONTINUE__ '
preexec() { printf '<PREEXEC_COMMAND:%s>\\n' "$BASH_COMMAND"; }
precmd() { local code=$?; printf '<COMMAND_FINISHED:%s>\\n' "$code"; }
tail_nested() { :; }
tail_prompt_callback() { tail_nested; }
"""
    rc += "__bp_enable_subshells=1\n" if trace else "unset __bp_enable_subshells\n"
    rc += "__bp_install\n"
    with tempfile.NamedTemporaryFile("w", dir=temp_dir, suffix=".bashrc") as fixture:
        fixture.write(rc)
        fixture.flush()
        pid, fd = pty.fork()
        if pid == 0:
            env = os.environ.copy()
            env["TERM"] = "dumb"
            os.execve(binary, [binary, "--noprofile", "--rcfile", fixture.name, "-i"], env)
        try:
            transcript = read_prompt(fd)
            if trailing != "none":
                tail = {"builtin": ":", "function": "tail_prompt_callback", "function_args": "tail_prompt_callback argument"}[trailing]
                version = subprocess.check_output([binary, "-c", 'printf "%s" "$BASH_VERSION"'], text=True)
                array = tuple(int(n) for n in version.split("(")[0].split(".")[:2]) >= (5, 1)
                command = f"PROMPT_COMMAND+=('{tail}')" if array else "PROMPT_COMMAND+=$'\\n" + tail + "'"
                os.write(fd, (command + "\n").encode())
                transcript += read_prompt(fd)
            command = "(printf 'SUB_ONE\\n'; printf 'SUB_TWO\\n'; exit 7)" if subshell else "printf 'CURRENT_USER_OK\\n'; false"
            os.write(fd, (command + "\n").encode())
            current = read_prompt(fd)
            transcript += current
            os.write(fd, b"printf 'NEXT_USER_OK\\n'\n")
            after = read_prompt(fd)
            transcript += after
            events = re.findall(r"^<PREEXEC_COMMAND:(.*)>\r?$", current, re.M)
            following = re.findall(r"^<PREEXEC_COMMAND:(.*)>\r?$", after, re.M)
            # 默认纯子 shell 原本不继承 DEBUG；启用继承时应仅报告其中三个真实命令。
            expected = (["printf 'SUB_ONE\\n'", "printf 'SUB_TWO\\n'", "exit 7"] if trace else []) if subshell else ["printf 'CURRENT_USER_OK\\n'"]
            status = re.findall(r"^<COMMAND_FINISHED:(.*)>\r?$", current, re.M)
            next_status = re.findall(r"^<COMMAND_FINISHED:(.*)>\r?$", after, re.M)
            output_markers = ("SUB_ONE", "SUB_TWO") if subshell else ("CURRENT_USER_OK",)
            positions = [re.search(r"^" + marker + r"\r?$", current, re.M) for marker in output_markers]
            output_ok = all(positions) and [match.start() for match in positions] == sorted(match.start() for match in positions)
            next_ok = bool(re.search(r"^NEXT_USER_OK\r?$", after, re.M))
            return {
                "kind": "bash", "binary": binary, "inherited_debug": trace,
                "trailing": trailing, "subshell": subshell,
                "passed": events == expected and following == ["printf 'NEXT_USER_OK\\n'"]
                and status == ["7" if subshell else "1"] and next_status == ["0"]
                and output_ok and next_ok,
                "expected_events": expected, "events": events, "next_events": following,
                "status": status, "next_status": next_status, "transcript": transcript,
            }
        finally:
            os.kill(pid, signal.SIGTERM)
            os.close(fd)
            os.waitpid(pid, 0)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bash", action="append", help="Bash 可执行文件，可重复指定多个版本")
    parser.add_argument("--output", type=Path, help="保存逐场景结果及 PTY 原始记录")
    args = parser.parse_args()
    bootstrap = Path(__file__).resolve().parent.parent / "app/assets/bundled/bootstrap"
    results = check_conda((bootstrap / "zsh_body.sh").read_text())
    with tempfile.TemporaryDirectory(prefix="zap-prompt-hooks-") as temp_dir:
        for binary in args.bash or ["/bin/bash"]:
            for trace in (False, True):
                for trailing in ("none", "builtin", "function", "function_args"):
                    for subshell in (False, True):
                        results.append(check_bash((bootstrap / "bash.sh").read_text(), binary, trace, trailing, subshell, temp_dir))
    if args.output:
        args.output.write_text(json.dumps(results, ensure_ascii=False, indent=2) + "\n")
    failures = [case for case in results if not case["passed"]]
    print(json.dumps({"passed": len(results) - len(failures), "failed": len(failures)}, ensure_ascii=False))
    for failure in failures:
        print(json.dumps(failure, ensure_ascii=False))
    raise SystemExit(bool(failures))


if __name__ == "__main__":
    main()
