"""Places sounds in a map as glTF nodes with custom properties.

`build.py` calls this for every map. To change the sounds without rebuilding:
python3 tools/reactor-map/emitters.py crates/viewer/assets/reactor_*.glb
"""
import json
import struct
import sys

# Sound, position in metres (Z up), and the distances at which it is loudest
# and silent. Without a position, the sound is heard everywhere.
EMITTERS = [
    ("ventilation", None, None),
    ("reactor", (0, 17, 4), (4, 40)),
    ("turbine", (-56, 12.8, -2.1), (2, 26)),
    ("turbine", (-56, 23.2, -2.1), (2, 26)),
    ("bubbles", (-64, 18, -1), (3, 28)),
    ("cargo", (57, 19, 3), (10, 45)),
    ("console", (0, 62, 1.8), (1, 14)),
]


def nodes():
    out = []
    for i, (sound, position, distances) in enumerate(EMITTERS):
        node = {"name": f"sound{i}", "extras": {"sound": sound}}
        if position:
            x, y, z = position
            node["translation"] = [x, z, -y]
            node["extras"]["sound_range"] = list(distances)
        out.append(node)
    return out


def place(path):
    """Replaces the sound nodes of a GLB whose nodes are all scene roots."""
    with open(path, "rb") as f:
        data = f.read()
    length = struct.unpack("<I", data[12:16])[0]
    g, rest = json.loads(data[20:20 + length]), data[20 + length:]
    assert not any("children" in node for node in g["nodes"])
    kept = [n for n in g["nodes"] if "sound" not in n.get("extras", {})]
    g["nodes"] = kept + nodes()
    g["scenes"][0]["nodes"] = list(range(len(g["nodes"])))
    head = json.dumps(g, separators=(",", ":")).encode()
    head += b" " * (-len(head) % 4)
    with open(path, "wb") as f:
        f.write(struct.pack("<4sII", b"glTF", 2, 20 + len(head) + len(rest)))
        f.write(struct.pack("<I4s", len(head), b"JSON") + head + rest)


if __name__ == "__main__":
    for name in sys.argv[1:]:
        place(name)
