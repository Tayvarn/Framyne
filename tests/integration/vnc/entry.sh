#!/bin/sh
# Starts a TigerVNC desktop. VNC_MODE=none serves passwordless; VNC_MODE=vnc requires VNC_PASSWORD.
set -e
MODE="${VNC_MODE:-none}"
PASSWORD="${VNC_PASSWORD:-framyne1}"
export HOME=/root
export DISPLAY=:1
mkdir -p /root/.vnc
if [ "$MODE" = "vnc" ]; then
  printf '%s\n' "$PASSWORD" | vncpasswd -f > /tmp/passwd
  chmod 600 /tmp/passwd
  SEC="-SecurityTypes VncAuth -PasswordFile /tmp/passwd"
else
  SEC="-SecurityTypes None"
fi
# Wait for the X server, then paint a recognisable desktop on it.
(
  sleep 2
  xsetroot -solid '#1d4ed8' >/dev/null 2>&1 || true
  fluxbox >/tmp/fluxbox.log 2>&1 &
  xterm -fa Monospace -fs 11 -geometry 90x24+60+60 -e sh -c 'echo "Framyne integration test"; echo "VNC_MODE=$MODE"; sleep 3600' >/tmp/xterm.log 2>&1 &
  xclock -geometry 160x160+820+40 >/tmp/xclock.log 2>&1 &
) &
exec Xvnc :1 -geometry 1024x768 -depth 24 -rfbport 5900 -desktop "Framyne Test Desktop" -AlwaysShared -localhost no $SEC
