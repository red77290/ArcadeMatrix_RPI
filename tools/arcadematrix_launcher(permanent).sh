#!/bin/sh
# ArcadeMatrix daemon launcher & persistent watchdog (Recalbox, RetroPie & MiSTer FPGA).
# Ensures arcadematrix_daemon.py is running as a double-forked daemon AND keeps a single
# lightweight background supervisor alive to auto-restart it within 2s if ever killed.

MISTER_ROOT="${AM_MISTER_ROOT:-/media/fat}"
if [ -d "$MISTER_ROOT/Scripts/.arcadematrix" ] || [ -f "$MISTER_ROOT/MiSTer" ]; then
    DEFAULT_LOG_FILE="/tmp/arcadematrix_daemon.log"
    DEFAULT_DAEMON_PY="$MISTER_ROOT/Scripts/.arcadematrix/arcadematrix_daemon.py"
    DEFAULT_SELF_SCRIPT="$MISTER_ROOT/Scripts/.arcadematrix/arcadematrix_launcher.sh"
elif [ -d "/opt/retropie/configs/all" ] && [ ! -d "/recalbox/share" ]; then
    DEFAULT_LOG_FILE="/opt/retropie/configs/all/daemon.log"
    DEFAULT_DAEMON_PY="/opt/retropie/configs/all/arcadematrix_daemon.py"
    DEFAULT_SELF_SCRIPT="/opt/retropie/configs/all/arcadematrix_launcher.sh"
else
    DEFAULT_LOG_FILE="/recalbox/share/userscripts/daemon.log"
    DEFAULT_DAEMON_PY="/recalbox/share/arcadematrix_daemon.py"
    DEFAULT_SELF_SCRIPT="/recalbox/share/userscripts/arcadematrix_launcher(permanent).sh"
fi

PID_FILE="${AM_PID_FILE:-/tmp/arcadematrix_daemon.pid}"
SUP_PID_FILE="${AM_SUP_PID_FILE:-/tmp/arcadematrix_supervisor.pid}"
STOP_FILE="${AM_STOP_FILE:-/tmp/arcadematrix_daemon.stop}"
LOCK_FILE="${AM_LOCK_FILE:-/tmp/arcadematrix_daemon.lock}"
LOG_FILE="${AM_LOG_FILE:-$DEFAULT_LOG_FILE}"
DAEMON_PY="${AM_DAEMON_PY:-$DEFAULT_DAEMON_PY}"
SELF_SCRIPT="${AM_SELF_SCRIPT:-$DEFAULT_SELF_SCRIPT}"
NL='
'

is_pid_alive() {
    [ -f "$1" ] || return 1
    _pid="$(cat "$1" 2>/dev/null)"
    [ -n "$_pid" ] && kill -0 "$_pid" 2>/dev/null
}

# Strictly matches ONLY a python* interpreter executing arcadematrix_daemon.py
# (never false-matches sh/bash/ssh/grep wrappers whose command line mentions the filename).
is_python_daemon_proc() {
    _pdir="$1"
    [ -r "$_pdir/cmdline" ] || return 1
    _lines="$(tr '\0' '\n' < "$_pdir/cmdline" 2>/dev/null)" || return 1
    [ -n "$_lines" ] || return 1
    _a0="${_lines%%"$NL"*}"
    case "${_a0##*/}" in
        python*) ;;
        *) return 1 ;;
    esac
    case "$_lines" in
        *arcadematrix_daemon.py*) return 0 ;;
    esac
    return 1
}

is_daemon_running() {
    if [ -f "$PID_FILE" ]; then
        _dpid="$(cat "$PID_FILE" 2>/dev/null)"
        if [ -n "$_dpid" ] && kill -0 "$_dpid" 2>/dev/null; then
            if [ ! -d "/proc/$_dpid" ] || is_python_daemon_proc "/proc/$_dpid"; then
                return 0
            fi
        fi
    fi
    for _pdir in /proc/[0-9]*; do
        [ -d "$_pdir" ] || continue
        if is_python_daemon_proc "$_pdir"; then
            return 0
        fi
    done
    return 1
}

start_daemon_once() {
    if is_daemon_running; then
        return 0
    fi
    python3 "$DAEMON_PY" --daemon --log-file "$LOG_FILE" </dev/null >/dev/null 2>&1
}

stop_daemon_all() {
    touch "$STOP_FILE" 2>/dev/null || true
    for _pf in "$SUP_PID_FILE" "$PID_FILE"; do
        if [ -f "$_pf" ]; then
            _kp="$(cat "$_pf" 2>/dev/null || true)"
            if [ -n "$_kp" ] && [ "$_kp" != "$$" ] && [ "$_kp" != "${PPID:-0}" ]; then
                kill "$_kp" 2>/dev/null || true
                sleep 0.1
                kill -9 "$_kp" 2>/dev/null || true
            fi
        fi
    done
    for _pdir in /proc/[0-9]*; do
        [ -d "$_pdir" ] || continue
        _p="${_pdir#/proc/}"
        [ "$_p" = "1" ] || [ "$_p" = "$$" ] || [ "$_p" = "${PPID:-0}" ] && continue
        if is_python_daemon_proc "$_pdir"; then
            kill -9 "$_p" 2>/dev/null || true
        fi
    done
    rm -f "$PID_FILE" "$SUP_PID_FILE" "$LOCK_FILE" 2>/dev/null || true
}

start_supervisor_if_needed() {
    if ! is_pid_alive "$SUP_PID_FILE"; then
        if command -v setsid >/dev/null 2>&1; then
            setsid sh "$SELF_SCRIPT" --supervisor-loop </dev/null >/dev/null 2>&1 &
        else
            nohup sh "$SELF_SCRIPT" --supervisor-loop </dev/null >/dev/null 2>&1 &
        fi
    fi
}

if [ "${1:-}" = "--supervisor-loop" ]; then
    trap "" HUP TERM INT
    echo "$$" > "$SUP_PID_FILE"
    while [ ! -f "$STOP_FILE" ]; do
        start_daemon_once
        sleep 2
    done
    rm -f "$SUP_PID_FILE"
    exit 0
fi

case "${1:-}" in
    stop)
        stop_daemon_all
        exit 0
        ;;
    restart)
        stop_daemon_all
        rm -f "$STOP_FILE" 2>/dev/null || true
        start_daemon_once
        start_supervisor_if_needed
        exit 0
        ;;
    status)
        if is_daemon_running; then
            _dpid="$(cat "$PID_FILE" 2>/dev/null || echo '?')"
            echo "ArcadeMatrix daemon: RUNNING (PID $_dpid)"
            exit 0
        else
            echo "ArcadeMatrix daemon: STOPPED"
            exit 1
        fi
        ;;
    start)
        rm -f "$STOP_FILE" 2>/dev/null || true
        start_daemon_once
        start_supervisor_if_needed
        exit 0
        ;;
esac

case " $* " in
    *" -action shutdown "*|*" -action reboot "*|*" -action stop "*|*" -action quit "*)
        exit 0
        ;;
esac

[ -f "$STOP_FILE" ] && exit 0

start_daemon_once
start_supervisor_if_needed

exit 0
