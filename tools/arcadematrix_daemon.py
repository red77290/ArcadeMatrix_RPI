"""
ArcadeMatrix Recalbox / RetroPie event daemon (lightweight, zero image processing).

Runs directly ON the gaming console (not the ESP32/RPi). Watches EmulationStation's
/tmp/es_state.inf state file and publishes a compact JSON event over a persistent MQTT TCP
connection whenever the selected system or selected/playing game changes:

    {"status": "browsing", "system": "<SystemId>", "type": "system"}
    {"status": "browsing"|"playing", "game": "<rom basename>", "system": "<SystemId>", ...}
    {"status": "stopped"}

Instead of hardcoding an MQTT broker IP at installation time, this daemon stores the DMD's own IP
(`DMD_HOST = "{{DMD_HOST}}"`) and dynamically resolves the active MQTT broker endpoint by querying
`GET http://<DMD_HOST>/api/mqtt/broker-target` (ports 80 and 8080, cached for 15s, falling back to
`<DMD_HOST>:1883` if unreachable). This allows seamless dynamic switching between the DMD's local
broker and a companion DMD Media Showcase broker with zero console reconfiguration.
"""
import errno
import json
import os
import signal
import socket
import struct
import subprocess
import sys
import time

try:
    import fcntl
except ImportError:
    fcntl = None

DMD_HOST = "{{DMD_HOST}}"
TOPIC = "{{TOPIC}}"
BROKER_CACHE_TTL_SEC = 15.0

PID_FILE = "/tmp/arcadematrix_daemon.pid"
LOCK_FILE = "/tmp/arcadematrix_daemon.lock"
STOP_FILE = "/tmp/arcadematrix_daemon.stop"
DEFAULT_RECALBOX_LOG = "/recalbox/share/userscripts/daemon.log"
MAX_LOG_BYTES = 65536

_log_file_path = None
_cached_broker_host = None
_cached_broker_port = 1883
_cached_broker_ts = 0.0
_preferred_http_port = None


def log_msg(msg):
    line = f"[{time.strftime('%H:%M:%S')}] {msg}\n"
    if _log_file_path:
        try:
            try:
                if os.path.getsize(_log_file_path) > MAX_LOG_BYTES:
                    with open(_log_file_path, "rb") as rf:
                        rf.seek(-MAX_LOG_BYTES // 2, os.SEEK_END)
                        tail = rf.read()
                    nl = tail.find(b"\n")
                    if nl >= 0:
                        tail = tail[nl + 1:]
                    with open(_log_file_path, "wb") as wf:
                        wf.write(tail)
            except Exception:
                pass
            with open(_log_file_path, "a", encoding="utf-8", errors="ignore") as f:
                f.write(line)
            return
        except Exception:
            pass
    try:
        sys.stdout.write(line)
        sys.stdout.flush()
    except Exception:
        pass


def _daemonize(log_path):
    """Classic UNIX double-fork so SSH exit or ES process-group cleanup never kills the daemon."""
    if not hasattr(os, "fork"):
        return
    try:
        pid = os.fork()
        if pid > 0:
            os._exit(0)
    except OSError:
        return

    try:
        os.setsid()
    except OSError:
        pass

    try:
        pid = os.fork()
        if pid > 0:
            os._exit(0)
    except OSError:
        pass

    try:
        os.chdir("/")
    except OSError:
        pass

    try:
        devnull_fd = os.open("/dev/null", os.O_RDWR)
        os.dup2(devnull_fd, 0)
        out_fd = devnull_fd
        if log_path:
            try:
                out_fd = os.open(log_path, os.O_WRONLY | os.O_CREAT | os.O_APPEND, 0o644)
            except OSError:
                out_fd = devnull_fd
        os.dup2(out_fd, 1)
        os.dup2(out_fd, 2)
        if out_fd > 2:
            os.close(out_fd)
        if devnull_fd > 2 and devnull_fd != out_fd:
            os.close(devnull_fd)
    except Exception:
        pass


def _abort_close_socket(sock):
    if sock is None:
        return
    try:
        sock.setsockopt(socket.SOL_SOCKET, socket.SO_LINGER, struct.pack("ii", 1, 0))
    except Exception:
        pass
    try:
        sock.close()
    except Exception:
        pass


def _http_get_broker_target(host, http_port, timeout_sec=0.45):
    """Raw HTTP/1.1 GET with Content-Length early exit & strict wall-clock deadline.
    Returns (resolved_host, resolved_port, connection_refused_bool).
    """
    deadline = time.monotonic() + timeout_sec
    raw = bytearray()
    sock = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    try:
        if hasattr(sock, "set_inheritable"):
            sock.set_inheritable(False)
        sock.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        tcp_uto = getattr(socket, "TCP_USER_TIMEOUT", 18)
        if sys.platform.startswith("linux"):
            sock.setsockopt(socket.IPPROTO_TCP, tcp_uto, 1500)
    except Exception:
        pass

    try:
        rem = deadline - time.monotonic()
        if rem <= 0.02:
            _abort_close_socket(sock)
            return None, None, False
        sock.settimeout(rem)
        sock.connect((host, int(http_port)))

        req = (
            f"GET /api/mqtt/broker-target HTTP/1.1\r\n"
            f"Host: {host}:{http_port}\r\n"
            f"Accept: application/json\r\n"
            f"Connection: close\r\n\r\n"
        ).encode("ascii", errors="ignore")
        sock.sendall(req)

        sep = -1
        content_len = None
        while len(raw) < 4096:
            rem = deadline - time.monotonic()
            if rem <= 0.01:
                break
            sock.settimeout(rem)
            try:
                chunk = sock.recv(1024)
            except socket.timeout:
                break
            if not chunk:
                break
            raw.extend(chunk)
            if sep < 0:
                sep = raw.find(b"\r\n\r\n")
                if sep >= 0:
                    for hline in raw[:sep].split(b"\r\n")[1:]:
                        if hline.lower().startswith(b"content-length:"):
                            try:
                                content_len = int(hline.split(b":", 1)[1].strip())
                            except Exception:
                                content_len = None
                            break
            if sep >= 0 and content_len is not None and len(raw) >= (sep + 4 + content_len):
                break
        try:
            sock.close()
        except Exception:
            pass
    except ConnectionRefusedError:
        _abort_close_socket(sock)
        return None, None, True
    except OSError as e:
        _abort_close_socket(sock)
        if not raw:
            return None, None, (e.errno == errno.ECONNREFUSED)
    except Exception:
        _abort_close_socket(sock)
        if not raw:
            return None, None, False

    sep = raw.find(b"\r\n\r\n")
    if sep < 0:
        return None, None, False
    head_line = raw[:sep].split(b"\r\n", 1)[0]
    parts = head_line.split()
    if len(parts) < 2 or parts[1] != b"200":
        return None, None, False
    try:
        body_bytes = raw[sep + 4:]
        data = json.loads(body_bytes.decode("utf-8", errors="ignore"))
        b_host = str(data.get("host") or "").strip()
        b_port = int(data.get("port") or 1883)
        if b_host and 0 < b_port <= 65535:
            return b_host, b_port, False
    except Exception:
        pass
    return None, None, False


def _probe_broker_endpoint():
    global _cached_broker_host, _cached_broker_port, _cached_broker_ts, _preferred_http_port
    now = time.monotonic()
    if _preferred_http_port == 8080:
        ports = (8080, 80)
    else:
        ports = (80, 8080)

    for idx, http_port in enumerate(ports):
        host, port, refused = _http_get_broker_target(DMD_HOST, http_port, timeout_sec=0.45)
        if host and port:
            changed = (_cached_broker_host != host or _cached_broker_port != port)
            _cached_broker_host = host
            _cached_broker_port = port
            _cached_broker_ts = now
            _preferred_http_port = http_port
            if changed:
                log_msg(f"Broker target resolved via HTTP :{http_port} -> {host}:{port}")
            return host, port
        # If the previously working HTTP port simply timed out while ESP32 was busy, don't waste
        # another 450 ms probing the secondary port unless the primary port actively refused TCP.
        if idx == 0 and _preferred_http_port == http_port and not refused:
            break

    if not _cached_broker_host:
        _cached_broker_host = DMD_HOST
        _cached_broker_port = 1883
    # Retry failed HTTP discovery after 10s (on idle ticks only) rather than every event
    _cached_broker_ts = now - max(0.0, BROKER_CACHE_TTL_SEC - 10.0)
    return _cached_broker_host, _cached_broker_port


def resolve_broker(force=False):
    if not force and _cached_broker_host:
        return _cached_broker_host, _cached_broker_port
    return _probe_broker_endpoint()


def refresh_broker_if_stale(now_mono):
    if not _cached_broker_host or (now_mono - _cached_broker_ts) >= BROKER_CACHE_TTL_SEC:
        new_host, new_port = _probe_broker_endpoint()
        if _mqtt_client.sock is not None and (_mqtt_client.host != new_host or _mqtt_client.port != new_port):
            _mqtt_client.close(abort=False)


def _mqtt_enc_len(length):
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


def _build_client_id():
    host_tag = ""
    try:
        raw_h = socket.gethostname()
        host_tag = "".join(ch for ch in raw_h if ch.isalnum())[:12]
    except Exception:
        pass
    if not host_tag:
        host_tag = "console"
    return f"am_rcbx_{host_tag}".encode("ascii", errors="ignore")[:23]


class PersistentMqttClient:
    """Persistent QoS-1 MQTT v3.1.1 TCP client with end-to-end PUBACK & PINGRESP verification.

    Guarantees that half-open TCP sockets (e.g. Wi-Fi packet loss, LwIP reset, or ESP32 reboot)
    are detected within <= 1.2s instead of silently buffering into Linux's 15-minute SO_SNDBUF.
    """

    KEEPALIVE_SEC = 60
    PING_INTERVAL_SEC = 20.0
    CONNECT_TIMEOUT_SEC = 1.0
    ACK_TIMEOUT_SEC = 1.2

    def __init__(self):
        self.sock = None
        self.host = None
        self.port = None
        self.last_io = 0.0
        self.pkt_id = 0
        self.rx_buf = bytearray()
        self.client_id = _build_client_id()

    def _next_packet_id(self):
        self.pkt_id = (self.pkt_id % 65535) + 1
        return self.pkt_id

    def close(self, abort=False):
        if self.sock is not None:
            if abort:
                _abort_close_socket(self.sock)
            else:
                try:
                    self.sock.close()
                except Exception:
                    pass
            self.sock = None
        self.rx_buf.clear()

    def _pop_buffered_packet(self):
        buf_len = len(self.rx_buf)
        if buf_len < 2:
            return None
        hdr = self.rx_buf[0]
        mult = 1
        rem_len = 0
        idx = 1
        while True:
            if idx >= buf_len:
                return None
            enc = self.rx_buf[idx]
            idx += 1
            rem_len += (enc & 0x7F) * mult
            if (enc & 0x80) == 0:
                break
            mult *= 128
            if idx > 4:
                # Malformed MQTT varint
                return (-1, 0, b"")
        total_len = idx + rem_len
        if buf_len < total_len:
            return None
        body = bytes(self.rx_buf[idx:total_len])
        del self.rx_buf[:total_len]
        return (hdr & 0xF0, hdr & 0x0F, body)

    def _read_packet(self, deadline):
        if self.sock is None:
            return None
        while True:
            parsed = self._pop_buffered_packet()
            if parsed is not None:
                if parsed[0] < 0:
                    self.close(abort=True)
                    return None
                return parsed
            rem = deadline - time.monotonic()
            if rem <= 0.005:
                return None
            try:
                self.sock.settimeout(rem)
                chunk = self.sock.recv(256)
                if not chunk:
                    self.close(abort=True)
                    return None
                self.rx_buf.extend(chunk)
            except Exception:
                self.close(abort=True)
                return None

    def _drain_nonblocking(self):
        if self.sock is None:
            return False
        try:
            self.sock.setblocking(False)
            while len(self.rx_buf) < 4096:
                try:
                    chunk = self.sock.recv(256)
                    if not chunk:
                        self.close(abort=True)
                        return False
                    self.rx_buf.extend(chunk)
                except BlockingIOError:
                    break
                except socket.error as e:
                    if e.errno in (errno.EAGAIN, errno.EWOULDBLOCK):
                        break
                    self.close(abort=True)
                    return False
            while True:
                pkt = self._pop_buffered_packet()
                if pkt is None:
                    break
                if pkt[0] < 0:
                    self.close(abort=True)
                    return False
        except Exception:
            self.close(abort=True)
            return False
        finally:
            if self.sock is not None:
                try:
                    self.sock.settimeout(self.ACK_TIMEOUT_SEC)
                except Exception:
                    pass
        return True

    def _configure_socket(self, sock):
        try:
            if hasattr(sock, "set_inheritable"):
                sock.set_inheritable(False)
            sock.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
            sock.setsockopt(socket.SOL_SOCKET, socket.SO_KEEPALIVE, 1)
            if sys.platform.startswith("linux"):
                if hasattr(socket, "TCP_KEEPIDLE"):
                    sock.setsockopt(socket.IPPROTO_TCP, socket.TCP_KEEPIDLE, 15)
                if hasattr(socket, "TCP_KEEPINTVL"):
                    sock.setsockopt(socket.IPPROTO_TCP, socket.TCP_KEEPINTVL, 5)
                if hasattr(socket, "TCP_KEEPCNT"):
                    sock.setsockopt(socket.IPPROTO_TCP, socket.TCP_KEEPCNT, 3)
                tcp_uto = getattr(socket, "TCP_USER_TIMEOUT", 18)
                sock.setsockopt(socket.IPPROTO_TCP, tcp_uto, 2000)
        except Exception:
            pass

    def ensure_connected(self, host, port):
        port = int(port)
        if self.sock is not None and (self.host != host or self.port != port):
            self.close(abort=False)

        if self.sock is not None and self._drain_nonblocking():
            return True

        self.close(abort=True)
        cid = self.client_id
        c_body = (
            b"\x00\x04MQTT\x04\x02"
            + self.KEEPALIVE_SEC.to_bytes(2, "big")
            + len(cid).to_bytes(2, "big")
            + cid
        )
        c_pkt = b"\x10" + _mqtt_enc_len(len(c_body)) + c_body

        sock = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        self._configure_socket(sock)
        deadline = time.monotonic() + self.CONNECT_TIMEOUT_SEC
        try:
            sock.settimeout(self.CONNECT_TIMEOUT_SEC)
            sock.connect((host, port))
            sock.sendall(c_pkt)
            self.sock = sock
            self.rx_buf.clear()
            ack = self._read_packet(deadline)
            if ack is None or ack[0] != 0x20 or len(ack[2]) < 2 or ack[2][1] != 0x00:
                self.close(abort=True)
                return False
            self.host = host
            self.port = port
            self.last_io = time.monotonic()
            return True
        except Exception:
            self.sock = None
            _abort_close_socket(sock)
            return False

    def publish(self, host, port, topic, payload):
        t_b = topic.encode("utf-8")
        m_b = payload.encode("utf-8")
        pkt_id = self._next_packet_id()
        p_body = len(t_b).to_bytes(2, "big") + t_b + pkt_id.to_bytes(2, "big") + m_b
        p_pkt = b"\x32" + _mqtt_enc_len(len(p_body)) + p_body

        for attempt in range(2):
            if not self.ensure_connected(host, port):
                continue
            try:
                deadline = time.monotonic() + self.ACK_TIMEOUT_SEC
                self.sock.settimeout(self.ACK_TIMEOUT_SEC)
                self.sock.sendall(p_pkt)
                while True:
                    resp = self._read_packet(deadline)
                    if resp is None:
                        if attempt == 0:
                            log_msg(f"WARN MQTT PUBACK timeout on {host}:{port}; reconnecting...")
                        self.close(abort=True)
                        break
                    if resp[0] == 0xD0:
                        # Interleaved PINGRESP
                        continue
                    if resp[0] == 0x40 and len(resp[2]) == 2 and int.from_bytes(resp[2], "big") == pkt_id:
                        self.last_io = time.monotonic()
                        return True
                    self.close(abort=True)
                    break
            except Exception as e:
                if attempt == 0:
                    log_msg(f"WARN MQTT send error ({e}); reconnecting...")
                self.close(abort=True)
        return False

    def tick_keepalive(self, now_mono):
        if self.sock is None:
            return
        if not self._drain_nonblocking():
            return
        if (now_mono - self.last_io) >= self.PING_INTERVAL_SEC:
            try:
                deadline = time.monotonic() + self.ACK_TIMEOUT_SEC
                self.sock.settimeout(self.ACK_TIMEOUT_SEC)
                self.sock.sendall(b"\xc0\x00")
                while True:
                    resp = self._read_packet(deadline)
                    if resp is None:
                        log_msg("WARN MQTT PINGRESP timeout; closed stale idle socket.")
                        self.close(abort=True)
                        return
                    if resp[0] == 0xD0:
                        self.last_io = time.monotonic()
                        return
            except Exception:
                self.close(abort=True)


_mqtt_client = PersistentMqttClient()


def publish_event(msg):
    t0 = time.monotonic()
    broker_host, broker_port = resolve_broker(force=False)
    if _mqtt_client.publish(broker_host, broker_port, TOPIC, msg):
        dt_ms = (time.monotonic() - t0) * 1000.0
        log_msg(f"PUB ok ({dt_ms:.1f}ms -> {broker_host}:{broker_port}): {msg}")
        return True

    # Re-probe broker endpoint immediately in case Showcase/local broker target switched
    new_host, new_port = resolve_broker(force=True)
    if (new_host != broker_host or new_port != broker_port) and _mqtt_client.publish(new_host, new_port, TOPIC, msg):
        dt_ms = (time.monotonic() - t0) * 1000.0
        log_msg(f"PUB ok after broker switch ({dt_ms:.1f}ms -> {new_host}:{new_port}): {msg}")
        return True

    # Fallback to mosquitto_pub QoS 1 if available
    try:
        res = subprocess.run(
            ["mosquitto_pub", "-q", "1", "-h", new_host, "-p", str(new_port), "-t", TOPIC, "-m", msg],
            timeout=1.5,
            check=False,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        if res.returncode == 0:
            log_msg(f"PUB ok via mosquitto_pub (-> {new_host}:{new_port}): {msg}")
            return True
    except Exception:
        pass

    log_msg(f"WARN publish failed (-> {new_host}:{new_port}); will retry in 1.0s: {msg}")
    return False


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


def _usable_action_data_system(action_data):
    if not action_data:
        return ""
    ad = action_data.strip()
    if not ad or "/" in ad or "\\" in ad or ad.isdigit():
        return ""
    return clean_system_name(ad)


def parse_statefile():
    rom_path = None
    title = None
    sys_id = None
    sys_label = None
    action_data = ""
    state = "browsing"
    action = ""
    is_folder = ""
    try:
        with open("/tmp/es_state.inf", "r", encoding="utf-8", errors="ignore") as f:
            for line in f:
                if line.startswith("GamePath="):
                    rom_path = line.split("=", 1)[1].strip() or None
                elif line.startswith("Game="):
                    title = line.split("=", 1)[1].strip() or None
                elif line.startswith("SystemId="):
                    sys_id = line.split("=", 1)[1].strip() or None
                elif line.startswith("System="):
                    sys_label = line.split("=", 1)[1].strip() or None
                elif line.startswith("ActionData="):
                    action_data = line.split("=", 1)[1].strip()
                elif line.startswith("State="):
                    state = line.split("=", 1)[1].strip()
                elif line.startswith("Action="):
                    action = line.split("=", 1)[1].strip()
                elif line.startswith("IsFolder="):
                    is_folder = line.split("=", 1)[1].strip()
    except Exception:
        pass

    action_low = (action or "").strip().lower()
    if not rom_path and action_data and "/" in action_data and action_low in ("rungame", "rundemo", "gamelistbrowsing"):
        rom_path = action_data

    ad_sys = _usable_action_data_system(action_data)
    lbl_sys = clean_system_name(sys_label) if sys_label else ""

    if not sys_id:
        resolved_system = ad_sys or lbl_sys or None
    elif sys_id.lower() == "arcade":
        # Recalbox Virtual Arcade sub-systems (Capcom, CPS1, Toaplan, etc.) often report
        # SystemId=arcade while placing the specific sub-system in ActionData or System.
        if ad_sys and ad_sys.lower() not in ("arcade", "mame"):
            resolved_system = ad_sys
        elif lbl_sys and lbl_sys.lower() not in ("arcade", "mame", "virtual arcade", "arcade virtual"):
            resolved_system = lbl_sys
        else:
            resolved_system = sys_id
    else:
        resolved_system = sys_id

    return rom_path, title, resolved_system, state, action, is_folder


def spawn_companion_sync(action, system="", game="", rom_path="", title=""):
    script_dir = os.path.dirname(os.path.abspath(__file__))
    mister_root = os.environ.get("AM_MISTER_ROOT", "/media/fat")
    candidates = [
        os.path.join(script_dir, "arcadematrix_companion_sync.py"),
        os.path.join(mister_root, "Scripts", ".arcadematrix", "arcadematrix_companion_sync.py"),
        "/media/fat/Scripts/.arcadematrix/arcadematrix_companion_sync.py",
        "/recalbox/share/arcadematrix_companion_sync.py",
        "/opt/retropie/configs/all/arcadematrix_companion_sync.py",
        "/userdata/system/scripts/arcadematrix_companion_sync.py",
    ]
    comp_script = None
    for c in candidates:
        if os.path.isfile(c):
            comp_script = c
            break
    if not comp_script:
        return

    cmd = [
        sys.executable or "python3",
        comp_script,
        action,
        "--dmd-host",
        str(DMD_HOST),
        "--topic",
        str(TOPIC),
        "--system",
        str(system or ""),
        "--game",
        str(game or ""),
        "--rom-path",
        str(rom_path or ""),
    ]
    if title:
        cmd.extend(["--title", str(title)])
    try:
        subprocess.Popen(
            cmd,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            start_new_session=True,
            close_fds=True,
        )
    except Exception:
        pass


_VIRTUAL_SYSTEMS = {
    "arcade",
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
        if len(parts) == 2 and parts[0]:
            candidate = clean_system_name(parts[0])
            if candidate and (candidate.lower() == "arcade" or not is_virtual_system(candidate)):
                return candidate
    return sys_name


class EmulationStationStateReader:
    """State reader for Recalbox & RetroPie (`/tmp/es_state.inf`) — zero behavioral drift."""

    def wait_next(self, timeout_sec=0.05):
        time.sleep(timeout_sec)

    def poll(self):
        rom_path, game_title, system, state, action, is_folder = parse_statefile()
        state_low = (state or "").strip().lower()
        action_low = (action or "").strip().lower()

        if state_low == "stopped" or action_low in ("shutdown", "reboot", "quit", "stop"):
            norm_state = "stopped"
        elif (state_low == "playing" or action_low == "rungame") and action_low not in (
            "endgame",
            "enddemo",
            "rundemo",
            "systembrowsing",
            "gamelistbrowsing",
        ):
            norm_state = "playing"
        else:
            norm_state = "browsing"

        if norm_state != "stopped" and not system and not rom_path:
            return None, False

        system = clean_system_name(system)
        if norm_state == "stopped":
            current_key = (None, None, None, "stopped")
        elif action_low == "systembrowsing" or not rom_path:
            current_key = (None, None, system, "browsing")
        elif is_folder == "1" or (is_folder != "0" and os.path.isdir(rom_path)):
            folder_sys = clean_system_name(game_title) or clean_system_name(os.path.basename(rom_path.rstrip("/")))
            current_key = (None, None, folder_sys or system, "browsing")
        else:
            resolved_sys = extract_real_system(system, rom_path)
            current_key = (rom_path, game_title, resolved_sys, norm_state)

        return current_key, False


# ===========================================================================
# MiSTer FPGA State Reader, Canonical Core Taxonomy & Idempotent Environment Setup
# ===========================================================================

import html
import re
import select

_RBF_DATE_RE = re.compile(r"_[0-9]{8}[a-zA-Z]?$")
_MRA_SETNAME_RE = re.compile(r"<setname[^>]*>([^<]+)</setname>", re.IGNORECASE)
_MRA_NAME_RE = re.compile(r"<name[^>]*>([^<]+)</name>", re.IGNORECASE)
_MRA_RBF_RE = re.compile(r"<rbf[^>]*>([^<]+)</rbf>", re.IGNORECASE)
_MGL_FILE_RE = re.compile(r'<file\b[^>]*\bpath\s*=\s*"([^"]+)"[^>]*/?>', re.IGNORECASE)
_LEADING_SORT_PREFIX_RE = re.compile(r"^[_0-9.\-\s]+")

_MISTER_DIRECT_SYSTEM_MAP = {
    "snes": "snes",
    "ssnes": "snes",
    "supernintendo": "snes",
    "sfc": "snes",
    "nes": "nes",
    "famicom": "nes",
    "fds": "fds",
    "genesis": "megadrive",
    "megadrive": "megadrive",
    "md": "megadrive",
    "megacd": "segacd",
    "segacd": "segacd",
    "s32x": "sega32x",
    "sega32x": "sega32x",
    "32x": "sega32x",
    "sms": "mastersystem",
    "mastersystem": "mastersystem",
    "gamegear": "gamegear",
    "gg": "gamegear",
    "sg1000": "sg1000",
    "tgfx16": "pcengine",
    "tgfx16cd": "pcenginecd",
    "turbografx16": "pcengine",
    "turbografx16cd": "pcenginecd",
    "pce": "pcengine",
    "pcengine": "pcengine",
    "pcecd": "pcenginecd",
    "pcenginecd": "pcenginecd",
    "supergrafx": "supergrafx",
    "sgx": "supergrafx",
    "pcfx": "pcfx",
    "psx": "psx",
    "playstation": "psx",
    "saturn": "saturn",
    "segasaturn": "saturn",
    "n64": "n64",
    "nintendo64": "n64",
    "gameboy": "gb",
    "gb": "gb",
    "gbc": "gbc",
    "gameboycolor": "gbc",
    "gba": "gba",
    "gba2p": "gba",
    "gameboyadvance": "gba",
    "neogeo": "neogeo",
    "neogeocd": "neogeocd",
    "neocdz": "neogeocd",
    "atari2600": "atari2600",
    "atari5200": "atari5200",
    "atari7800": "atari7800",
    "atari800": "atari800",
    "atarilynx": "atarilynx",
    "lynx": "atarilynx",
    "jaguar": "atarijaguar",
    "atarijaguar": "atarijaguar",
    "atarist": "atarist",
    "wonderswan": "wonderswan",
    "wonderswancolor": "wonderswancolor",
    "ngp": "ngpc",
    "ngpc": "ngpc",
    "neogeopocket": "ngpc",
    "neogeopocketcolor": "ngpc",
    "coleco": "colecovision",
    "colecovision": "colecovision",
    "intellivision": "intellivision",
    "vectrex": "vectrex",
    "virtualboy": "virtualboy",
    "3do": "3do",
    "cdi": "cdi",
    "minimig": "amiga",
    "amiga": "amiga",
    "amigacd32": "amiga",
    "c64": "c64",
    "commodore64": "c64",
    "amstrad": "amstradcpc",
    "amstradcpc": "amstradcpc",
    "msx": "msx",
    "msx1": "msx",
    "msx2": "msx",
    "spectrum": "zxspectrum",
    "zxspectrum": "zxspectrum",
    "x68000": "x68000",
    "ao486": "pc",
    "pc": "pc",
    "dos": "pc",
}

_MISTER_FOLDER_CATEGORY_MAP = {
    "arcade": "arcade",
    "cores": "arcade",
    "console": "console",
    "consoles": "console",
    "computer": "pc",
    "computers": "pc",
    "favorites": "favorites",
    "favourites": "favorites",
    "cps1": "cps1",
    "cps15": "cps2",
    "cps2": "cps2",
    "cps3": "cps3",
    "capcom": "capcom",
    "konami": "konami",
    "sega": "sega",
    "namco": "namco",
    "taito": "taito",
    "snk": "snk",
    "cave": "cave",
    "irem": "irem",
    "dataeast": "dataeast",
    "midway": "midway",
    "atari": "atari",
    "nintendo": "nintendo",
}

_MISTER_SYSTEM_FAMILIES = {
    "nes": {"nes", "fds"},
    "fds": {"nes", "fds"},
    "mastersystem": {"mastersystem", "gamegear", "sg1000"},
    "gamegear": {"mastersystem", "gamegear", "sg1000"},
    "sg1000": {"mastersystem", "gamegear", "sg1000"},
    "pcengine": {"pcengine", "pcenginecd", "supergrafx"},
    "pcenginecd": {"pcengine", "pcenginecd", "supergrafx"},
    "supergrafx": {"pcengine", "pcenginecd", "supergrafx"},
    "gb": {"gb", "gbc"},
    "gbc": {"gb", "gbc"},
    "neogeo": {"neogeo", "neogeocd"},
    "neogeocd": {"neogeo", "neogeocd"},
    "atari2600": {"atari2600", "atari7800"},
    "atari7800": {"atari2600", "atari7800"},
    "wonderswan": {"wonderswan", "wonderswancolor"},
    "wonderswancolor": {"wonderswan", "wonderswancolor"},
}


def _strip_rbf_date(name):
    if not name:
        return ""
    base = os.path.basename(str(name).replace("\\", "/"))
    if base.lower().endswith(".rbf"):
        base = base[:-4]
    return _RBF_DATE_RE.sub("", base).lstrip("_").strip()


def _compact_slug(val):
    if not val:
        return ""
    return "".join(ch for ch in str(val).lower() if ch.isalnum())


def _map_arcade_rbf_to_system(rbf_name):
    key = _compact_slug(_strip_rbf_date(rbf_name))
    if key in ("jtcps1", "cps1"):
        return "cps1"
    if key in ("jtcps15", "cps15", "jtcps2", "cps2"):
        return "cps2"
    if key in ("cps3", "jtcps3"):
        return "cps3"
    if key == "neogeo":
        return "neogeo"
    if key in ("cave", "jtcave"):
        return "cave"
    return "mame"


def resolve_mister_system(rbf="", corename="", path="", is_dir=False):
    """Normalizes any MiSTer RBF core, games/<Folder>, .mra, .mgl, or root category into a canonical slug."""
    norm_path = str(path or "").replace("\\", "/").rstrip("/")
    ext = "" if is_dir else os.path.splitext(norm_path)[1].lower()
    parts = [p for p in norm_path.split("/") if p]
    low_parts = [p.lower() for p in parts]

    # 1. Explicit directory browsing (root categories, `_Arcade` manufacturer subfolders, `games/<Core>`)
    if is_dir and parts:
        leaf = parts[-1]
        leaf_stripped = _LEADING_SORT_PREFIX_RE.sub("", leaf) or leaf.lstrip("_")
        leaf_key = _compact_slug(leaf_stripped)
        if leaf_key in _MISTER_DIRECT_SYSTEM_MAP:
            base_sys = _MISTER_DIRECT_SYSTEM_MAP[leaf_key]
        elif leaf_key in _MISTER_FOLDER_CATEGORY_MAP:
            base_sys = _MISTER_FOLDER_CATEGORY_MAP[leaf_key]
        elif any(lp in ("_arcade", "arcade") for lp in low_parts[:-1]):
            base_sys = "arcade"
        else:
            base_sys = clean_system_name(leaf_stripped).lower() or "arcade"
        return base_sys

    # 2. Arcade `.mra` or `_Arcade` path
    if ext == ".mra" or any(lp == "_arcade" for lp in low_parts):
        return _map_arcade_rbf_to_system(rbf or corename)

    # 3. Extract folder hint from `games/<Folder>/...` or `_Console/<Core>`
    folder_sys = ""
    for idx, lp in enumerate(low_parts):
        if lp == "games" and (idx + 1) < len(parts):
            g_folder = _compact_slug(parts[idx + 1])
            folder_sys = _MISTER_DIRECT_SYSTEM_MAP.get(g_folder, "")
            break

    rbf_key = _compact_slug(_strip_rbf_date(rbf))
    core_key = _compact_slug(_strip_rbf_date(corename))
    base_sys = (
        _MISTER_DIRECT_SYSTEM_MAP.get(rbf_key)
        or folder_sys
        or _MISTER_DIRECT_SYSTEM_MAP.get(core_key)
        or ""
    )

    if not base_sys:
        if rbf_key.startswith("jt") or rbf_key.startswith("arcade"):
            base_sys = _map_arcade_rbf_to_system(rbf)
        else:
            base_sys = folder_sys or clean_system_name(_strip_rbf_date(rbf or corename)).lower() or "arcade"

    # 4. Multi-system extension & subfolder refinement (Section 4 specification)
    cd_exts = (".cue", ".chd", ".iso", ".ccd", ".bin")
    has_cd_folder = any("cd" in lp for lp in low_parts)
    if base_sys in ("neogeo", "neogeocd"):
        if folder_sys == "neogeocd" or ext in (".cue", ".chd", ".iso") or any("neogeocd" in _compact_slug(lp) for lp in low_parts):
            return "neogeocd"
        return "neogeo"
    if base_sys in ("nes", "fds"):
        if ext == ".fds" or folder_sys == "fds":
            return "fds"
        return "nes"
    if base_sys in ("mastersystem", "gamegear", "sg1000"):
        if ext == ".gg" or folder_sys == "gamegear" or any(_compact_slug(lp) == "gamegear" for lp in low_parts):
            return "gamegear"
        if ext in (".sg", ".sc") or folder_sys == "sg1000" or any(_compact_slug(lp) == "sg1000" for lp in low_parts):
            return "sg1000"
        return "mastersystem"
    if base_sys in ("pcengine", "pcenginecd", "supergrafx"):
        if ext == ".sgx" or folder_sys == "supergrafx":
            return "supergrafx"
        if folder_sys == "pcenginecd" or ext in cd_exts and (has_cd_folder or ext in (".cue", ".chd")):
            return "pcenginecd"
        return "pcengine"
    if base_sys in ("gb", "gbc"):
        if ext == ".gbc" or folder_sys == "gbc" or any(_compact_slug(lp) in ("gbc", "gameboycolor") for lp in low_parts):
            return "gbc"
        return "gb"
    if base_sys in ("atari7800", "atari2600"):
        if ext == ".a26" or folder_sys == "atari2600" or any(_compact_slug(lp) == "atari2600" for lp in low_parts):
            return "atari2600"
        return "atari7800"
    if base_sys in ("wonderswan", "wonderswancolor"):
        if ext == ".wsc" or folder_sys == "wonderswancolor" or any(_compact_slug(lp) == "wonderswancolor" for lp in low_parts):
            return "wonderswancolor"
        return "wonderswan"

    return base_sys


def _systems_compatible(core_sys, candidate_sys):
    if not core_sys or not candidate_sys:
        return True
    if core_sys == candidate_sys:
        return True
    fam = _MISTER_SYSTEM_FAMILIES.get(core_sys)
    return bool(fam and candidate_sys in fam)


class LinuxInotifyPoller:
    """Zero-CPU Linux inotify watcher on `/tmp` via `ctypes` (`libc.so.6`), with transparent `sleep` fallback."""

    _IN_CREATE = 0x00000100
    _IN_DELETE = 0x00000200
    _IN_MOVED_TO = 0x00000080
    _IN_CLOSE_WRITE = 0x00000008
    _IN_NONBLOCK = 0o4000
    _IN_CLOEXEC = 0o2000000

    def __init__(self, watch_dir):
        self._fd = -1
        self._wd = -1
        self._poller = None
        if not sys.platform.startswith("linux") or not os.path.isdir(watch_dir):
            return
        try:
            import ctypes

            libc = ctypes.CDLL("libc.so.6", use_errno=True)
            fd = libc.inotify_init1(self._IN_NONBLOCK | self._IN_CLOEXEC)
            if fd < 0:
                return
            mask = self._IN_CLOSE_WRITE | self._IN_MOVED_TO | self._IN_CREATE | self._IN_DELETE
            wd = libc.inotify_add_watch(fd, os.fsencode(watch_dir), ctypes.c_uint32(mask))
            if wd < 0:
                os.close(fd)
                return
            poller = select.poll()
            poller.register(fd, select.POLLIN)
            self._fd = fd
            self._wd = wd
            self._poller = poller
        except Exception:
            if self._fd >= 0:
                try:
                    os.close(self._fd)
                except Exception:
                    pass
            self._fd = -1
            self._poller = None

    def wait(self, timeout_sec=0.05):
        if self._poller is None or self._fd < 0:
            time.sleep(timeout_sec)
            return
        try:
            events = self._poller.poll(max(1, int(timeout_sec * 1000.0)))
            if events:
                while True:
                    try:
                        chunk = os.read(self._fd, 4096)
                        if not chunk:
                            break
                    except BlockingIOError:
                        break
                    except OSError as e:
                        if e.errno in (errno.EAGAIN, errno.EWOULDBLOCK):
                            break
                        break
        except Exception:
            time.sleep(timeout_sec)

    def close(self):
        if self._fd >= 0:
            try:
                os.close(self._fd)
            except Exception:
                pass
            self._fd = -1
            self._poller = None


class MiSTerStateReader:
    """
    Event-driven MiSTer FPGA `/tmp` state reader (`Main_MiSTer` `log_file_entry=1`).
    Maintains an O(1) RAM `os.scandir` cache + `.mra` metadata cache so OSD scrolling causes
    zero repeated MicroSD reads and zero OSD stutter.
    """

    MAX_DIR_CACHE = 32
    MAX_MRA_CACHE = 1024

    def __init__(self, mister_root="/media/fat", tmp_dir="/tmp"):
        self.mister_root = os.path.abspath(mister_root)
        self.tmp_dir = os.path.abspath(tmp_dir)
        self._inotify = LinuxInotifyPoller(self.tmp_dir)
        self._dir_cache = {}
        self._mra_cache = {}
        self._mra_disk_cache_path = os.path.join(self.tmp_dir, "am_mra_cache.json")
        self._mra_cache_dirty = False
        self._last_cache_flush_ts = 0.0
        self._latched_core_sig = None
        self._latched_playing = None
        self._stale_fullpath_on_core_boot = None
        self._load_mra_disk_cache()

    def _load_mra_disk_cache(self):
        try:
            if os.path.isfile(self._mra_disk_cache_path):
                with open(self._mra_disk_cache_path, "r", encoding="utf-8") as f:
                    data = json.load(f)
                if isinstance(data, dict):
                    for k, v in list(data.items())[: self.MAX_MRA_CACHE]:
                        if isinstance(v, list) and len(v) == 4:
                            self._mra_cache[k] = (int(v[0]), str(v[1]), str(v[2]), str(v[3]))
        except Exception:
            pass

    def _maybe_flush_mra_disk_cache(self):
        if not self._mra_cache_dirty:
            return
        now = time.monotonic()
        if (now - self._last_cache_flush_ts) < 2.0:
            return
        self._mra_cache_dirty = False
        self._last_cache_flush_ts = now
        try:
            serializable = {k: [v[0], v[1], v[2], v[3]] for k, v in self._mra_cache.items()}
            tmp_p = f"{self._mra_disk_cache_path}.tmp"
            with open(tmp_p, "w", encoding="utf-8") as f:
                json.dump(serializable, f)
            os.replace(tmp_p, self._mra_disk_cache_path)
        except Exception:
            pass

    def wait_next(self, timeout_sec=0.05):
        self._maybe_flush_mra_disk_cache()
        self._inotify.wait(timeout_sec)

    def _read_tmp(self, filename):
        p = os.path.join(self.tmp_dir, filename)
        try:
            with open(p, "r", encoding="utf-8", errors="ignore") as f:
                return f.read(1024).strip()
        except Exception:
            return ""

    def _resolve_fat_path(self, raw_path):
        if not raw_path:
            return self.mister_root
        clean = str(raw_path).strip().replace("\\", "/")
        root_norm = self.mister_root.replace("\\", "/").rstrip("/")
        if clean == root_norm:
            return self.mister_root
        if clean.startswith(root_norm + "/"):
            rel = clean[len(root_norm) + 1 :].lstrip("/")
            return os.path.join(self.mister_root, rel)
        std_fat = "/" + "media/fat"
        if clean == std_fat:
            return self.mister_root
        if clean.startswith(std_fat + "/"):
            rel = clean[len(std_fat) + 1 :].lstrip("/")
            return os.path.join(self.mister_root, rel)
        if os.path.isabs(clean):
            return clean
        return os.path.join(self.mister_root, clean.lstrip("/"))

    def _scan_dir_cached(self, dir_path):
        try:
            st = os.stat(dir_path)
        except OSError:
            return {}
        cached = self._dir_cache.get(dir_path)
        if cached is not None and cached[0] == st.st_mtime_ns:
            return cached[1]

        index = {}
        try:
            with os.scandir(dir_path) as it:
                for entry in it:
                    name = entry.name
                    if name.startswith("."):
                        continue
                    try:
                        is_dir = entry.is_dir(follow_symlinks=True)
                    except OSError:
                        is_dir = False
                    item = (entry.path, is_dir)
                    low_exact = name.lower()
                    low_stripped = name.lstrip("_").lower()
                    index[low_exact] = item
                    index.setdefault(low_stripped, item)
                    if not is_dir:
                        stem = os.path.splitext(name)[0]
                        index.setdefault(stem.lower(), item)
                        index.setdefault(stem.lstrip("_").lower(), item)
                        if low_exact.endswith(".rbf"):
                            rbf_clean = _strip_rbf_date(name).lower()
                            if rbf_clean:
                                index.setdefault(rbf_clean, item)
        except OSError:
            return {}

        if len(self._dir_cache) >= self.MAX_DIR_CACHE:
            oldest_key = next(iter(self._dir_cache))
            self._dir_cache.pop(oldest_key, None)
        self._dir_cache[dir_path] = (st.st_mtime_ns, index)
        return index

    def _parse_mra_cached(self, mra_path, fallback_setname=""):
        fallback_stem = os.path.splitext(os.path.basename(mra_path))[0].lstrip("_").strip()
        try:
            st = os.stat(mra_path)
        except OSError:
            return (fallback_setname or fallback_stem, fallback_stem, "")

        cached = self._mra_cache.get(mra_path)
        if cached is not None and cached[0] == st.st_mtime_ns:
            return (cached[1] or fallback_setname or fallback_stem, cached[2], cached[3])

        raw_head = ""
        try:
            with open(mra_path, "rb") as f:
                raw_head = f.read(8192).decode("utf-8", errors="ignore")
        except OSError:
            return (fallback_setname or fallback_stem, fallback_stem, "")

        m_set = _MRA_SETNAME_RE.search(raw_head)
        m_name = _MRA_NAME_RE.search(raw_head)
        m_rbf = _MRA_RBF_RE.search(raw_head)
        setname = html.unescape(m_set.group(1)).strip() if m_set else (fallback_setname or fallback_stem)
        title = html.unescape(m_name.group(1)).strip() if m_name else fallback_stem
        rbf = html.unescape(m_rbf.group(1)).strip() if m_rbf else ""

        if len(self._mra_cache) >= self.MAX_MRA_CACHE:
            self._mra_cache.pop(next(iter(self._mra_cache)), None)
        self._mra_cache[mra_path] = (st.st_mtime_ns, setname, title, rbf)
        self._mra_cache_dirty = True
        return (setname, title, rbf)

    def _parse_mgl_cached(self, mgl_path):
        mgl_title = os.path.splitext(os.path.basename(mgl_path))[0].lstrip("_").strip()
        raw_head = ""
        try:
            with open(mgl_path, "rb") as f:
                raw_head = f.read(8192).decode("utf-8", errors="ignore")
        except OSError:
            return ("arcade", mgl_title, mgl_title, mgl_path)

        m_rbf = _MRA_RBF_RE.search(raw_head)
        rbf_val = html.unescape(m_rbf.group(1)).strip() if m_rbf else ""
        file_paths = [html.unescape(p).strip() for p in _MGL_FILE_RE.findall(raw_head) if p.strip()]

        chosen_rel = ""
        for fp in reversed(file_paths):
            base_low = os.path.basename(fp).lower()
            if not base_low.startswith("boot") and "bios" not in base_low:
                chosen_rel = fp
                break
        if not chosen_rel and file_paths:
            chosen_rel = file_paths[-1]

        target_abs = ""
        if chosen_rel:
            cand = self._resolve_fat_path(chosen_rel)
            if os.path.exists(cand) or chosen_rel.replace("\\", "/").startswith(("games/", "_Arcade/", "/media/fat/")):
                target_abs = cand
            else:
                core_leaf = _strip_rbf_date(rbf_val)
                target_abs = os.path.join(self.mister_root, "games", core_leaf, chosen_rel.lstrip("/"))

        if target_abs.lower().endswith(".mra") and os.path.isfile(target_abs):
            setname, mra_title, mra_rbf = self._parse_mra_cached(target_abs)
            sys_slug = resolve_mister_system(rbf=mra_rbf or rbf_val, corename=setname, path=target_abs)
            return (sys_slug, setname, mra_title or mgl_title, target_abs)

        sys_slug = resolve_mister_system(rbf=rbf_val, corename=_strip_rbf_date(rbf_val), path=target_abs or chosen_rel)
        game_stem = clean_system_name(os.path.splitext(os.path.basename(chosen_rel))[0]) if chosen_rel else mgl_title
        return (sys_slug, game_stem or mgl_title, mgl_title, target_abs or mgl_path)

    def _is_sam_attract_active(self):
        if os.path.exists(os.path.join(self.tmp_dir, ".SAM_tmp")):
            return True
        sam_game = os.path.join(self.tmp_dir, "SAM_Game.txt")
        if not os.path.isfile(sam_game):
            return False
        try:
            st_sam = os.stat(sam_game)
            if st_sam.st_size <= 0:
                return False
            core_p = os.path.join(self.tmp_dir, "CORENAME")
            ref_ts = os.path.getmtime(core_p) if os.path.isfile(core_p) else time.time()
            return abs(st_sam.st_mtime - ref_ts) <= 15.0
        except OSError:
            return False

    def _resolve_osd_cursor_entry(self, fullpath, currentpath, corename, rbfname):
        parent_abs = self._resolve_fat_path(fullpath)
        cur_clean = str(currentpath or "").strip().rstrip("/")

        # Case 1: FULLPATH itself already points to a concrete file
        if fullpath and os.path.isfile(parent_abs):
            return self._classify_browsed_target(parent_abs, False, corename, rbfname)

        # Case 2: Standard Main_MiSTer contract (`FULLPATH` = parent directory, `CURRENTPATH` = hovered altname)
        if cur_clean and os.path.isdir(parent_abs):
            dir_idx = self._scan_dir_cached(parent_abs)
            for key_cand in (cur_clean.lower(), cur_clean.lstrip("_").lower()):
                hit = dir_idx.get(key_cand)
                if hit is not None:
                    return self._classify_browsed_target(hit[0], hit[1], corename, rbfname)

        # Case 3: Virtual / unindexed fallback from strings alone
        if cur_clean:
            synthetic_path = os.path.join(parent_abs, cur_clean)
            cur_key = _compact_slug(_LEADING_SORT_PREFIX_RE.sub("", cur_clean) or cur_clean)
            if not os.path.splitext(cur_clean)[1] and (
                cur_key in _MISTER_FOLDER_CATEGORY_MAP
                or cur_key in _MISTER_DIRECT_SYSTEM_MAP
                or not fullpath
            ):
                sys_slug = resolve_mister_system(rbf=rbfname, corename=corename, path=synthetic_path, is_dir=True)
                return (None, None, sys_slug, "browsing")
            sys_slug = resolve_mister_system(rbf=rbfname, corename=corename, path=synthetic_path, is_dir=False)
            g_stem = clean_system_name(os.path.splitext(cur_clean)[0])
            return (synthetic_path, None, sys_slug, "browsing", g_stem)

        if fullpath:
            sys_slug = resolve_mister_system(rbf=rbfname, corename=corename, path=parent_abs, is_dir=True)
            return (None, None, sys_slug, "browsing")
        return None

    def _classify_browsed_target(self, target_path, is_dir, corename, rbfname):
        if is_dir:
            sys_slug = resolve_mister_system(rbf=rbfname, corename=corename, path=target_path, is_dir=True)
            return (None, None, sys_slug, "browsing")
        ext = os.path.splitext(target_path)[1].lower()
        if ext == ".mra":
            setname, mra_title, mra_rbf = self._parse_mra_cached(target_path)
            sys_slug = resolve_mister_system(rbf=mra_rbf or rbfname, corename=setname, path=target_path)
            return (target_path, mra_title, sys_slug, "browsing", setname)
        if ext == ".mgl":
            sys_slug, g_stem, mgl_title, target_rom = self._parse_mgl_cached(target_path)
            return (target_rom or target_path, mgl_title, sys_slug, "browsing", g_stem)
        if ext == ".rbf":
            rbf_stem = _strip_rbf_date(target_path)
            sys_slug = resolve_mister_system(rbf=rbf_stem, corename=rbf_stem, path=target_path, is_dir=True)
            return (None, None, sys_slug, "browsing")

        g_stem = clean_system_name(os.path.splitext(os.path.basename(target_path))[0])
        sys_slug = resolve_mister_system(rbf=rbfname, corename=corename, path=target_path, is_dir=False)
        return (target_path, None, sys_slug, "browsing", g_stem)

    def poll(self):
        corename = self._read_tmp("CORENAME")
        rbfname = self._read_tmp("RBFNAME")
        startpath = self._read_tmp("STARTPATH")
        fileselect = self._read_tmp("FILESELECT").lower()
        fullpath = self._read_tmp("FULLPATH")
        currentpath = self._read_tmp("CURRENTPATH")
        osd_visible = self._read_tmp("OSD_VISIBLE")
        gameid = self._read_tmp("GAMEID")

        if not corename and not rbfname and not fileselect:
            return None, True

        # 1. Active OSD File Browser navigation (instant 0ms Pixelcade marquees, 40ms debounce)
        is_browsing_osd = fileselect == "active" and osd_visible != "0"
        if is_browsing_osd:
            browsed_key = self._resolve_osd_cursor_entry(fullpath, currentpath, corename, rbfname)
            if browsed_key is not None:
                return browsed_key, (self._latched_playing is not None)

        # 2. Main Menu (`menu.rbf`) at rest -> stopped
        if corename.upper() == "MENU" or (not corename and rbfname.upper() == "MENU"):
            self._latched_core_sig = ("MENU", "MENU", "")
            self._latched_playing = None
            self._stale_fullpath_on_core_boot = fullpath if fileselect == "selected" else None
            return (None, None, None, "stopped"), False

        # 3. Active Arcade / Console / Computer Core
        core_sig = (corename, rbfname, startpath)
        if self._latched_core_sig != core_sig:
            prev_core = self._latched_core_sig[0] if self._latched_core_sig else ""
            self._latched_core_sig = core_sig
            self._latched_playing = None
            if prev_core and prev_core != corename and fileselect == "selected" and fullpath.lower().endswith(".rbf"):
                self._stale_fullpath_on_core_boot = fullpath

        start_low = startpath.lower()
        full_low = fullpath.lower()
        core_sys = resolve_mister_system(rbf=rbfname, corename=corename, path=startpath, is_dir=True)

        if start_low.endswith(".mra"):
            mra_abs = self._resolve_fat_path(startpath)
            setname, mra_title, mra_rbf = self._parse_mra_cached(mra_abs, fallback_setname=corename)
            sys_slug = resolve_mister_system(rbf=mra_rbf or rbfname, corename=setname, path=mra_abs)
            self._latched_playing = (mra_abs, mra_title, sys_slug, setname)
        elif start_low.endswith(".mgl"):
            mgl_abs = self._resolve_fat_path(startpath)
            sys_slug, g_stem, mgl_title, target_rom = self._parse_mgl_cached(mgl_abs)
            self._latched_playing = (target_rom or mgl_abs, mgl_title, sys_slug, g_stem)
        elif fileselect == "selected" and fullpath and not full_low.endswith(".rbf") and fullpath != self._stale_fullpath_on_core_boot:
            sel_abs = self._resolve_fat_path(fullpath)
            if not os.path.isdir(sel_abs):
                if full_low.endswith(".mra"):
                    setname, mra_title, mra_rbf = self._parse_mra_cached(sel_abs, fallback_setname=corename)
                    sys_slug = resolve_mister_system(rbf=mra_rbf or rbfname, corename=setname, path=sel_abs)
                    self._latched_playing = (sel_abs, mra_title, sys_slug, setname)
                elif full_low.endswith(".mgl"):
                    sys_slug, g_stem, mgl_title, target_rom = self._parse_mgl_cached(sel_abs)
                    self._latched_playing = (target_rom or sel_abs, mgl_title, sys_slug, g_stem)
                else:
                    cand_sys = resolve_mister_system(rbf="", corename="", path=sel_abs, is_dir=False)
                    has_games_folder = "/games/" in sel_abs.replace("\\", "/").lower()
                    if not has_games_folder or _systems_compatible(core_sys, cand_sys):
                        eff_sys = resolve_mister_system(rbf=rbfname, corename=corename, path=sel_abs, is_dir=False)
                        g_stem = clean_system_name(os.path.splitext(os.path.basename(sel_abs))[0])
                        if g_stem:
                            self._latched_playing = (sel_abs, None, eff_sys, g_stem)
        elif self._latched_playing is None and gameid:
            # Direct external launch (e.g. Zaparoo / Remote) where GAMEID is populated without STARTPATH=.mra/.mgl
            m_ser = re.search(r"Serial:\s*([^\s]+)", gameid, re.IGNORECASE)
            serial_id = m_ser.group(1).strip() if m_ser else ""
            rbf_clean = _strip_rbf_date(rbfname)
            if serial_id or (corename and rbf_clean and corename.lower() != rbf_clean.lower()):
                g_stem = clean_system_name(corename if (rbf_clean and corename.lower() != rbf_clean.lower()) else serial_id)
                sys_slug = resolve_mister_system(rbf=rbfname, corename=corename, path=startpath)
                if g_stem:
                    self._latched_playing = (self._resolve_fat_path(startpath) if startpath else g_stem, None, sys_slug, g_stem)

        if self._latched_playing is not None:
            rom_p, g_title, sys_slug, g_stem = self._latched_playing
            if self._is_sam_attract_active():
                return (rom_p, g_title, sys_slug, "browsing", g_stem), False
            return (rom_p, g_title, sys_slug, "playing", g_stem), True

        # Console / Computer core loaded at rest with no ROM mounted yet
        return (None, None, core_sys, "browsing"), False


def patch_mister_ini_text(content):
    """
    Surgically ensures `log_file_entry=1` inside `[MiSTer]` while preserving 100% of existing
    comments, video/core sections, and CRLF/LF line endings. Returns `(new_text, changed_bool)`.
    """
    if not content:
        return ("[MiSTer]\nlog_file_entry=1\n", True)

    nl = "\r\n" if "\r\n" in content else "\n"
    lines = content.splitlines()
    sec_re = re.compile(r"^\s*\[([^\]]+)\]\s*(?:;.*)?$")
    key_re = re.compile(r"^(\s*log_file_entry\s*=\s*)([^;\r\n]*)(;.*)?$", re.IGNORECASE)

    mister_sec_idx = -1
    next_sec_idx = len(lines)
    for idx, line in enumerate(lines):
        m_sec = sec_re.match(line)
        if m_sec:
            if m_sec.group(1).strip().lower() == "mister":
                mister_sec_idx = idx
            elif mister_sec_idx >= 0:
                next_sec_idx = idx
                break

    if mister_sec_idx < 0:
        prefix = f"[MiSTer]{nl}log_file_entry=1{nl}{nl}"
        return (prefix + content, True)

    for idx in range(mister_sec_idx + 1, next_sec_idx):
        m_key = key_re.match(lines[idx])
        if m_key:
            cur_val = m_key.group(2).strip()
            if cur_val == "1":
                return (content, False)
            comment = f" {m_key.group(3).strip()}" if m_key.group(3) else ""
            lines[idx] = f"log_file_entry=1{comment}"
            trailing_nl = nl if content.endswith(("\n", "\r\n")) else ""
            return (nl.join(lines) + trailing_nl, True)

    lines.insert(mister_sec_idx + 1, "log_file_entry=1")
    trailing_nl = nl if content.endswith(("\n", "\r\n")) else nl
    return (nl.join(lines) + trailing_nl, True)


def patch_mister_user_startup_text(content, launcher_path="/media/fat/Scripts/.arcadematrix/arcadematrix_launcher.sh"):
    """Idempotently injects the ArcadeMatrix Sync startup block into MiSTer's `linux/user-startup.sh`."""
    norm = (content or "").replace("\r\n", "\n").replace("\r", "\n")
    norm = re.sub(
        r"\n?# >>> ArcadeMatrix Sync >>>\n.*?# <<< ArcadeMatrix Sync <<<\n?",
        "\n",
        norm,
        flags=re.DOTALL,
    )
    if not norm.strip():
        norm = "#!/bin/sh\n"
    elif not norm.endswith("\n"):
        norm += "\n"

    block = (
        "# >>> ArcadeMatrix Sync >>>\n"
        f"[ -x {launcher_path} ] && {launcher_path} start >/dev/null 2>&1 &\n"
        "# <<< ArcadeMatrix Sync <<<\n"
    )
    return norm + block


def setup_mister_environment(mister_root="/media/fat", tmp_dir="/tmp"):
    """
    Idempotent on-device MiSTer FPGA setup (`--setup-mister`):
      1. Patches `MiSTer.ini` (+ `MiSTer_alt_*.ini` & `INI/*.ini`) for `log_file_entry=1` with `.bak.am` backup.
      2. Updates `linux/user-startup.sh` preserving `tty2oled`, `Zaparoo`, `Remote`, `MiSTer_SAM`, `RA_Helper`.
      3. Installs `Scripts/arcadematrix_sync.sh` OSD helper (`status | restart | stop`).
      4. Triggers non-blocking `load_core /media/fat/menu.rbf` on `/dev/MiSTer_cmd` ONLY if `log_file_entry`
         changed to `1` AND `/tmp/CORENAME == "MENU"` (never interrupts an active game).
    """
    mister_root = os.path.abspath(mister_root)
    tmp_dir = os.path.abspath(tmp_dir)
    scripts_dir = os.path.join(mister_root, "Scripts")
    hidden_dir = os.path.join(scripts_dir, ".arcadematrix")
    linux_dir = os.path.join(mister_root, "linux")
    os.makedirs(hidden_dir, exist_ok=True)
    os.makedirs(linux_dir, exist_ok=True)

    main_ini = os.path.join(mister_root, "MiSTer.ini")
    ini_targets = [main_ini]
    try:
        for fn in sorted(os.listdir(mister_root)):
            low = fn.lower()
            if low.startswith("mister_alt") and low.endswith(".ini"):
                ini_targets.append(os.path.join(mister_root, fn))
    except OSError:
        pass
    ini_subdir = os.path.join(mister_root, "INI")
    if os.path.isdir(ini_subdir):
        try:
            for fn in sorted(os.listdir(ini_subdir)):
                if fn.lower().endswith(".ini"):
                    ini_targets.append(os.path.join(ini_subdir, fn))
        except OSError:
            pass

    main_ini_changed = False
    for ini_p in ini_targets:
        existed = os.path.isfile(ini_p)
        old_txt = ""
        if existed:
            with open(ini_p, "r", encoding="utf-8", errors="surrogateescape") as f:
                old_txt = f.read()
        new_txt, changed = patch_mister_ini_text(old_txt)
        if changed:
            if existed:
                bak_p = f"{ini_p}.bak.am"
                if not os.path.exists(bak_p):
                    with open(bak_p, "w", encoding="utf-8", errors="surrogateescape") as bf:
                        bf.write(old_txt)
            with open(ini_p, "w", encoding="utf-8", errors="surrogateescape") as wf:
                wf.write(new_txt)
            if ini_p == main_ini:
                main_ini_changed = True

    launcher_path = os.path.join(hidden_dir, "arcadematrix_launcher.sh")
    startup_p = os.path.join(linux_dir, "user-startup.sh")
    startup_tpl = os.path.join(linux_dir, "_user-startup.sh")
    startup_old = ""
    if os.path.isfile(startup_p):
        with open(startup_p, "r", encoding="utf-8", errors="ignore") as f:
            startup_old = f.read()
    elif os.path.isfile(startup_tpl):
        with open(startup_tpl, "r", encoding="utf-8", errors="ignore") as f:
            startup_old = f.read()

    startup_new = patch_mister_user_startup_text(startup_old, launcher_path=launcher_path)
    with open(startup_p, "w", encoding="utf-8", newline="\n") as f:
        f.write(startup_new)
    os.chmod(startup_p, 0o755)

    osd_script_p = os.path.join(scripts_dir, "arcadematrix_sync.sh")
    log_p = os.path.join(tmp_dir, "arcadematrix_daemon.log")
    osd_script = (
        "#!/bin/sh\n"
        "# ArcadeMatrix MiSTer FPGA OSD Status & Control Script\n"
        f'LAUNCHER="{launcher_path}"\n'
        f'LOG_FILE="{log_p}"\n'
        'ACTION="${1:-status}"\n'
        'echo "=========================================="\n'
        'echo " ArcadeMatrix MiSTer FPGA Sync"\n'
        f'echo " DMD Host : {DMD_HOST}"\n'
        'echo "=========================================="\n'
        'sh "$LAUNCHER" "$ACTION"\n'
        'if [ "$ACTION" = "status" ] && [ -f "$LOG_FILE" ]; then\n'
        '    echo "------------------------------------------"\n'
        '    tail -n 10 "$LOG_FILE" 2>/dev/null || true\n'
        "fi\n"
    )
    with open(osd_script_p, "w", encoding="utf-8", newline="\n") as f:
        f.write(osd_script)
    os.chmod(osd_script_p, 0o755)

    # Live soft reload of menu.rbf if log_file_entry just transitioned to 1 while idle on MENU
    if main_ini_changed:
        core_p = os.path.join(tmp_dir, "CORENAME")
        cur_core = ""
        if os.path.isfile(core_p):
            try:
                with open(core_p, "r", encoding="utf-8", errors="ignore") as cf:
                    cur_core = cf.read(64).strip()
            except OSError:
                cur_core = ""
        cmd_dev = os.environ.get("AM_MISTER_CMD", "/dev/MiSTer_cmd")
        menu_rbf = os.path.join(mister_root, "menu.rbf")
        if cur_core.upper() == "MENU" and os.path.exists(cmd_dev):
            try:
                flags = os.O_WRONLY | getattr(os, "O_NONBLOCK", 0)
                fd = os.open(cmd_dev, flags)
                try:
                    os.write(fd, f"load_core {menu_rbf}\n".encode("utf-8"))
                finally:
                    os.close(fd)
            except OSError:
                pass


def _is_mister_mode(mode_arg, mister_root):
    m = (mode_arg or "auto").strip().lower()
    if m == "mister":
        return True
    if m in ("es", "emulationstation", "recalbox", "retropie"):
        return False
    if str(TOPIC).strip().lower().endswith("/mister"):
        return True
    return os.path.isfile(os.path.join(mister_root, "MiSTer")) or os.path.isdir(
        os.path.join(mister_root, "_Arcade")
    )


def _parse_cli_args(argv):
    daemon_mode = False
    log_path = None
    mode_arg = "auto"
    mister_root = os.environ.get("AM_MISTER_ROOT", "/media/fat")
    tmp_dir = os.environ.get("AM_TMP_DIR") or os.path.dirname(PID_FILE) or "/tmp"
    setup_mister = False
    i = 1
    while i < len(argv):
        arg = argv[i]
        if arg == "--daemon":
            daemon_mode = True
        elif arg == "--setup-mister":
            setup_mister = True
        elif arg == "--log-file" and (i + 1) < len(argv):
            log_path = argv[i + 1]
            i += 1
        elif arg == "--mode" and (i + 1) < len(argv):
            mode_arg = argv[i + 1]
            i += 1
        elif arg == "--mister-root" and (i + 1) < len(argv):
            mister_root = argv[i + 1]
            i += 1
        elif arg == "--tmp-dir" and (i + 1) < len(argv):
            tmp_dir = argv[i + 1]
            i += 1
        i += 1

    use_mister = _is_mister_mode(mode_arg, mister_root)
    if log_path is None:
        if use_mister:
            log_path = os.path.join(tmp_dir, "arcadematrix_daemon.log")
        elif os.path.isdir("/recalbox/share/userscripts"):
            log_path = DEFAULT_RECALBOX_LOG
    return daemon_mode, log_path, use_mister, mister_root, tmp_dir, setup_mister


def _install_signal_handlers():
    for sig_name in ("SIGHUP", "SIGPIPE"):
        sig = getattr(signal, sig_name, None)
        if sig is not None:
            try:
                signal.signal(sig, signal.SIG_IGN)
            except Exception:
                pass

    def _on_term(signum, _frame):
        if os.path.exists(STOP_FILE):
            log_msg(f"Stop sentinel detected on signal {signum}; exiting cleanly.")
            _mqtt_client.close()
            try:
                if os.path.exists(PID_FILE):
                    os.unlink(PID_FILE)
            except Exception:
                pass
            os._exit(0)
        # During Recalbox rungame / rundemo transitions, external scripts or ES helpers can
        # broadcast SIGTERM/SIGINT; ignore unless explicit stop sentinel is present.
        log_msg(f"Ignored external signal {signum} during EmulationStation transition.")

    for sig_name in ("SIGTERM", "SIGINT"):
        sig = getattr(signal, sig_name, None)
        if sig is not None:
            try:
                signal.signal(sig, _on_term)
            except Exception:
                pass


def main():
    global _log_file_path, PID_FILE, LOCK_FILE, STOP_FILE
    daemon_mode, log_path, use_mister, mister_root, tmp_dir, setup_mister = _parse_cli_args(sys.argv)
    if setup_mister:
        setup_mister_environment(mister_root=mister_root, tmp_dir=tmp_dir)
        return

    if os.environ.get("AM_TMP_DIR") or "--tmp-dir" in sys.argv:
        PID_FILE = os.path.join(tmp_dir, "arcadematrix_daemon.pid")
        LOCK_FILE = os.path.join(tmp_dir, "arcadematrix_daemon.lock")
        STOP_FILE = os.path.join(tmp_dir, "arcadematrix_daemon.stop")

    _log_file_path = log_path
    os.environ["AM_MISTER_ROOT"] = mister_root
    os.environ["AM_TMP_DIR"] = tmp_dir

    if daemon_mode:
        _daemonize(log_path)
    elif hasattr(os, "setsid"):
        try:
            os.setsid()
        except Exception:
            pass

    _install_signal_handlers()

    lock_file_handle = None
    if fcntl is not None:
        try:
            lock_file_handle = open(LOCK_FILE, "w", encoding="utf-8")
            if hasattr(os, "set_inheritable"):
                os.set_inheritable(lock_file_handle.fileno(), False)
            locked = False
            for _ in range(10):
                try:
                    fcntl.flock(lock_file_handle.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
                    locked = True
                    break
                except OSError:
                    time.sleep(0.1)
            if not locked:
                sys.exit(0)
        except SystemExit:
            raise
        except Exception:
            pass

    # Single-instance TCP lock (non-inheritable so child processes never hold port 49132).
    lock_port = int(os.environ.get("AM_DAEMON_LOCK_PORT", "49132"))
    lock_socket = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    try:
        if hasattr(lock_socket, "set_inheritable"):
            lock_socket.set_inheritable(False)
    except Exception:
        pass

    bound = False
    for _ in range(10):
        try:
            lock_socket.bind(("127.0.0.1", lock_port))
            bound = True
            break
        except socket.error:
            time.sleep(0.1)
    if not bound:
        sys.exit(0)

    try:
        with open(PID_FILE, "w", encoding="utf-8") as pf:
            pf.write(f"{os.getpid()}\n")
    except Exception:
        pass

    reader = (
        MiSTerStateReader(mister_root=mister_root, tmp_dir=tmp_dir)
        if use_mister
        else EmulationStationStateReader()
    )
    mode_label = "MiSTer FPGA" if use_mister else "EmulationStation"
    log_msg(
        f"ArcadeMatrix daemon started (pid={os.getpid()}, mode={mode_label}, DMD_HOST={DMD_HOST}, QoS1 persistent MQTT)!"
    )
    resolve_broker(force=True)
    time.sleep(0.15)
    last_state_key = None
    last_sent_key = None
    last_playing_ctx = None
    pending_since = 0.0
    next_retry_at = 0.0

    while True:
        try:
            if os.path.exists(STOP_FILE):
                log_msg("Stop sentinel detected in main loop; exiting cleanly.")
                _mqtt_client.close()
                try:
                    os.unlink(PID_FILE)
                except Exception:
                    pass
                sys.exit(0)

            current_key, keep_playing_session = reader.poll()
            now = time.monotonic()
            if current_key is None:
                refresh_broker_if_stale(now)
                _mqtt_client.tick_keepalive(now)
                reader.wait_next(0.05)
                continue

            if current_key != last_state_key:
                last_state_key = current_key
                pending_since = now
                next_retry_at = 0.0

            debounce_sec = 0.0 if current_key[3] in ("playing", "stopped") else 0.04
            if (now - pending_since) >= debounce_sec and current_key != last_sent_key and now >= next_retry_at:
                gbase = ""
                tclean = ""
                if current_key[3] == "stopped":
                    msg = '{"status": "stopped"}'
                elif current_key[0] is None:
                    msg = json.dumps({"status": "browsing", "system": str(current_key[2]), "type": "system"})
                else:
                    if len(current_key) >= 5 and current_key[4]:
                        gbase = str(current_key[4]).strip()
                    else:
                        gbase = clean_system_name(os.path.splitext(os.path.basename(current_key[0]))[0])
                    sys_str = str(current_key[2])
                    payload_obj = {
                        "status": current_key[3],
                        "game": gbase,
                        "system": sys_str,
                    }
                    if is_virtual_system(sys_str):
                        payload_obj["rom_path"] = str(current_key[0])
                    if current_key[1]:
                        tclean = clean_system_name(current_key[1])
                        if tclean and tclean.lower() != gbase.lower():
                            payload_obj["title"] = tclean
                    msg = json.dumps(payload_obj)

                if publish_event(msg):
                    last_sent_key = current_key
                    if current_key[3] == "playing" and gbase:
                        new_playing_ctx = (str(current_key[2]), gbase, str(current_key[0] or ""), tclean)
                        if new_playing_ctx != last_playing_ctx:
                            last_playing_ctx = new_playing_ctx
                            spawn_companion_sync(
                                "start",
                                system=last_playing_ctx[0],
                                game=last_playing_ctx[1],
                                rom_path=last_playing_ctx[2],
                                title=last_playing_ctx[3],
                            )
                    elif not keep_playing_session and (current_key[3] == "stopped" or last_playing_ctx is not None):
                        ctx = last_playing_ctx or ("", "", "", "")
                        last_playing_ctx = None
                        spawn_companion_sync(
                            "stop",
                            system=ctx[0],
                            game=ctx[1],
                            rom_path=ctx[2],
                        )
                else:
                    next_retry_at = time.monotonic() + 1.0
            else:
                if current_key == last_sent_key:
                    refresh_broker_if_stale(now)
                _mqtt_client.tick_keepalive(now)
        except SystemExit:
            raise
        except Exception as e:
            log_msg("Loop error: " + str(e))

        reader.wait_next(0.05)


if __name__ == "__main__":
    main()
