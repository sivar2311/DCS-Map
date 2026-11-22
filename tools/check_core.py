# -*- coding: utf-8 -*-
"""check_core.py - do the Rust readers (dcs-core) read the DCS files like the Python readers (extract/)?

For every airfield of the sample (tools/compare_sample.json) both sides dump what they read around the airfield:
taxi network (edges, nodes), rn4 runway ends, scene objects within 1500 m, ground mesh triangles within 1000 m
(count and mean height per TRITYPE), projection and magnetic variation at the centre, beacons, radio, towns and
the ME map meshes per category. Numbers are rounded to 6 decimals; the check allows 2e-6.

  python tools/check_core.py [--map Caucasus] [--keep]
(builds dcs-core/target/release/core_dump.exe first: cargo build --release in dcs-core)
"""
import argparse, json, os, subprocess, sys

VIEWER = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
ROOT = os.environ.get('DCS_GENERATOR') or sys.exit('set DCS_GENERATOR to the chart generator folder (Python reference)')   # Python generator (reference)
sys.path[:0] = [ROOT, os.path.join(ROOT, 'extract')]
TERRAINS = os.environ.get('DCS_TERRAINS', 'C:/Program Files/DCS World/Mods/terrains')
EXE = os.path.join(VIEWER, 'crates', 'dcs-core', 'target', 'release', 'core_dump.exe')

import dcs_extract as X                     # noqa: E402
import map_sup5                             # noqa: E402
from magvar import cof_path, declination    # noqa: E402
from projection import Projection           # noqa: E402
from scn5_reader import Scene               # noqa: E402
from surface5_reader import Surface         # noqa: E402

r6 = lambda v: None if v is None else round(v * 1e6) / 1e6


def py_dump(terrain, name, code, disp, cache):
    rn5 = os.path.join(terrain, 'AirfieldsTaxiways', name + '.rn5')
    cx, cz = X.net_center(terrain, name)
    out = {'net_center': [r6(cx), r6(cz)]}
    edges, nodes, _te, _tn = X.read_rn5(rn5, cx, cz)
    out['edges'] = [dict(index=e['index'], type=e['type'], node_a=e['node_a'], node_b=e['node_b'],
                         pts=[[r6(p[0]), r6(p[1]), r6(p[2])] for p in e['pts']]) for e in edges]
    out['nodes'] = [dict(index=n['index'], type=n['type'], name=n['name'], x=r6(n['x']), z=r6(n['z']), h=r6(n['h']),
                         heading_grid=n['heading_grid'], edges=n['edges']) for n in nodes]
    rn4 = os.path.join(terrain, 'AirfieldsTaxiways', name + '.rn4')
    out['rn4_ends'] = [[d, r6(x), r6(z), r6(h)] for d, x, z, h in (X.read_rn4_ends(rn4) if os.path.exists(rn4) else [])]
    import glob
    if 'scene' not in cache:
        cache['scene'] = Scene(glob.glob(os.path.join(terrain, 'Scenes', '*.scn5'))[0])
        cache['surface'] = Surface(glob.glob(os.path.join(terrain, 'surface', '*.surface5'))[0])
        cache['proj'] = Projection(terrain)
    sc = cache['scene']
    q = sorted(sc.query(cx - 1500, cz - 1500, cx + 1500, cz + 1500), key=lambda i: (i['model'], i['x'], i['z'], i['y']))
    out['scene_version'] = sc.version
    out['scene_models'] = len(sc.names)
    out['scene'] = [[i['model'], r6(i['x']), r6(i['y']), r6(i['z']), r6(i['heading'])] for i in q]
    tri = {}
    for t, p in cache['surface'].iter_triangles(cx - 1000, cz - 1000, cx + 1000, cz + 1000):
        e = tri.setdefault(t, [0, 0.0]); e[0] += 1; e[1] += p[0][1] + p[1][1] + p[2][1]
    out['surface'] = {str(t): [n, round(h / 3 / n)] for t, (n, h) in sorted(tri.items())}
    lat, lon = cache['proj'].to_ll(cx, cz)
    out['to_ll'] = [r6(lat), r6(lon)]
    cof = cof_path(terrain)
    out['magvar'] = [r6(declination(lat, lon, y, cof)) for y in (1985.0, 1999.41, 2016.5, 2024.4)]
    out['beacons'] = [[b['airfield'], b['id'], b['type'], b['callsign'], r6(b['freq_hz']), b['channel'], r6(b['direction']),
                       r6(b['x']), r6(b['alt']), r6(b['z']), r6(b['lat']), r6(b['lon'])] for b in X.read_beacons(terrain)]
    out['radio'] = {k: r6(v) for k, v in sorted(X.read_radio(terrain, disp, keys=tuple(k for k in (code, disp) if k)).items())}
    tw = map_sup5.read_towns(terrain)
    out['towns'] = [len(tw), [[t['name'], r6(t['lat']), r6(t['lon'])] for t in tw[:5]]]
    mp = [p for p in (os.path.join(terrain, d, os.path.basename(terrain) + '.sup5') for d in ('map', 'Map')) if os.path.exists(p)]
    if mp:
        if 'sup5' not in cache:
            c = {}
            for bl in map_sup5.read(mp[0]):
                e = c.setdefault(f"{bl['cat']}:{bl['color']}", [0, 0]); e[0] += 1; e[1] += len(bl['idx'])
            cache['sup5'] = dict(sorted(c.items()))
        out['sup5'] = cache['sup5']
    return out


def diff(a, b, path, out):
    if len(out) > 12:
        return
    if isinstance(a, dict) and isinstance(b, dict):
        for k in sorted(set(a) | set(b)):
            if k not in a or k not in b:
                out.append(f'{path}.{k}: only in {"rust" if k not in a else "python"}')
            else:
                diff(a[k], b[k], f'{path}.{k}', out)
    elif isinstance(a, list) and isinstance(b, list):
        if len(a) != len(b):
            out.append(f'{path}: {len(a)} (python) vs {len(b)} (rust) items')
        for i, (x, y) in enumerate(zip(a, b)):
            diff(x, y, f'{path}[{i}]', out)
    elif isinstance(a, (int, float)) and isinstance(b, (int, float)) and not isinstance(a, bool):
        if abs(a - b) > 2e-6:
            out.append(f'{path}: {a} (python) vs {b} (rust)')
    elif a != b:
        out.append(f'{path}: {str(a)[:60]!r} (python) vs {str(b)[:60]!r} (rust)')


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument('--map', nargs='+')
    a = ap.parse_args()
    if not os.path.exists(EXE):
        sys.exit('build dcs-core first: cd crates/dcs-core && cargo build --release')
    sample = {k: v for k, v in json.load(open(os.path.join(VIEWER, 'tools', 'compare_sample.json'), encoding='utf-8')).items()
              if not k.startswith('_')}
    bad = 0
    for m, afs in sample.items():
        if a.map and m not in a.map:
            continue
        terrain = f'{TERRAINS}/{m}'
        pre = json.load(open(os.path.join(ROOT, 'presets', m + '.json'), encoding='utf-8')) if os.path.exists(os.path.join(ROOT, 'presets', m + '.json')) else {}
        inv = {v: k for k, v in pre.get('names', {}).items()}
        cache = {}
        for disp in afs:
            name = inv.get(disp, disp)
            code = pre.get('icao', {}).get(disp) or pre.get('highway', {}).get(disp) or ''
            py = py_dump(terrain, name, code, disp, cache)
            r = subprocess.run([EXE, terrain, name, code, disp], capture_output=True, text=True, encoding='utf-8')
            if r.returncode:
                print(f'{m:15s} {disp:28s} RUST FAILED: {r.stderr.strip()[-300:]}'); bad += 1; continue
            rs = json.loads(r.stdout)
            out = []
            diff(py, rs, '', out)
            sizes = f"edges {len(py['edges'])}, nodes {len(py['nodes'])}, scene {len(py['scene'])}, beacons {len(py['beacons'])}"
            print(f'{m:15s} {disp:28s} ' + ('OK  ' + sizes if not out else f'{len(out)} differences'), flush=True)
            for o in out[:6]:
                print('     ', o)
            bad += bool(out)
    print('no differences' if not bad else f'{bad} airfields with differences')
    sys.exit(1 if bad else 0)


if __name__ == '__main__':
    main()
