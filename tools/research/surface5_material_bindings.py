"""Inspect the material bindings between the surface5 material and UV tables.

Offsets here are a probe for the recorded GermanyColdWar build, not a
production format detector. Run with that terrain's surface5 path.
"""
import argparse
import mmap
import struct


def texture_arrays(data, start):
    p = start

    def word():
        nonlocal p
        value = struct.unpack_from("<I", data, p)[0]
        p += 4
        return value

    def name():
        nonlocal p
        size = word()
        value = data[p:p + size].decode("ascii")
        p += size
        return value

    arrays = []
    for _ in range(word()):
        if word() != 1:
            raise ValueError("unrecognized texture array tag")
        key = name()
        arrays.append((key, [name() for _ in range(word())]))
        if word() != 0:
            raise ValueError("unrecognized texture array tail")
    return arrays, p


def bindings(data, start, end):
    p = start

    def array(fmt, width, count):
        nonlocal p
        size = 4 * width * count
        if count < 0 or p + size > end:
            raise ValueError(f"array outside binding table at {p}")
        result = struct.unpack_from(f"<{width * count}{fmt}", data, p)
        p += size
        return result

    def word():
        return array("i", 1, 1)[0]

    count = word()
    for i in range(count):
        tag, extra = array("i", 1, 2)
        if tag not in (0, 1):
            raise ValueError(f"binding {i} has tag {tag} at {p-8}")
        vectors = array("f", 4, word())
        floats = array("f", 1, word())
        ints = array("i", 1, word())
        texture_count = word()
        fields = array("i", 6, texture_count)
        textures = tuple(fields[j:j+6] for j in range(0, len(fields), 6))
        manifolds = array("i", 1, word())
        # The older tag-0 records observed in Persian Gulf end after the
        # manifold indices. Keep the exact end check across either layout.
        tail = word() if tag == 1 else None
        yield i, extra, vectors, floats, ints, textures, manifolds, tail
    if p != end:
        raise ValueError(f"table ended at {p}, expected {end}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("surface")
    parser.add_argument("ids", nargs="*", type=int)
    args = parser.parse_args()
    with open(args.surface, "rb") as f, mmap.mmap(f.fileno(), 0, access=mmap.ACCESS_READ) as data:
        count = 0
        for record in bindings(data, 240237982, 277011430):
            if record[0] in args.ids:
                print(record)
            count += 1
        print(f"Parsed {count} material binding records")
        arrays, end = texture_arrays(data, 277011430)
        print(f"Texture arrays end at {end}: {[(key, len(names)) for key, names in arrays]}")


if __name__ == "__main__":
    main()
