#!/usr/bin/env python3
"""检查中文资源覆盖、动态参数及保留的产品和技术名称。"""

from pathlib import Path
import re
import sys


ROOT = Path(__file__).resolve().parents[1]
ENTRY = re.compile(r"^([A-Za-z][A-Za-z0-9-]*)\s*=\s*(.*)$")
VARIABLE = re.compile(r"\$([A-Za-z][A-Za-z0-9_]*)")

# 这些值是产品名、协议名、实际命令或配置示例，不能当作界面说明翻译。
TECHNICAL_VALUES = {
    "app-menu-ai",
    "app-menu-warp",
    "app-name",
    "context-node-install-node",
    "settings-agent-providers-base-url-placeholder",
    "settings-ai-aws-bedrock-section",
    "settings-ai-aws-login-placeholder",
    "settings-ai-default-placeholder",
    "settings-ai-title",
    "settings-appearance-input-type-shell",
    "settings-appearance-input-type-warp",
    "settings-network-no-proxy-placeholder",
    "settings-network-url-placeholder",
    "settings-section-ai",
    "settings-warpify-section-ssh",
    "vertical-tabs-terminal-kind-oz",
    "workspace-left-panel-ssh-manager-auth-onekey",
    "workspace-menu-slack",
}


def read_entries(path):
    entries = {}
    current_key = None
    for line_number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        if line.lstrip().startswith("#"):
            continue
        match = ENTRY.match(line)
        if match:
            current_key, value = match.groups()
            if current_key in entries:
                raise ValueError(f"{path}:{line_number}：重复资源标识 {current_key}")
            entries[current_key] = value
        elif current_key and (not line or line[0].isspace()):
            entries[current_key] += "\n" + line.strip()
        elif line:
            raise ValueError(f"{path}:{line_number}：无效资源标识")
    return entries


def main():
    english = read_entries(ROOT / "app/i18n/en/warp.ftl")
    chinese = read_entries(ROOT / "app/i18n/zh-CN/warp.ftl")
    failures = []
    for key in sorted(english):
        if key not in chinese:
            failures.append(f"缺少中文资源：{key}")
            continue
        if set(VARIABLE.findall(english[key])) != set(VARIABLE.findall(chinese[key])):
            failures.append(f"中英文动态参数不一致：{key}")
        if (
            english[key] == chinese[key]
            and re.search(r"[A-Za-z]{2,}", english[key])
            and key not in TECHNICAL_VALUES
        ):
            failures.append(f"中文资源仍沿用英文：{key}")
    if failures:
        print("\n".join(failures), file=sys.stderr)
        return 1
    print(f"中文资源检查通过：{len(english)} 个英文标识均有中文，动态参数一致。")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
