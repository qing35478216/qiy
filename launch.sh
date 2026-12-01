#!/bin/sh
# launchd 专用启动脚本。
#
# 默认跑 Rust 内核（bin/ziwei），它和 iztro 的输出逐字段对齐，
# 但快两个数量级。没有二进制时（比如刚 clone 下来还没编译）自动回退到 Node，
# 保证「开机自启」不会因为缺一个产物就静默失败。
#
# 想临时用 Node 版：USE_NODE=1 或者把 bin/ziwei 挪走；用 Node 时对拍脚本仍可用。

set -e
cd "$(dirname "$0")"
ROOT="$(pwd)"

BIN="$ROOT/bin/ziwei"
if [ -x "$BIN" ] && [ "${USE_NODE:-0}" != "1" ]; then
  export PUBLIC_DIR="$ROOT/public"
  echo "[launch] $(date '+%Y-%m-%d %H:%M:%S') rust=$BIN"
  echo "[launch] 工作目录 $ROOT，监听 ${HOST:-127.0.0.1}:${PORT:-8787}"
  exec "$BIN" serve
fi

NODE=""
for candidate in \
  /opt/homebrew/bin/node \
  /usr/local/bin/node \
  /usr/bin/node \
  "$HOME"/.workbuddy/binaries/node/versions/*/bin/node
do
  if [ -x "$candidate" ]; then
    NODE="$candidate"
    break
  fi
done

if [ -z "$NODE" ]; then
  echo "[launch] 找不到 bin/ziwei，也找不到可用的 node，无法启动排盘服务" >&2
  exit 1
fi

echo "[launch] $(date '+%Y-%m-%d %H:%M:%S') 回退 node=$NODE ($("$NODE" -v 2>/dev/null))"
echo "[launch] 工作目录 $ROOT，监听 ${HOST:-127.0.0.1}:${PORT:-8787}"

exec "$NODE" server.js
