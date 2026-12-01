#!/bin/sh
# launchd 专用启动脚本。
#
# 为什么不直接写死 node 路径：这台机器只有 WorkBuddy 托管的 node
# （~/.workbuddy/binaries/node/versions/<版本>/bin/node），升级后版本号一变，
# 写死的路径就失效，开机自启会静默失败、日志里只有一个 “No such file”。
# 这里按优先级探测，找到能用的就起。

set -e
cd "$(dirname "$0")"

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
  echo "[launch] 找不到可用的 node，无法启动排盘服务" >&2
  echo "[launch] 已尝试：homebrew / /usr/local / /usr/bin / ~/.workbuddy/binaries" >&2
  exit 1
fi

echo "[launch] $(date '+%Y-%m-%d %H:%M:%S') node=$NODE ($("$NODE" -v 2>/dev/null))"
echo "[launch] 工作目录 $(pwd)，监听 ${HOST:-127.0.0.1}:${PORT:-8787}"

exec "$NODE" server.js
