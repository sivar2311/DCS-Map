"""Small format checks for the offline model readers; no DCS data required."""
import struct
import unittest

import numpy as np

from render_ref_model import identity_detail, meshes
from surface5_material_bindings import bindings


def word(i):
    return struct.pack("<I", i)


def text(value):
    return word(len(value)) + value


def field(name, fmt, stride, payload, offset):
    return (word(1) + text(name) + struct.pack("<HHIQ", fmt, stride, 0, len(payload))
            + offset.to_bytes(6, "little"))


def ref(header, payload=b""):
    prefix = bytearray(64)
    prefix[8:16] = struct.pack("<Q", len(prefix) + len(header))
    return bytes(prefix) + header + payload


class ReferenceTests(unittest.TestCase):
    def test_legacy_inline_material_uses_explicit_model_uvs(self):
        p = struct.pack("<9f", 0, 0, 0, 2, 1, 0, 0, 1, 3)
        uv = struct.pack("<6f", 0, 0, 1, 0, 0, 1)
        tri = struct.pack("<3I", 0, 1, 2)
        header = word(11) + text(b"test(model)&sign") + b"\0"*16
        header += word(2) + text(b"VaryHouseLod4.1") + text(b"Building")
        header += word(1) + text(b"diffuseTexture") + word(0) + word(1) + text(b"roof.tif")
        header += field(b"P", 2, 12, p, 0)
        header += field(b"diffuseTexCoord", 1, 8, uv, len(p))
        header += field(b"TRI", 6, 12, tri, len(p)+len(uv))
        (name, pos, coords, triangles, metadata), = next(meshes(ref(header, p+uv+tri), "test(model)&sign"))
        self.assertEqual(name, "roof.tif")
        self.assertEqual(metadata["category"], "VaryHouseLod4.1")
        np.testing.assert_equal(pos[2], [0, 1, 3])
        np.testing.assert_equal(coords[1], [1, 0])
        np.testing.assert_equal(triangles, [[0, 1, 2]])

    def test_detail_requires_a_unique_identity_transform(self):
        identity = struct.pack("<16f", *np.eye(4).ravel())
        owner = text(b"model_variant") + word(1) + word(1)
        first = owner + text(b"detail: root") + identity
        self.assertEqual(identity_detail(ref(first), "model_variant"), "root")
        self.assertIsNone(identity_detail(ref(first + owner + text(b"detail: other") + identity),
                                          "model_variant"))
        self.assertIsNone(identity_detail(ref(first[:-4] + word(0)), "model_variant"))

    def test_fabric_binding_versions_have_distinct_tails(self):
        data = struct.pack("<16I", 2, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 32)
        assert [record[-1] for record in bindings(data, 0, len(data))] == [None, 32]
        with self.assertRaises(ValueError):
            list(bindings(data + word(0), 0, len(data) + 4))


if __name__ == "__main__":
    unittest.main()
