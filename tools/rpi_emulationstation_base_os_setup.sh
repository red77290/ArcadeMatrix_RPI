#!/bin/bash
# ==============================================================================
# ArcadeMatrix - Gaming Console MQTT Setup Script
# (RUN DIRECTLY ON THE CONSOLE: Recalbox, Batocera, RetroPie, or MiSTer FPGA)
# ==============================================================================
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

echo "=============================================================================="
echo " ArcadeMatrix - Gaming Console MQTT Setup Script"
echo " (Recalbox / Batocera / RetroPie / MiSTer FPGA)"
echo "=============================================================================="
echo

read -rp "ArcadeMatrix DMD IP address (ESP32 or Raspberry Pi): " DMD_HOST
if [ -z "$DMD_HOST" ]; then
    echo "Error: ArcadeMatrix DMD IP address is required." >&2
    exit 1
fi

echo
echo "Select your gaming operating system:"
echo "  1) Auto-detect"
echo "  2) Recalbox"
echo "  3) Batocera"
echo "  4) RetroPie"
echo "  5) MiSTer FPGA"
read -rp "Choice [1]: " OS_CHOICE
OS_CHOICE=${OS_CHOICE:-1}

SYSTEM=""
if [ "$OS_CHOICE" = "2" ]; then
    SYSTEM="recalbox"
elif [ "$OS_CHOICE" = "3" ]; then
    SYSTEM="batocera"
elif [ "$OS_CHOICE" = "4" ]; then
    SYSTEM="retropie"
elif [ "$OS_CHOICE" = "5" ]; then
    SYSTEM="mister"
else
    if [ -f "/media/fat/MiSTer" ] || [ -d "/media/fat/_Arcade" ]; then
        SYSTEM="mister"
    elif [ -d "/opt/retropie" ]; then
        SYSTEM="retropie"
    elif [ -d "/userdata/system" ]; then
        SYSTEM="batocera"
    elif [ -d "/recalbox/share" ]; then
        SYSTEM="recalbox"
    else
        echo "Unable to auto-detect gaming OS. Please select manually."
        exit 1
    fi
fi

echo "Selected system: $SYSTEM"
TOPIC="system/playing/$SYSTEM"

# Cleanup legacy daemons
pkill -f arcadematrix_daemon.py || true
pkill -f arcadematrix_mqtt.sh || true

if [ "$SYSTEM" = "recalbox" ]; then
    TARGET_DIR="/recalbox/share/userscripts"
    DAEMON_FILE="/recalbox/share/arcadematrix_daemon.py"
    LAUNCHER_FILE="$TARGET_DIR/arcadematrix_launcher(permanent).sh"

    mkdir -p "$TARGET_DIR"
    rm -f "$TARGET_DIR/arcadematrix_mqtt.sh"

    cat << 'PYEOF' > "$DAEMON_FILE"
import subprocess
import time
import os
import json
import socket
import urllib.request

DMD_HOST = "DMD_HOST_IP_PLACEHOLDER"
BROKER = "MQTT_BROKER_IP_PLACEHOLDER"
TOPIC = "MQTT_TOPIC_PLACEHOLDER"

_cached_broker_host = None
_cached_broker_port = 1883
_cached_broker_ts = 0.0
BROKER_CACHE_TTL_SEC = 15.0

def get_default_host():
    if DMD_HOST and "PLACEHOLDER" not in DMD_HOST:
        return DMD_HOST
    return BROKER

def resolve_broker():
    global _cached_broker_host, _cached_broker_port, _cached_broker_ts
    now = time.time()
    if _cached_broker_host and (now - _cached_broker_ts) < BROKER_CACHE_TTL_SEC:
        return _cached_broker_host, _cached_broker_port

    dmd = get_default_host()
    host = dmd
    port = 1883
    for http_port in (80, 8080):
        url = "http://{}:{}/api/mqtt/broker-target".format(dmd, http_port)
        try:
            req = urllib.request.Request(url, headers={"Accept": "application/json"})
            with urllib.request.urlopen(req, timeout=0.8) as resp:
                if resp.status == 200:
                    data = json.loads(resp.read().decode("utf-8", errors="ignore"))
                    cand_host = str(data.get("host") or "").strip()
                    cand_port = int(data.get("port") or 1883)
                    if cand_host and cand_host not in ("127.0.0.1", "localhost", "0.0.0.0"):
                        host = cand_host
                    elif cand_host in ("127.0.0.1", "localhost"):
                        host = dmd
                    if 1 <= cand_port <= 65535:
                        port = cand_port
                    break
        except Exception:
            continue

    _cached_broker_host = host
    _cached_broker_port = port
    _cached_broker_ts = now
    return host, port

def _enc_mqtt_len(length):
    out = bytearray()
    while True:
        b = length % 128
        length //= 128
        if length > 0:
            b |= 0x80
        out.append(b)
        if length == 0:
            break
    return bytes(out)

def publish_mqtt(topic, payload):
    global _cached_broker_ts
    host, port = resolve_broker()
    try:
        res = subprocess.run(
            ["mosquitto_pub", "-h", host, "-p", str(port), "-t", topic, "-m", payload],
            timeout=2,
            check=False,
        )
        if res.returncode == 0:
            return True
    except FileNotFoundError:
        pass
    except Exception:
        _cached_broker_ts = 0.0
        return False

    try:
        cid = "recalbox_es_{}".format(os.getpid()).encode("utf-8")
        c_body = b"\x00\x04MQTT\x04\x02\x00\x3c" + len(cid).to_bytes(2, "big") + cid
        c_pkt = b"\x10" + _enc_mqtt_len(len(c_body)) + c_body
        t_b = topic.encode("utf-8")
        m_b = payload.encode("utf-8")
        p_body = len(t_b).to_bytes(2, "big") + t_b + m_b
        p_pkt = b"\x30" + _enc_mqtt_len(len(p_body)) + p_body
        s = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        s.settimeout(2.0)
        s.connect((host, int(port)))
        s.sendall(c_pkt)
        s.recv(4)
        s.sendall(p_pkt)
        s.sendall(b"\xe0\x00")
        s.close()
        return True
    except Exception:
        _cached_broker_ts = 0.0
        return False

def parse_statefile():
    game, title, system, state = None, None, None, "browsing"
    try:
        with open("/tmp/es_state.inf", "r") as f:
            for line in f:
                if line.startswith("GamePath="):
                    game = line.split("=", 1)[1].strip()
                elif line.startswith("Game="):
                    title = line.split("=", 1)[1].strip()
                elif line.startswith("SystemId="):
                    system = line.split("=", 1)[1].strip()
                elif line.startswith("State="):
                    state = line.split("=", 1)[1].strip()
    except Exception:
        pass
    return game, title, system, state

def clean_system_name(s):
    if not s:
        return ""
    s_clean = str(s).strip()
    s_lower = s_clean.lower().replace("_", " ").replace("-", " ")
    prefixes = [
        "arcade manufacturer ",
        "arcade system ",
        "arcade genre ",
        "arcade collection ",
        "manufacturer ",
        "system ",
        "genre ",
        "collection ",
    ]
    for p in prefixes:
        if s_lower.startswith(p):
            remainder = s_clean[len(p):]
            if remainder.startswith("_") or remainder.startswith("-"):
                remainder = remainder[1:]
            return remainder.strip()
    return s_clean

_VIRTUAL_SYSTEMS = {
    "favorites", "favourite", "favourites", "fav", "favs",
    "all", "allgames", "lastplayed", "recent", "recentlyplayed",
    "neverplayed", "multiplayer", "2players", "3players", "4players",
    "retroachievements", "lightgun", "vertical", "tate", "shmups",
    "fighting", "beatemup", "platform", "puzzle", "racing", "rpg", "sports",
}

def is_virtual_system(sys_name):
    if not sys_name:
        return True
    low = sys_name.strip().lower()
    if not low:
        return True
    if low.startswith(("auto-", "auto_", "custom-", "custom_", "collection")):
        return True
    compact = "".join(ch for ch in low if ch.isalnum())
    return compact in _VIRTUAL_SYSTEMS

def extract_real_system(sys_name, rom_path):
    if not is_virtual_system(sys_name) or not rom_path:
        return sys_name
    norm = rom_path.replace("\\", "/")
    idx = norm.lower().find("/roms/")
    if idx >= 0:
        rest = norm[idx + 6:].lstrip("/")
        parts = rest.split("/", 1)
        if len(parts) == 2 and parts[0] and not is_virtual_system(parts[0]):
            return clean_system_name(parts[0])
    return sys_name

def main():
    import sys
    lock_socket = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    try:
        lock_socket.bind(("127.0.0.1", 49132))
    except socket.error:
        print("Daemon is already running, exiting...")
        sys.exit(1)
        
    time.sleep(3)
    last_state_key = None
    last_sent_key = None
    pending_since = 0.0
    next_retry_at = 0.0

    while True:
        try:
            rom_path, game_title, system, state = parse_statefile()
            if state != "stopped" and not system and not rom_path:
                time.sleep(0.06)
                continue

            system = clean_system_name(system)

            if state == "stopped":
                current_key = (None, None, None, "stopped")
            else:
                is_system = True
                if rom_path and not os.path.isdir(rom_path):
                    is_system = False
                
                if is_system:
                    current_key = (None, None, system, "browsing")
                else:
                    resolved_sys = extract_real_system(system, rom_path)
                    current_key = (rom_path, game_title, resolved_sys, state)

            now = time.time()
            if current_key != last_state_key:
                last_state_key = current_key
                pending_since = now
                next_retry_at = 0.0

            debounce_sec = 0.0 if current_key[3] in ("playing", "stopped") else 0.08
            if (now - pending_since) >= debounce_sec and current_key != last_sent_key and now >= next_retry_at:
                if current_key[3] == "stopped":
                    msg = '{"status": "stopped"}'
                elif current_key[0] is None:
                    msg = json.dumps({"status": "browsing", "system": str(current_key[2]), "type": "system"})
                else:
                    gbase = os.path.splitext(os.path.basename(current_key[0]))[0]
                    gbase = clean_system_name(gbase)
                    payload_obj = {
                        "status": current_key[3],
                        "game": gbase,
                        "system": str(current_key[2]),
                        "rom_path": str(current_key[0]),
                    }
                    if current_key[1]:
                        tclean = clean_system_name(current_key[1])
                        if tclean and tclean.lower() != gbase.lower():
                            payload_obj["title"] = tclean
                    msg = json.dumps(payload_obj)

                if publish_mqtt(TOPIC, msg):
                    last_sent_key = current_key
                else:
                    next_retry_at = time.time() + 1.0
        except Exception as e:
            print("Error: " + str(e), flush=True)

        time.sleep(0.06)

if __name__ == "__main__":
    main()
PYEOF

    sed -i "s/DMD_HOST_IP_PLACEHOLDER/$DMD_HOST/g" "$DAEMON_FILE"
    sed -i "s/MQTT_BROKER_IP_PLACEHOLDER/$DMD_HOST/g" "$DAEMON_FILE"
    sed -i "s|MQTT_TOPIC_PLACEHOLDER|$TOPIC|g" "$DAEMON_FILE"

    cat << 'SHEOF' > "$LAUNCHER_FILE"
#!/bin/sh
if [ -z "$1" ] || [ "$1" = "-action" -a "$2" = "start" ]; then
    pkill -f arcadematrix_daemon.py || true
    python3 /recalbox/share/arcadematrix_daemon.py > /recalbox/share/userscripts/daemon.log 2>&1 &
fi
SHEOF
    chmod +x "$LAUNCHER_FILE"

elif [ "$SYSTEM" = "batocera" ]; then
    TARGET_DIR="/userdata/system/scripts"
    HOOK_FILE="$TARGET_DIR/arcadematrix_mqtt.sh"

    # Clean up any legacy daemons or broken shims
    pkill -f arcadematrix_daemon.py 2>/dev/null || true
    pkill -f arcadematrix_mqtt.sh 2>/dev/null || true
    rm -f /userdata/system/arcadematrix_daemon.py "$TARGET_DIR/arcadematrix_hook.sh" "$TARGET_DIR/arcadematrix_mqtt.sh"
    rm -rf "$TARGET_DIR/game-selected" "$TARGET_DIR/game-start" "$TARGET_DIR/game-end" "$TARGET_DIR/system-selected"
    rm -rf /userdata/system/configs/emulationstation/scripts/game-selected /userdata/system/configs/emulationstation/scripts/game-start /userdata/system/configs/emulationstation/scripts/game-end /userdata/system/configs/emulationstation/scripts/system-selected
    if [ -f /userdata/system/custom.sh ]; then
        sed -i '/arcadematrix_daemon.py/d' /userdata/system/custom.sh
    fi

    mkdir -p "$TARGET_DIR"

    cat << 'SHEOF' > "$HOOK_FILE"
#!/bin/sh
DMD_HOST="DMD_HOST_IP_PLACEHOLDER"
BROKER="MQTT_BROKER_IP_PLACEHOLDER"
TOPIC="system/playing/batocera"
LOG_FILE="/userdata/system/scripts/daemon.log"
DEBOUNCE_TOKEN_FILE="/tmp/arcadematrix_debounce_token"
MQTT_PUB_PID_FILE="/tmp/arcadematrix_mqtt_pub.pid"
BROKER_CACHE_FILE="/tmp/arcadematrix_broker_target.cache"

resolve_broker_target() {
    _DMD="$DMD_HOST"
    if [ -z "$_DMD" ] || echo "$_DMD" | grep -q 'PLACEHOLDER'; then
        _DMD="$BROKER"
    fi
    BROKER_HOST="$_DMD"
    BROKER_PORT="1883"

    NOW=$(date +%s 2>/dev/null || echo 0)
    if [ -f "$BROKER_CACHE_FILE" ]; then
        C_TS=$(awk 'NR==1{print $1}' "$BROKER_CACHE_FILE" 2>/dev/null)
        C_HOST=$(awk 'NR==1{print $2}' "$BROKER_CACHE_FILE" 2>/dev/null)
        C_PORT=$(awk 'NR==1{print $3}' "$BROKER_CACHE_FILE" 2>/dev/null)
        if [ -n "$C_TS" ] && [ -n "$C_HOST" ] && [ $((NOW - C_TS)) -lt 15 ] 2>/dev/null; then
            BROKER_HOST="$C_HOST"
            BROKER_PORT="${C_PORT:-1883}"
            return 0
        fi
    fi

    RESP=""
    for HPORT in 80 8080; do
        if command -v curl >/dev/null 2>&1; then
            RESP=$(curl -s -m 1 "http://${_DMD}:${HPORT}/api/mqtt/broker-target" 2>/dev/null)
        elif command -v wget >/dev/null 2>&1; then
            RESP=$(wget -q -T 1 -O - "http://${_DMD}:${HPORT}/api/mqtt/broker-target" 2>/dev/null)
        fi
        if echo "$RESP" | grep -q '"host"'; then
            break
        fi
        RESP=""
    done

    if [ -n "$RESP" ]; then
        P_HOST=$(echo "$RESP" | sed -n 's/.*"host"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p')
        P_PORT=$(echo "$RESP" | sed -n 's/.*"port"[[:space:]]*:[[:space:]]*\([0-9][0-9]*\).*/\1/p')
        if [ -n "$P_HOST" ] && [ "$P_HOST" != "127.0.0.1" ] && [ "$P_HOST" != "localhost" ] && [ "$P_HOST" != "0.0.0.0" ]; then
            BROKER_HOST="$P_HOST"
        fi
        if [ -n "$P_PORT" ]; then
            BROKER_PORT="$P_PORT"
        fi
    fi
    echo "$NOW $BROKER_HOST $BROKER_PORT" > "$BROKER_CACHE_FILE" 2>/dev/null || true
}

send_mqtt() {
    _PAYLOAD="$1"
    resolve_broker_target

    # Terminate any previously running publication to avoid concurrent socket accumulation
    if [ -f "$MQTT_PUB_PID_FILE" ]; then
        OLD_PID=$(cat "$MQTT_PUB_PID_FILE" 2>/dev/null)
        if [ -n "$OLD_PID" ]; then
            kill "$OLD_PID" 2>/dev/null || true
        fi
        rm -f "$MQTT_PUB_PID_FILE"
    fi

    if command -v mosquitto_pub >/dev/null 2>&1; then
        mosquitto_pub -h "$BROKER_HOST" -p "$BROKER_PORT" -t "$TOPIC" -i "batocera_es_$$" -m "$_PAYLOAD" >> "$LOG_FILE" 2>&1 &
        echo $! > "$MQTT_PUB_PID_FILE"
        return 0
    fi
    for p in /usr/bin/mosquitto_pub /usr/local/bin/mosquitto_pub /bin/mosquitto_pub; do
        if [ -x "$p" ]; then
            "$p" -h "$BROKER_HOST" -p "$BROKER_PORT" -t "$TOPIC" -i "batocera_es_$$" -m "$_PAYLOAD" >> "$LOG_FILE" 2>&1 &
            echo $! > "$MQTT_PUB_PID_FILE"
            return 0
        fi
    done
    PYTHON_BIN=""
    if command -v python3 >/dev/null 2>&1; then
        PYTHON_BIN="python3"
    elif command -v python >/dev/null 2>&1; then
        PYTHON_BIN="python"
    elif [ -x /usr/bin/python3 ]; then
        PYTHON_BIN="/usr/bin/python3"
    fi
    if [ -n "$PYTHON_BIN" ]; then
        "$PYTHON_BIN" -c "
import sys, socket, os, time
broker, port, topic, payload = sys.argv[1], int(sys.argv[2]), sys.argv[3], sys.argv[4]
def enc(l):
    r = bytearray()
    while True:
        b = l % 128
        l //= 128
        if l > 0: b |= 0x80
        r.append(b)
        if l == 0: break
    return bytes(r)
try:
    cid = f'batocera_es_{os.getpid()}'.encode('utf-8')
    c_body = b'\x00\x04MQTT\x04\x02\x00\x3c' + len(cid).to_bytes(2, 'big') + cid
    c_pkt = b'\x10' + enc(len(c_body)) + c_body
    t_b = topic.encode('utf-8')
    m_b = payload.encode('utf-8')
    p_body = len(t_b).to_bytes(2, 'big') + t_b + m_b
    p_pkt = b'\x30' + enc(len(p_body)) + p_body
    s = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    s.settimeout(2.0)
    s.connect((broker, port))
    s.sendall(c_pkt)
    s.recv(4)
    s.sendall(p_pkt)
    s.sendall(b'\xe0\x00')
    s.close()
except Exception as e:
    print(f'MQTT Error: {e}', file=sys.stderr)
" "$BROKER_HOST" "$BROKER_PORT" "$TOPIC" "$_PAYLOAD" >> "$LOG_FILE" 2>&1 &
        echo $! > "$MQTT_PUB_PID_FILE"
        return 0
    fi
    echo "$(date '+%Y-%m-%d %H:%M:%S') [arcadematrix] ERROR: Neither mosquitto_pub nor python3 found" >> "$LOG_FILE"
    return 1
}

send_mqtt_debounced() {
    _PAYLOAD="$1"
    TOKEN="$(date +%s%N 2>/dev/null || date +%s)_$$"
    echo "$TOKEN" > "$DEBOUNCE_TOKEN_FILE"
    (
        sleep 0.08
        CURRENT_TOKEN="$(cat "$DEBOUNCE_TOKEN_FILE" 2>/dev/null)"
        if [ "$CURRENT_TOKEN" = "$TOKEN" ]; then
            rm -f "$DEBOUNCE_TOKEN_FILE"
            send_mqtt "$_PAYLOAD"
        fi
    ) &
}

clean_name() {
    echo "$1" | sed -E \
        -e 's/^[Aa]rcade [Mm]anufacturer //' \
        -e 's/^[Aa]rcade [Ss]ystem //' \
        -e 's/^[Aa]rcade [Gg]enre //' \
        -e 's/^[Aa]rcade [Cc]ollection //' \
        -e 's/^[Mm]anufacturer //' \
        -e 's/^[Ss]ystem //' \
        -e 's/^[Gg]enre //' \
        -e 's/^[Cc]ollection //' \
        -e 's/"//g' | sed -E 's/^[_-]//' | sed 's/^[[:space:]]*//;s/[[:space:]]*$//'
}

is_virtual_sys() {
    _low=$(echo "$1" | tr '[:upper:]' '[:lower:]' | sed 's/^[[:space:]]*//;s/[[:space:]]*$//')
    case "$_low" in
        ""|favorites|favourite|favourites|fav|favs|all|allgames|all_games|lastplayed|recent|recentlyplayed|neverplayed|multiplayer|2players|3players|4players|retroachievements|lightgun|vertical|tate|auto-*|auto_*|custom-*|custom_*|collection*)
            return 0
            ;;
        *)
            return 1
            ;;
    esac
}

extract_system() {
    _sys="$1"
    _rom="$2"
    _base="$3"
    if [ -z "$_sys" ] || [ "$_sys" = "$_base" ] || [ "$_sys" = "$_rom" ] || is_virtual_sys "$_sys" || echo "$_sys" | grep -qE '/|\.'; then
        if echo "$_rom" | grep -q '/roms/'; then
            _cand=$(echo "$_rom" | sed -E 's|.*/roms/([^/]+)/.*|\1|')
            if [ -n "$_cand" ] && ! is_virtual_sys "$_cand"; then
                echo "$_cand"
                return
            fi
        elif [ -n "$_rom" ] && ! is_virtual_sys "$_sys"; then
            basename "$(dirname "$_rom")"
            return
        fi
        echo "$_sys"
    else
        echo "$_sys"
    fi
}

EVENT="$1"
shift

if [ -z "$EVENT" ] || [ ! -z "${EVENT##game*}" -a ! -z "${EVENT##system*}" ]; then
    PARENT_DIR="$(basename "$(dirname "$0")")"
    case "$PARENT_DIR" in
        game-selected|system-selected|game-start|game-end)
            exec /userdata/system/scripts/arcadematrix_mqtt.sh "$PARENT_DIR" "$EVENT" "$@"
            ;;
    esac
fi

case "$EVENT" in
    gameStart)
        rm -f "$DEBOUNCE_TOKEN_FILE"
        SYS_NAME="$1"
        if [ -n "$4" ]; then
            ROM_PATH="$4"
        elif [ -n "$2" ] && echo "$2" | grep -qE '/|\.'; then
            ROM_PATH="$2"
        elif [ -n "$1" ] && echo "$1" | grep -qE '/|\.'; then
            ROM_PATH="$1"
            SYS_NAME="$2"
        else
            ROM_PATH="$1"
        fi
        GAME_BASENAME=$(basename "$ROM_PATH" | sed 's/\.[^.]*$//')
        SYS_NAME=$(extract_system "$SYS_NAME" "$ROM_PATH" "$GAME_BASENAME")
        GAME_CLEAN=$(clean_name "$GAME_BASENAME")
        SYS_CLEAN=$(clean_name "$SYS_NAME")
        TITLE_CLEAN=$(clean_name "$5")
        if [ -n "$TITLE_CLEAN" ] && [ "$TITLE_CLEAN" != "$GAME_CLEAN" ]; then
            PAYLOAD="{\"status\": \"playing\", \"game\": \"$GAME_CLEAN\", \"title\": \"$TITLE_CLEAN\", \"system\": \"$SYS_CLEAN\"}"
        else
            PAYLOAD="{\"status\": \"playing\", \"game\": \"$GAME_CLEAN\", \"system\": \"$SYS_CLEAN\"}"
        fi
        echo "$(date '+%Y-%m-%d %H:%M:%S') [arcadematrix] Event: gameStart | Rom: $ROM_PATH | Sys: $SYS_NAME | Sent: $PAYLOAD" >> "$LOG_FILE"
        send_mqtt "$PAYLOAD"
        ;;

    gameStop)
        rm -f "$DEBOUNCE_TOKEN_FILE"
        PAYLOAD="{\"status\": \"stopped\"}"
        echo "$(date '+%Y-%m-%d %H:%M:%S') [arcadematrix] Event: gameStop | Sent: $PAYLOAD" >> "$LOG_FILE"
        send_mqtt "$PAYLOAD"
        ;;

    game-selected|gameSelected)
        SYS_NAME="$1"
        ROM_PATH="$2"
        TITLE="$3"
        if echo "$1" | grep -qE '/|\.'; then
            ROM_PATH="$1"
            SYS_NAME="$2"
            TITLE="$3"
        fi
        if [ -n "$ROM_PATH" ]; then
            GAME_BASENAME=$(basename "$ROM_PATH" | sed 's/\.[^.]*$//')
            GAME_CLEAN=$(clean_name "$GAME_BASENAME")
        elif [ -n "$TITLE" ]; then
            GAME_BASENAME=""
            GAME_CLEAN=$(clean_name "$TITLE")
        else
            GAME_BASENAME=""
            GAME_CLEAN=""
        fi
        SYS_NAME=$(extract_system "$SYS_NAME" "$ROM_PATH" "$GAME_BASENAME")
        SYS_CLEAN=$(clean_name "$SYS_NAME")
        TITLE_CLEAN=$(clean_name "$TITLE")
        if [ -n "$TITLE_CLEAN" ] && [ "$TITLE_CLEAN" != "$GAME_CLEAN" ]; then
            PAYLOAD="{\"status\": \"browsing\", \"game\": \"$GAME_CLEAN\", \"title\": \"$TITLE_CLEAN\", \"system\": \"$SYS_CLEAN\"}"
        else
            PAYLOAD="{\"status\": \"browsing\", \"game\": \"$GAME_CLEAN\", \"system\": \"$SYS_CLEAN\"}"
        fi
        echo "$(date '+%Y-%m-%d %H:%M:%S') [arcadematrix] Event: game-selected | Rom: $ROM_PATH | Sys: $SYS_NAME | Title: $TITLE | Sent: $PAYLOAD" >> "$LOG_FILE"
        send_mqtt_debounced "$PAYLOAD"
        ;;

    system-selected|systemSelected)
        SYS_CLEAN=$(clean_name "$1")
        PAYLOAD="{\"status\": \"browsing\", \"system\": \"$SYS_CLEAN\", \"type\": \"system\"}"
        echo "$(date '+%Y-%m-%d %H:%M:%S') [arcadematrix] Event: system-selected | Sys: $1 | Sent: $PAYLOAD" >> "$LOG_FILE"
        send_mqtt_debounced "$PAYLOAD"
        ;;

    game-start)
        rm -f "$DEBOUNCE_TOKEN_FILE"
        SYS_NAME="$1"
        ROM_PATH="$2"
        TITLE="$3"
        if echo "$1" | grep -qE '/|\.'; then
            ROM_PATH="$1"
            SYS_NAME="$2"
            TITLE="$3"
        fi
        if [ -n "$ROM_PATH" ]; then
            GAME_BASENAME=$(basename "$ROM_PATH" | sed 's/\.[^.]*$//')
            GAME_CLEAN=$(clean_name "$GAME_BASENAME")
        elif [ -n "$TITLE" ]; then
            GAME_BASENAME=""
            GAME_CLEAN=$(clean_name "$TITLE")
        else
            GAME_BASENAME=""
            GAME_CLEAN=""
        fi
        SYS_NAME=$(extract_system "$SYS_NAME" "$ROM_PATH" "$GAME_BASENAME")
        SYS_CLEAN=$(clean_name "$SYS_NAME")
        TITLE_CLEAN=$(clean_name "$TITLE")
        if [ -n "$TITLE_CLEAN" ] && [ "$TITLE_CLEAN" != "$GAME_CLEAN" ]; then
            PAYLOAD="{\"status\": \"playing\", \"game\": \"$GAME_CLEAN\", \"title\": \"$TITLE_CLEAN\", \"system\": \"$SYS_CLEAN\"}"
        else
            PAYLOAD="{\"status\": \"playing\", \"game\": \"$GAME_CLEAN\", \"system\": \"$SYS_CLEAN\"}"
        fi
        echo "$(date '+%Y-%m-%d %H:%M:%S') [arcadematrix] Event: game-start | Rom: $ROM_PATH | Sys: $SYS_NAME | Title: $TITLE | Sent: $PAYLOAD" >> "$LOG_FILE"
        send_mqtt "$PAYLOAD"
        ;;

    game-end)
        rm -f "$DEBOUNCE_TOKEN_FILE"
        PAYLOAD="{\"status\": \"stopped\"}"
        echo "$(date '+%Y-%m-%d %H:%M:%S') [arcadematrix] Event: game-end | Sent: $PAYLOAD" >> "$LOG_FILE"
        send_mqtt "$PAYLOAD"
        ;;

    *)
        echo "$(date '+%Y-%m-%d %H:%M:%S') [arcadematrix] Unhandled Event: $EVENT | Args: $*" >> "$LOG_FILE"
        ;;
esac
SHEOF
    sed -i "s/DMD_HOST_IP_PLACEHOLDER/$DMD_HOST/g" "$HOOK_FILE"
    sed -i "s/MQTT_BROKER_IP_PLACEHOLDER/$DMD_HOST/g" "$HOOK_FILE"
    chmod 755 "$HOOK_FILE"

    for evt in game-selected system-selected game-start game-end; do
        dir="/userdata/system/configs/emulationstation/scripts/$evt"
        mkdir -p "$dir"
        cat << EOFEVT > "$dir/arcadematrix_mqtt.sh"
#!/bin/sh
/userdata/system/scripts/arcadematrix_mqtt.sh "$evt" "\$@"
EOFEVT
        chmod 755 "$dir/arcadematrix_mqtt.sh"
    done
    chmod -R 755 /userdata/system/configs/emulationstation/scripts
    echo "Batocera one-shot event hooks successfully installed into $HOOK_FILE and ES scripts"

elif [ "$SYSTEM" = "retropie" ]; then
    DAEMON_FILE="/opt/retropie/configs/all/arcadematrix_daemon.py"
    mkdir -p /opt/retropie/configs/all

    if ! command -v mosquitto_pub >/dev/null 2>&1; then
        echo "Installing mosquitto-clients for RetroPie..."
        sudo apt-get update && sudo apt-get install -y mosquitto-clients || true
    fi

    cat << 'PYEOF' > "$DAEMON_FILE"
import subprocess
import time
import os
import json
import socket
import urllib.request

DMD_HOST = "DMD_HOST_IP_PLACEHOLDER"
BROKER = "MQTT_BROKER_IP_PLACEHOLDER"
TOPIC = "MQTT_TOPIC_PLACEHOLDER"

_cached_broker_host = None
_cached_broker_port = 1883
_cached_broker_ts = 0.0
BROKER_CACHE_TTL_SEC = 15.0

def get_default_host():
    if DMD_HOST and "PLACEHOLDER" not in DMD_HOST:
        return DMD_HOST
    return BROKER

def resolve_broker():
    global _cached_broker_host, _cached_broker_port, _cached_broker_ts
    now = time.time()
    if _cached_broker_host and (now - _cached_broker_ts) < BROKER_CACHE_TTL_SEC:
        return _cached_broker_host, _cached_broker_port

    dmd = get_default_host()
    host = dmd
    port = 1883
    for http_port in (80, 8080):
        url = "http://{}:{}/api/mqtt/broker-target".format(dmd, http_port)
        try:
            req = urllib.request.Request(url, headers={"Accept": "application/json"})
            with urllib.request.urlopen(req, timeout=0.8) as resp:
                if resp.status == 200:
                    data = json.loads(resp.read().decode("utf-8", errors="ignore"))
                    cand_host = str(data.get("host") or "").strip()
                    cand_port = int(data.get("port") or 1883)
                    if cand_host and cand_host not in ("127.0.0.1", "localhost", "0.0.0.0"):
                        host = cand_host
                    elif cand_host in ("127.0.0.1", "localhost"):
                        host = dmd
                    if 1 <= cand_port <= 65535:
                        port = cand_port
                    break
        except Exception:
            continue

    _cached_broker_host = host
    _cached_broker_port = port
    _cached_broker_ts = now
    return host, port

def _enc_mqtt_len(length):
    out = bytearray()
    while True:
        b = length % 128
        length //= 128
        if length > 0:
            b |= 0x80
        out.append(b)
        if length == 0:
            break
    return bytes(out)

def publish_mqtt(topic, payload):
    global _cached_broker_ts
    host, port = resolve_broker()
    try:
        res = subprocess.run(
            ["mosquitto_pub", "-h", host, "-p", str(port), "-t", topic, "-m", payload],
            timeout=2,
            check=False,
        )
        if res.returncode == 0:
            return True
    except FileNotFoundError:
        pass
    except Exception:
        _cached_broker_ts = 0.0
        return False

    try:
        cid = "recalbox_es_{}".format(os.getpid()).encode("utf-8")
        c_body = b"\x00\x04MQTT\x04\x02\x00\x3c" + len(cid).to_bytes(2, "big") + cid
        c_pkt = b"\x10" + _enc_mqtt_len(len(c_body)) + c_body
        t_b = topic.encode("utf-8")
        m_b = payload.encode("utf-8")
        p_body = len(t_b).to_bytes(2, "big") + t_b + m_b
        p_pkt = b"\x30" + _enc_mqtt_len(len(p_body)) + p_body
        s = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        s.settimeout(2.0)
        s.connect((host, int(port)))
        s.sendall(c_pkt)
        s.recv(4)
        s.sendall(p_pkt)
        s.sendall(b"\xe0\x00")
        s.close()
        return True
    except Exception:
        _cached_broker_ts = 0.0
        return False

def parse_statefile():
    game, title, system, state = None, None, None, "browsing"
    try:
        with open("/tmp/es_state.inf", "r") as f:
            for line in f:
                if line.startswith("GamePath="):
                    game = line.split("=", 1)[1].strip()
                elif line.startswith("Game="):
                    title = line.split("=", 1)[1].strip()
                elif line.startswith("SystemId="):
                    system = line.split("=", 1)[1].strip()
                elif line.startswith("State="):
                    state = line.split("=", 1)[1].strip()
    except Exception:
        pass
    return game, title, system, state

def clean_system_name(s):
    if not s:
        return ""
    s_clean = str(s).strip()
    s_lower = s_clean.lower().replace("_", " ").replace("-", " ")
    prefixes = [
        "arcade manufacturer ",
        "arcade system ",
        "arcade genre ",
        "arcade collection ",
        "manufacturer ",
        "system ",
        "genre ",
        "collection ",
    ]
    for p in prefixes:
        if s_lower.startswith(p):
            remainder = s_clean[len(p):]
            if remainder.startswith("_") or remainder.startswith("-"):
                remainder = remainder[1:]
            return remainder.strip()
    return s_clean

_VIRTUAL_SYSTEMS = {
    "favorites", "favourite", "favourites", "fav", "favs",
    "all", "allgames", "lastplayed", "recent", "recentlyplayed",
    "neverplayed", "multiplayer", "2players", "3players", "4players",
    "retroachievements", "lightgun", "vertical", "tate", "shmups",
    "fighting", "beatemup", "platform", "puzzle", "racing", "rpg", "sports",
}

def is_virtual_system(sys_name):
    if not sys_name:
        return True
    low = sys_name.strip().lower()
    if not low:
        return True
    if low.startswith(("auto-", "auto_", "custom-", "custom_", "collection")):
        return True
    compact = "".join(ch for ch in low if ch.isalnum())
    return compact in _VIRTUAL_SYSTEMS

def extract_real_system(sys_name, rom_path):
    if not is_virtual_system(sys_name) or not rom_path:
        return sys_name
    norm = rom_path.replace("\\", "/")
    idx = norm.lower().find("/roms/")
    if idx >= 0:
        rest = norm[idx + 6:].lstrip("/")
        parts = rest.split("/", 1)
        if len(parts) == 2 and parts[0] and not is_virtual_system(parts[0]):
            return clean_system_name(parts[0])
    return sys_name

def main():
    import sys
    lock_socket = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    try:
        lock_socket.bind(("127.0.0.1", 49132))
    except socket.error:
        print("Daemon is already running, exiting...")
        sys.exit(1)
        
    time.sleep(3)
    last_state_key = None
    last_sent_key = None
    pending_since = 0.0
    next_retry_at = 0.0

    while True:
        try:
            rom_path, game_title, system, state = parse_statefile()
            if state != "stopped" and not system and not rom_path:
                time.sleep(0.06)
                continue

            system = clean_system_name(system)

            if state == "stopped":
                current_key = (None, None, None, "stopped")
            else:
                is_system = True
                if rom_path and not os.path.isdir(rom_path):
                    is_system = False
                
                if is_system:
                    current_key = (None, None, system, "browsing")
                else:
                    resolved_sys = extract_real_system(system, rom_path)
                    current_key = (rom_path, game_title, resolved_sys, state)

            now = time.time()
            if current_key != last_state_key:
                last_state_key = current_key
                pending_since = now
                next_retry_at = 0.0

            debounce_sec = 0.0 if current_key[3] in ("playing", "stopped") else 0.08
            if (now - pending_since) >= debounce_sec and current_key != last_sent_key and now >= next_retry_at:
                if current_key[3] == "stopped":
                    msg = '{"status": "stopped"}'
                elif current_key[0] is None:
                    msg = json.dumps({"status": "browsing", "system": str(current_key[2]), "type": "system"})
                else:
                    gbase = os.path.splitext(os.path.basename(current_key[0]))[0]
                    gbase = clean_system_name(gbase)
                    payload_obj = {
                        "status": current_key[3],
                        "game": gbase,
                        "system": str(current_key[2]),
                        "rom_path": str(current_key[0]),
                    }
                    if current_key[1]:
                        tclean = clean_system_name(current_key[1])
                        if tclean and tclean.lower() != gbase.lower():
                            payload_obj["title"] = tclean
                    msg = json.dumps(payload_obj)

                if publish_mqtt(TOPIC, msg):
                    last_sent_key = current_key
                else:
                    next_retry_at = time.time() + 1.0
        except Exception as e:
            print("Error: " + str(e), flush=True)

        time.sleep(0.06)

if __name__ == "__main__":
    main()
PYEOF

    sed -i "s/DMD_HOST_IP_PLACEHOLDER/$DMD_HOST/g" "$DAEMON_FILE"
    sed -i "s/MQTT_BROKER_IP_PLACEHOLDER/$DMD_HOST/g" "$DAEMON_FILE"
    sed -i "s|MQTT_TOPIC_PLACEHOLDER|$TOPIC|g" "$DAEMON_FILE"
    chmod +x "$DAEMON_FILE"

    touch /opt/retropie/configs/all/runcommand-onstart.sh
    if ! grep -q 'ArcadeMatrix Runcommand Hook' /opt/retropie/configs/all/runcommand-onstart.sh; then
        cat >> /opt/retropie/configs/all/runcommand-onstart.sh << 'EOF'
# ArcadeMatrix Runcommand Hook
cat > /tmp/es_state.inf << STATEEOF
SystemId=$1
GamePath=$3
State=playing
STATEEOF
EOF
    fi
    chmod +x /opt/retropie/configs/all/runcommand-onstart.sh

    touch /opt/retropie/configs/all/runcommand-onend.sh
    if ! grep -q 'ArcadeMatrix Runcommand Hook' /opt/retropie/configs/all/runcommand-onend.sh; then
        cat >> /opt/retropie/configs/all/runcommand-onend.sh << 'EOF'
# ArcadeMatrix Runcommand Hook
cat > /tmp/es_state.inf << STATEEOF
SystemId=
GamePath=
State=stopped
STATEEOF
EOF
    fi
    chmod +x /opt/retropie/configs/all/runcommand-onend.sh

    if [ -f /opt/retropie/configs/all/autostart.sh ] && ! grep -q 'arcadematrix_daemon.py' /opt/retropie/configs/all/autostart.sh; then
        sed -i '/emulationstation/i python3 /opt/retropie/configs/all/arcadematrix_daemon.py > /opt/retropie/configs/all/daemon.log 2>&1 &' /opt/retropie/configs/all/autostart.sh
    fi

    nohup python3 /opt/retropie/configs/all/arcadematrix_daemon.py > /opt/retropie/configs/all/daemon.log 2>&1 &

elif [ "$SYSTEM" = "mister" ]; then
    SRC_TOOL_DIR=""
    if [ -f "$SCRIPT_DIR/arcadematrix_daemon.py" ]; then
        SRC_TOOL_DIR="$SCRIPT_DIR"
    elif [ -f "$SCRIPT_DIR/recalbox_daemon/arcadematrix_daemon.py" ]; then
        SRC_TOOL_DIR="$SCRIPT_DIR/recalbox_daemon"
    else
        echo "Error: Companion scripts (arcadematrix_daemon.py) not found next to this script." >&2
        echo "Extract the full ArcadeMatrix-tools.zip folder or run install.sh / install.ps1 from your PC/Mac." >&2
        exit 1
    fi

    TARGET_DIR="/media/fat/Scripts/.arcadematrix"
    [ -f "$TARGET_DIR/arcadematrix_launcher.sh" ] && sh "$TARGET_DIR/arcadematrix_launcher.sh" stop >/dev/null 2>&1 || true
    mkdir -p "$TARGET_DIR" /media/fat/linux

    python3 - "$SRC_TOOL_DIR" "$TARGET_DIR" "$DMD_HOST" "$TOPIC" << 'PYEOF'
import os, sys
src_dir, dst_dir, dmd_ip, topic = sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4]
for src_name, dst_name in (
    ("arcadematrix_daemon.py", "arcadematrix_daemon.py"),
    ("arcadematrix_companion_sync.py", "arcadematrix_companion_sync.py"),
    ("arcadematrix_launcher(permanent).sh", "arcadematrix_launcher.sh"),
):
    with open(os.path.join(src_dir, src_name), "rb") as rf:
        txt = rf.read().decode("utf-8").replace("\r\n", "\n").replace("\r", "\n")
    txt = txt.replace("{{DMD_HOST}}", dmd_ip).replace("{{BROKER}}", dmd_ip).replace("{{TOPIC}}", topic)
    out_p = os.path.join(dst_dir, dst_name)
    with open(out_p, "wb") as wf:
        wf.write(txt.encode("utf-8"))
    os.chmod(out_p, 0o755)
PYEOF

    python3 "$TARGET_DIR/arcadematrix_daemon.py" --setup-mister
    rm -f /tmp/arcadematrix_daemon.stop
    : > /tmp/arcadematrix_daemon.log
    sh "$TARGET_DIR/arcadematrix_launcher.sh" start
fi

echo
echo "=============================================================================="
echo "SUCCESS! ArcadeMatrix daemon installed for $SYSTEM on topic $TOPIC."
if [ "$SYSTEM" != "retropie" ] && [ "$SYSTEM" != "mister" ]; then
    echo "A system reboot is required. Run 'reboot' to apply."
else
    echo "The daemon is now running in the background (no reboot required)!"
fi
echo "=============================================================================="
