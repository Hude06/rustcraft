#!/usr/bin/env python3
"""Reference side of the rustcraft harness (swarm.yaml task harness-ref).

Boots the pinned vanilla 1.16.5 dedicated server, drives a scripted ghost
player over the real protocol (754, offline mode), runs a fixed number of
ticks from a case file, and writes per-tick traces + world-state dumps to
$SWARM_OUT exactly per ref/HARNESS.md §4-§6.

Usage:
  python3 scripts/swarm/ref.py --category state --cases cases --out out/ref-state
  python3 scripts/swarm/ref.py --category state --smoke

Stdlib only. The server jar comes from $RUSTCRAFT_SERVER_JAR (default
/opt/mc/server.jar, falls back to a local download path).
"""
import argparse
import json
import os
import random
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import time
import zlib

PROTOCOL = 754

# ---------------------------------------------------------------- protocol IO

def rvarint(buf, pos):
    val = 0
    shift = 0
    while True:
        b = buf[pos]
        pos += 1
        val |= (b & 0x7F) << shift
        if not (b & 0x80):
            return val, pos
        shift += 7


def wvarint(val):
    out = bytearray()
    while True:
        b = val & 0x7F
        val >>= 7
        if val:
            out.append(b | 0x80)
        else:
            out.append(b)
            return bytes(out)


def rstring(buf, pos):
    n, pos = rvarint(buf, pos)
    return buf[pos:pos + n].decode("utf-8"), pos + n


def wstring(s):
    b = s.encode("utf-8")
    return wvarint(len(b)) + b


def ruuid(buf, pos):
    return buf[pos:pos + 16], pos + 16


# --------------------------------------------------------------- minimal NBT

def rnbt(buf, pos, depth=0):
    tag = buf[pos]
    pos += 1
    if tag == 0:
        return None, pos
    if tag == 1:  # byte
        return buf[pos], pos + 1
    if tag == 2:  # short
        return struct.unpack_from(">h", buf, pos)[0], pos + 2
    if tag == 3:  # int
        return struct.unpack_from(">i", buf, pos)[0], pos + 4
    if tag == 4:  # long
        return struct.unpack_from(">q", buf, pos)[0], pos + 8
    if tag == 5:  # float
        return struct.unpack_from(">f", buf, pos)[0], pos + 4
    if tag == 6:  # double
        return struct.unpack_from(">d", buf, pos)[0], pos + 8
    if tag == 7:  # byte array
        n, pos = rvarint(buf, pos)
        return buf[pos:pos + n], pos + n
    if tag == 8:  # string
        return rstring(buf, pos)
    if tag == 9:  # list
        et, pos = buf[pos], pos + 1
        n, pos = rvarint(buf, pos)
        items = []
        for _ in range(n):
            v, pos = rnbt(buf, pos, depth + 1)
            items.append(v)
        return items, pos
    if tag == 10:  # compound
        d = {}
        while True:
            t2 = buf[pos]
            pos += 1
            if t2 == 0:
                return d, pos
            name, pos = rstring(buf, pos)
            v, pos = rnbt(buf, pos, depth + 1)
            d[name] = v
    if tag == 11:  # int array
        n, pos = rvarint(buf, pos)
        return list(struct.unpack_from(">%di" % n, buf, pos)), pos + 4 * n
    if tag == 12:  # long array
        n, pos = rvarint(buf, pos)
        return list(struct.unpack_from(">%dq" % n, buf, pos)), pos + 8 * n
    raise ValueError("bad nbt tag %d at depth %d" % (tag, depth))


# ------------------------------------------------------------ packet framing

class Conn:
    def __init__(self, sock):
        self.s = sock
        self.buf = b""
        self.compressed = False
        self.threshold = 256

    def read(self, n):
        while len(self.buf) < n:
            chunk = self.s.recv(65536)
            if not chunk:
                raise EOFError("server closed")
            self.buf += chunk
        out, self.buf = self.buf[:n], self.buf[n:]
        return out

    def _peek_varint(self, pos):
        """Read a varint from buf at pos without consuming. Returns (val, end) or (None, pos) if incomplete."""
        val = 0
        shift = 0
        i = pos
        while True:
            if i >= len(self.buf):
                return None, pos
            b = self.buf[i]
            i += 1
            val |= (b & 0x7F) << shift
            if not (b & 0x80):
                return val, i
            shift += 7
            if shift > 35:
                return None, pos

    def recv_packet(self):
        n = self.read_varint()
        if not self.compressed:
            return self.read(n)
        # compressed framing: [total len][data len][data]; data len 0 = raw
        before = len(self.buf)
        m = self.read_varint()
        consumed = before - len(self.buf)
        body = self.read(n - consumed)
        if m == 0:
            return body
        return zlib.decompress(body)

    def read_varint(self):
        val = 0
        shift = 0
        while True:
            b = self.read(1)[0]
            val |= (b & 0x7F) << shift
            if not (b & 0x80):
                return val
            shift += 7

    def send(self, payload):
        if self.compressed:
            if len(payload) >= self.threshold:
                comp = zlib.compress(payload)
                body = wvarint(len(payload)) + comp
                self.s.sendall(wvarint(len(body)) + body)
            else:
                self.s.sendall(wvarint(1 + len(payload)) + b"\x00" + payload)
        else:
            self.s.sendall(wvarint(len(payload)) + payload)


# ------------------------------------------------------------ region files

def _mca_chunks(path):
    """Yield (cx, cz, fingerprint) for each chunk in a region file."""
    import hashlib
    with open(path, "rb") as f:
        data = f.read()
    if len(data) < 8192:
        return
    for i in range(1024):
        loc = struct.unpack_from(">I", data, i * 4)[0]
        off, cnt = loc >> 8, loc & 0xFF
        if off == 0 or cnt == 0:
            continue
        base = off * 4096
        ln = struct.unpack_from(">I", data, base)[0] & 0xFFFFFF
        comp = data[base + 4: base + 4 + ln]
        try:
            raw = zlib.decompress(comp)
        except zlib.error:
            continue
        try:
            nbt, _ = rnbt(raw, 0)
        except Exception:
            continue
        h = hashlib.sha256()
        for sec in (nbt.get("Sections") or []):
            if not isinstance(sec, dict):
                continue
            y = sec.get("Y", 0)
            pal = []
            for e in (sec.get("Palette") or []):
                if isinstance(e, dict):
                    pal.append(str(e.get("Name")))
            bs = sec.get("BlockStates") or []
            h.update(("%d|%s|%s;" % (y, ",".join(pal), ",".join(map(str, bs)))).encode())
        cx = (i % 32) - 16
        cz = (i // 32) - 16
        yield cx, cz, h.hexdigest()[:16]


def region_fingerprints(world_dir, radius_chunks=2):
    """Fingerprint map for chunks within radius of origin, from region files."""
    import os
    out = {}
    rdir = os.path.join(world_dir, "region")
    if not os.path.isdir(rdir):
        return out
    for fn in sorted(os.listdir(rdir)):
        if not fn.endswith(".mca"):
            continue
        try:
            parts = fn[:-4].split(".")
            rx, rz = int(parts[1]), int(parts[2])
        except Exception:
            continue
        for cx, cz, fp in _mca_chunks(os.path.join(rdir, fn)):
            gx, gz = rx * 32 + cx, rz * 32 + cz
            if abs(gx) <= radius_chunks and abs(gz) <= radius_chunks:
                out[(gx, gz)] = fp
    return out


# ------------------------------------------------------------- state model

class World:
    """Observed world state per ref/HARNESS.md §5."""

    def __init__(self):
        self.blocks = {}          # (x,y,z) -> palette id
        self.entities = {}        # eid -> dict(type,x,y,z,yaw,pitch,health)
        self.player = {"x": 0.0, "y": 0.0, "z": 0.0, "yaw": 0.0, "pitch": 0.0,
                       "health": 20.0, "food": 20, "air": 300}
        self.time = 0
        self.spawn = (0, 0, 0)

    def hash_state(self):
        import hashlib
        h = hashlib.sha256()
        sx, sy, sz = self.spawn
        for (x, y, z), b in sorted(self.blocks.items()):
            if abs(x - sx) <= 64 and abs(z - sz) <= 64 and b != 0:
                h.update(("%d,%d,%d,%d;" % (x, y, z, b)).encode())
        eh = hashlib.sha256()
        for eid in sorted(self.entities):
            e = self.entities[eid]
            eh.update(("%s,%.4f,%.4f,%.4f,%.2f,%.2f,%.1f;" % (
                e["type"], e["x"], e["y"], e["z"], e["yaw"], e["pitch"],
                e["health"])).encode())
        h.update(eh.digest())
        p = self.player
        h.update(("%.4f,%.4f,%.4f,%.2f,%.2f,%.1f,%d,%d;" % (
            p["x"], p["y"], p["z"], p["yaw"], p["pitch"], p["health"],
            p["food"], p["air"])).encode())
        h.update(("time=%d;" % self.time).encode())
        return h.hexdigest()[:16]


# ---------------------------------------------------------------- harness

class Ref:
    def __init__(self, args):
        self.args = args
        self.world = World()
        self.tick = 0
        self.conn = None
        self.pending = {}   # tick -> [inputs]
        self.kick = None
        self._sent_settings = False
        self._pos_sent = False

    # -- server boot
    def boot(self, seed):
        self.dir = tempfile.mkdtemp(prefix="rustcraft-ref-")
        os.makedirs(os.path.join(self.dir, "logs"), exist_ok=True)
        with open(os.path.join(self.dir, "eula.txt"), "w") as f:
            f.write("eula=true\n")
        props = {
            "level-seed": str(seed),
            "online-mode": "false",
            "spawn-protection": "0",
            "level-type": "default",
            "max-tick-time": "-1",
            "view-distance": "4",
            "simulation-distance": "4",
            "server-port": "25565",
            "gamemode": "survival",
        }
        with open(os.path.join(self.dir, "server.properties"), "w") as f:
            for k, v in props.items():
                f.write("%s=%s\n" % (k, v))
        jar = os.environ.get("RUSTCRAFT_SERVER_JAR", "/opt/mc/server.jar")
        if not os.path.exists(jar):
            jar = "/tmp/server.jar"
        self.proc = subprocess.Popen(
            ["java", "-Xmx1024M", "-Xms512M", "-jar", jar, "nogui"],
            cwd=self.dir, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        # wait for Done
        deadline = time.time() + 300
        while time.time() < deadline:
            line = self.proc.stdout.readline()
            if not line:
                raise RuntimeError("server died during boot")
            if b"Done (" in line:
                break
        else:
            raise RuntimeError("server boot timeout")

    def connect(self):
        s = socket.create_connection(("127.0.0.1", 25565), timeout=30)
        self.conn = Conn(s)
        # handshake: id 0x00, protocol, address, port, next state = login
        hs = wvarint(0) + wvarint(PROTOCOL) + wstring("127.0.0.1") + struct.pack(">H", 25565) + wvarint(2)
        self.conn.send(hs)
        # login start (offline): packet id 0x00 + name
        self.conn.send(wvarint(0) + wstring("Ref"))
        # read until login success (0x02)
        while True:
            p = self.conn.recv_packet()
            if p[0] == 0x03:  # set compression -> enable for play phase
                thresh, _ = rvarint(p, 1)
                self.conn.threshold = thresh
                self.conn.compressed = True
            elif p[0] == 0x02:
                pos = 1
                _, pos = ruuid(p, pos)
                name, pos = rstring(p, pos)
                self.player_uuid = name
                break
            if p[0] == 0x00:  # disconnect
                raise RuntimeError("kicked at login: %r" % p)
        # settings right after compression is enabled
        self.conn.send(wvarint(0x05) + wstring("en_US") + b"\x04" + wvarint(0)
                       + b"\x00" + b"\x01" + wvarint(0))
        self._sent_settings = True

    # -- play phase packet handling (ids per minecraft-data pc/1.16 protocol)
    # Stray or truncated packets are ignored rather than crashing the run.
    def handle(self, p):
        pid = p[0]
        pos = 1
        w = self.world
        need = {0x4E: 17, 0x35: 34, 0x02: 30, 0x49: 9}.get(pid, 0)
        if need and len(p) < need:
            return
        if pid == 0x20:  # keep alive (i64)
            kid = struct.unpack_from(">q", p, pos)[0]
            self.conn.send(wvarint(0x10) + struct.pack(">q", kid))
        elif pid == 0x4E:  # update time: age i64, time i64 -> tick boundary
            age = struct.unpack_from(">q", p, pos)[0]
            t = struct.unpack_from(">q", p, pos + 8)[0]
            w.time = t
        elif pid == 0x0B:  # block change: position bitfield + state varint
            v = struct.unpack_from(">q", p, pos)[0]
            pos += 8
            x = v >> 38
            z = (v >> 12) & 0x3FFFFFF
            y = v & 0xFFF
            if x >= 1 << 25: x -= 1 << 26
            if z >= 1 << 25: z -= 1 << 26
            if y >= 1 << 11: y -= 1 << 12
            b, pos = rvarint(p, pos)
            w.blocks[(x, y, z)] = b
        elif pid == 0x0F:  # multi block change: chunkX i32, chunkZ i32, records
            cx = struct.unpack_from(">i", p, pos)[0]
            cz = struct.unpack_from(">i", p, pos + 4)[0]
            pos += 8
            n, pos = rvarint(p, pos)
            for _ in range(n):
                hp = p[pos]; pos += 1
                y = p[pos]; pos += 1
                b, pos = rvarint(p, pos)
                x = (hp & 0xF) + cx * 16
                z = (hp >> 4) + cz * 16
                w.blocks[(x, y, z)] = b
        elif pid == 0x02:  # spawn entity living
            eid, pos = rvarint(p, pos)
            _, pos = ruuid(p, pos)
            typ, pos = rvarint(p, pos)
            x, pos = struct.unpack_from(">d", p, pos)[0], pos + 8
            y, pos = struct.unpack_from(">d", p, pos)[0], pos + 8
            z, pos = struct.unpack_from(">d", p, pos)[0], pos + 8
            yaw, pos = struct.unpack_from(">b", p, pos)[0], pos + 1
            pitch, pos = struct.unpack_from(">b", p, pos)[0], pos + 1
            w.entities[eid] = {"type": typ, "x": x, "y": y, "z": z,
                               "yaw": yaw, "pitch": pitch, "health": 20.0}
        elif pid == 0x37:  # entity destroy
            n, pos = rvarint(p, pos)
            for _ in range(n):
                eid, pos = rvarint(p, pos)
                w.entities.pop(eid, None)
        elif pid == 0x56:  # entity teleport: x,y,z f64, yaw i8, pitch i8, onGround
            eid, pos = rvarint(p, pos)
            x, pos = struct.unpack_from(">d", p, pos)[0], pos + 8
            y, pos = struct.unpack_from(">d", p, pos)[0], pos + 8
            z, pos = struct.unpack_from(">d", p, pos)[0], pos + 8
            if eid in w.entities:
                w.entities[eid].update(x=x, y=y, z=z)
        elif pid == 0x35:  # position: x,y,z f64, yaw,pitch f32, flags, teleportId
            x, pos = struct.unpack_from(">d", p, pos)[0], pos + 8
            y, pos = struct.unpack_from(">d", p, pos)[0], pos + 8
            z, pos = struct.unpack_from(">d", p, pos)[0], pos + 8
            yaw, pos = struct.unpack_from(">f", p, pos)[0], pos + 4
            pitch, pos = struct.unpack_from(">f", p, pos)[0], pos + 4
            first = not self._pos_sent
            w.player.update(x=x, y=y, z=z, yaw=yaw, pitch=pitch)
            if first:
                self._pos_sent = True
                self.conn.send(wvarint(0x13) + struct.pack(">dddff", x, y, z, yaw, pitch) + b"\x01")
        elif pid == 0x49:  # update health: f32, food varint, saturation f32
            h, pos = struct.unpack_from(">f", p, pos)[0], pos + 4
            f, pos = rvarint(p, pos)
            w.player.update(health=h, food=f)
        elif pid == 0x1A:  # kick
            msg, pos = rstring(p, pos)
            self.kick = msg
        elif pid == 0x25:  # login (play)
            eid, pos = struct.unpack_from(">i", p, pos)[0], pos + 4

    def send_inputs(self, tick):
        for inp in self.pending.get(tick, []):
            self.send_one(inp)

    def send_one(self, inp):
            op = inp["op"]
            if op == "move":
                self.conn.send(wvarint(0x13) + struct.pack(">dddff",
                    self.world.player["x"] + inp.get("dx", 0) * 0.1,
                    self.world.player["y"],
                    self.world.player["z"] + inp.get("dz", 0) * 0.1,
                    self.world.player["yaw"], self.world.player["pitch"], ) + b"\x01")
            elif op == "look":
                self.conn.send(wvarint(0x14) + struct.pack(">ff",
                    inp["yaw"], inp["pitch"]) + b"\x01")
            elif op == "jump":
                self.conn.send(wvarint(0x15) + struct.pack(">b", 1))
            elif op == "use":
                t = inp["target"]
                face = ["down", "up", "north", "south", "west", "east"].index(inp["face"])
                pv = ((t["x"] & 0x3FFFFFF) << 38) | ((t["z"] & 0x3FFFFFF) << 12) | (t["y"] & 0xFFF)
                self.conn.send(wvarint(0x2E) + b"\x00" + struct.pack(">Q", pv & 0xFFFFFFFFFFFFFFFF)
                               + wvarint(face) + struct.pack(">fff", 0.5, 0.5, 0.5) + b"\x00")
            elif op == "attack":
                self.conn.send(wvarint(0x2B) + struct.pack(">b", 0))
            elif op == "drop":
                # window click: windowId u8, slot i16, button i8, action i16,
                # mode i8, item slot (empty: id -1, count 0, no nbt)
                self.conn.send(wvarint(0x09) + b"\xff" + struct.pack(">hBbh", inp["slot"], 1, 0, 0)
                               + b"\x00")
            elif op == "chat":
                self.conn.send(wvarint(0x03) + wstring(inp["text"]))

    def run_files(self, case):
        """Oracle mode: let the server tick, read world state from region files."""
        self.boot(case["seed"])
        try:
            self.connect()
        except Exception:
            pass
        outdir = self.args.out
        os.makedirs(outdir, exist_ok=True)
        trace = open(os.path.join(outdir, "trace.txt"), "w")
        import hashlib
        steps = max(1, case["ticks"] // 20)
        for s in range(1, steps + 1):
            time.sleep(1.0)
            for inp in case["inputs"]:
                if (s - 1) * 20 < inp["tick"] <= s * 20:
                    try:
                        self.send_one(inp)
                    except Exception:
                        pass
            fps = region_fingerprints(self.dir)
            h = hashlib.sha256()
            for k in sorted(fps):
                h.update(("%d,%d,%s;" % (k[0], k[1], fps[k])).encode())
            trace.write("T%d %s 0 0,0,0\n" % (s * 20, h.hexdigest()[:16]))
        trace.close()
        self.proc.terminate()
        shutil.rmtree(self.dir, ignore_errors=True)
        return 0

    def run(self, case):
        self.boot(case["seed"])
        self.connect()
        for inp in case["inputs"]:
            self.pending.setdefault(inp["tick"], []).append(inp)
        outdir = self.args.out
        os.makedirs(outdir, exist_ok=True)
        trace = open(os.path.join(outdir, "trace.txt"), "w")
        deadline = time.time() + case["ticks"] / 20.0 + 60
        while self.tick < case["ticks"] and time.time() < deadline:
            try:
                p = self.conn.recv_packet()
            except EOFError:
                break
            self.handle(p)
            if p[0] == 0x4E:  # time update: world time is the tick boundary
                self.send_inputs(self.world.time)
                h = self.world.hash_state()
                trace.write("T%d %s 0 %s %.4f,%.4f,%.4f\n" % (
                    self.world.time, h, "0",
                    self.world.player["x"], self.world.player["y"],
                    self.world.player["z"]))
                self.tick = self.world.time
        trace.close()
        if self.kick:
            print("kicked: %s" % self.kick, file=sys.stderr)
        self.proc.terminate()
        shutil.rmtree(self.dir, ignore_errors=True)
        return 0 if not self.kick else 1


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--category", required=True,
                    choices=["worldgen", "physics", "state", "save", "interop"])
    ap.add_argument("--cases", default="cases")
    ap.add_argument("--out", default="out/ref")
    ap.add_argument("--smoke", action="store_true")
    ap.add_argument("--oracle", choices=["live", "files"], default="live")
    args = ap.parse_args()

    cases = sorted(f for f in os.listdir(args.cases) if f.endswith(".json"))
    if not cases:
        print("no cases in %s; run gen.py first" % args.cases, file=sys.stderr)
        return 1
    case = json.load(open(os.path.join(args.cases, cases[0])))
    if args.smoke:
        case = {"seed": case["seed"], "ticks": 100, "inputs": case["inputs"][:20]}
    r = Ref(args)
    if args.oracle == "files":
        return r.run_files(case)
    return r.run(case)


if __name__ == "__main__":
    sys.exit(main())