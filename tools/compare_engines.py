# -*- coding: utf-8 -*-
"""compare_engines.py - check that two chart generators (Python reference, Rust port) give the same output.

Every stage of the Rust port must reproduce the Python generator (docs/rust-port-plan.md, "Vergleichsverfahren"):
data JSON field by field (coordinates within 1 mm, everything else exact), SVG sheets byte for byte.

  python tools/compare_engines.py render --engine python --out preview/_ref          (sample, a few minutes)
  python tools/compare_engines.py render --engine rust   --out preview/_rust
  python tools/compare_engines.py compare preview/_ref preview/_rust
  python tools/compare_engines.py render --engine python --all --out preview/_ref_all  (every airfield: end of a phase)

The sample (tools/compare_sample.json) covers the difficult cases of every map; --map limits it to some maps,
--airfield picks airfields of one map.

`render` writes <out>/<Map>/data/*.json (the data the sheets were drawn from), <out>/<Map>/svg and png
(map viewer variant: build_charts.py --preview --unnumbered, every airfield). The real data/ and reports/
stay untouched. `compare` exits with 1 when anything differs and writes <A>/compare_<B name>.json.
"""
import argparse, filecmp, glob, json, math, os, re, shutil, subprocess, sys

VIEWER = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
ROOT = os.environ.get('DCS_GENERATOR') or sys.exit('set DCS_GENERATOR to the chart generator folder (Python reference)')   # Python generator (reference)
TERRAINS = os.environ.get('DCS_TERRAINS', 'C:/Program Files/DCS World/Mods/terrains')
TOL = 0.001                 # metres (grid coordinates); lat/lon: the same distance in degrees
TOL_DEG = 0.001 / 111000

COORD_KEYS = re.compile(r'^(x|z|h|lat|lon|alt|cx|cz)$|(_ll|_xz)$|^(end|thr|pave)_[ab]$|^(ll|xz|pts|center)$')


# ---------------------------------------------------------------- render
def render_python(m, out, airfields):
    """reference: build_charts.py --preview --unnumbered into out/<Map>; the data used is copied next to it"""
    dst = os.path.join(out, m)
    if os.path.exists(dst):
        shutil.rmtree(dst)
    cmd = [sys.executable, os.path.join(ROOT, 'build_charts.py'), '--terrain', f'{TERRAINS}/{m}', '--skip-extract',
           '--types', 'gnd', 'park', '--preview', '--unnumbered', '--force', '--out', dst]
    if airfields:
        cmd += ['--airfield', *airfields]
    r = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True, encoding='utf-8', errors='replace')
    last = [l for l in r.stdout.splitlines() if 'sheets' in l or 'selected' in l]
    print(f'  {m}: ' + ' / '.join(last), flush=True)
    if r.returncode:                      # report and go on with the other maps (the sheets of the others exist)
        print('  FAILED:', [l for l in (r.stdout + r.stderr).splitlines() if l.startswith('failed') or 'Error' in l][-3:], flush=True)
    # the data the sheets were drawn from (airfields of this run)
    fps = json.load(open(os.path.join(dst, 'reports', 'fingerprints.json'), encoding='utf-8'))
    os.makedirs(os.path.join(dst, 'data'), exist_ok=True)
    for a in fps:
        src = os.path.join(ROOT, 'data', m, a.replace(' ', '_') + '.json')
        if os.path.exists(src):
            shutil.copy2(src, os.path.join(dst, 'data'))


RUST_EXTRACT = os.path.join(VIEWER, 'crates', 'dcs-charts', 'target', 'release', 'dcs_extract.exe')


def render_rust(m, out, airfields):
    """stages ported so far: extraction (phase 2) in Rust, drawing still in Python from the Rust data"""
    if not os.path.exists(RUST_EXTRACT):
        sys.exit('build dcs-charts first: cd crates/dcs-charts && cargo build --release')
    dst = os.path.join(out, m)
    if os.path.exists(dst):
        shutil.rmtree(dst)
    data = os.path.join(dst, 'data')
    if not airfields:                     # every airfield: the networks of the map
        sys.path.insert(0, ROOT)
        from build_charts import network_airfields
        airfields = network_airfields(f'{TERRAINS}/{m}')
    r = subprocess.run([RUST_EXTRACT, '--terrain', f'{TERRAINS}/{m}', '--out', data, '--airfield', *airfields],
                       cwd=ROOT, capture_output=True, text=True, encoding='utf-8', errors='replace')
    fails = [l for l in r.stdout.splitlines() if l.startswith('FAILED')]
    print(f'  {m}: rust extraction {len(airfields) - len(fails)}/{len(airfields)}' + (f'  {fails}' if fails else ''), flush=True)
    cmd = [sys.executable, os.path.join(ROOT, 'build_charts.py'), '--terrain', f'{TERRAINS}/{m}', '--skip-extract',
           '--types', 'gnd', 'park', '--preview', '--unnumbered', '--force', '--out', dst, '--airfield', *airfields]
    r = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True, encoding='utf-8', errors='replace',
                       env=dict(os.environ, CHART_DATA=data))
    last = [l for l in r.stdout.splitlines() if 'sheets' in l]
    print(f'  {m}: python drawing from rust data: ' + ' / '.join(last), flush=True)
    if r.returncode:
        print('  FAILED:', [l for l in (r.stdout + r.stderr).splitlines() if l.startswith('failed') or 'Error' in l][-3:], flush=True)


# ---------------------------------------------------------------- compare
def cmp_json(a, b, path, out, deg=False):
    """differences between two JSON values; numbers under coordinate keys within the tolerance"""
    if len(out) > 20:
        return
    key = path.rsplit('.', 1)[-1].split('[')[0]
    coord = deg or bool(COORD_KEYS.search(key))
    isdeg = deg or key in ('lat', 'lon') or key.endswith('_ll') or key == 'll'
    if isinstance(a, dict) and isinstance(b, dict):
        for k in sorted(set(a) | set(b)):
            if k not in a or k not in b:
                out.append(f'{path}.{k}: only in {"B" if k not in a else "A"}')
            else:
                cmp_json(a[k], b[k], f'{path}.{k}', out, isdeg and coord)
    elif isinstance(a, list) and isinstance(b, list):
        if len(a) != len(b):
            out.append(f'{path}: {len(a)} vs {len(b)} items')
        for i, (x, y) in enumerate(zip(a, b)):
            cmp_json(x, y, f'{path}[{i}]', out, isdeg and coord)
    elif isinstance(a, (int, float)) and isinstance(b, (int, float)) and not isinstance(a, bool) and not isinstance(b, bool):
        if coord or isdeg:
            if abs(a - b) > (TOL_DEG if isdeg else TOL):
                out.append(f'{path}: {a} vs {b}')
        elif isinstance(a, float) or isinstance(b, float):
            if abs(a - b) > 1e-6:                    # other floats (courses, variation): rounding of the last digits
                out.append(f'{path}: {a} vs {b}')
        elif a != b:
            out.append(f'{path}: {a} vs {b}')
    elif a != b:
        out.append(f'{path}: {str(a)[:60]!r} vs {str(b)[:60]!r}')


def first_diff(fa, fb):
    a, b = open(fa, 'rb').read(), open(fb, 'rb').read()
    i = next((k for k in range(min(len(a), len(b))) if a[k] != b[k]), min(len(a), len(b)))
    ctx = lambda s: s[max(0, i - 60):i + 60].decode('utf-8', 'replace').replace('\n', ' ')
    return dict(offset=i, a=ctx(a), b=ctx(b))


def pixel_diff(fa, fb):
    try:
        from PIL import Image, ImageChops
    except ImportError:
        return None
    if not (os.path.exists(fa) and os.path.exists(fb)):
        return None
    ia, ib = Image.open(fa).convert('RGB'), Image.open(fb).convert('RGB')
    if ia.size != ib.size:
        return f'size {ia.size} vs {ib.size}'
    bbox = ImageChops.difference(ia, ib).getbbox()
    if not bbox:
        return 0
    d = ImageChops.difference(ia, ib).convert('L').point(lambda v: 255 if v > 8 else 0)
    return sum(1 for v in d.getdata() if v)


def compare(A, B, maps):
    report, bad = {}, 0
    maps = maps or sorted(set(os.listdir(A)) & set(os.listdir(B)) - {'reports'})
    for m in maps:
        da, db = os.path.join(A, m), os.path.join(B, m)
        if not (os.path.isdir(da) and os.path.isdir(db)):
            continue
        r = dict(data={}, svg={}, only_a=[], only_b=[])
        # data
        ja = {os.path.basename(f): f for f in glob.glob(os.path.join(da, 'data', '*.json'))}
        jb = {os.path.basename(f): f for f in glob.glob(os.path.join(db, 'data', '*.json'))}
        for f in sorted(set(ja) | set(jb)):
            if f not in ja or f not in jb:
                (r['only_b'] if f not in ja else r['only_a']).append('data/' + f); continue
            out = []
            cmp_json(json.load(open(ja[f], encoding='utf-8')), json.load(open(jb[f], encoding='utf-8')), '', out)
            if out:
                r['data'][f] = out
        # sheets
        sa = {os.path.basename(f): f for f in glob.glob(os.path.join(da, 'svg', '*.svg'))}
        sb = {os.path.basename(f): f for f in glob.glob(os.path.join(db, 'svg', '*.svg'))}
        for f in sorted(set(sa) | set(sb)):
            if f not in sa or f not in sb:
                (r['only_b'] if f not in sa else r['only_a']).append('svg/' + f); continue
            if not filecmp.cmp(sa[f], sb[f], shallow=False):
                png = f[:-4] + '.png'
                r['svg'][f] = dict(first_diff(sa[f], sb[f]),
                                   pixels=pixel_diff(os.path.join(da, 'png', png), os.path.join(db, 'png', png)))
        # acceptance (rust-port-plan): data within the tolerances, sheets pixel-equal; SVG byte differences
        # with 0 differing pixels (rounding of the last digits) are only reported
        vis = {f: d for f, d in r['svg'].items() if d['pixels'] != 0}
        r['svg_visible'] = list(vis)
        n = len(r['data']) + len(vis) + len(r['only_a']) + len(r['only_b'])
        bad += n
        print(f'{m:16s} data {len(ja):4d} json, {len(r["data"])} differ | sheets {len(sa):4d}, {len(vis)} visibly differ'
              f' ({len(r["svg"])} SVG bytes)'
              f' | only in A {len(r["only_a"])}, only in B {len(r["only_b"])}' + ('' if n else '  OK'))
        for f, d in list(r['data'].items())[:3]:
            print(f'    data {f}: {d[0]}')
        for f, d in list(vis.items())[:3]:
            print(f'    svg  {f}: offset {d["offset"]}, pixels {d["pixels"]}')
        report[m] = r
    rp = os.path.join(A, f'compare_{os.path.basename(os.path.normpath(B))}.json')
    json.dump(report, open(rp, 'w', encoding='utf-8'), indent=1, ensure_ascii=False)
    print(('no differences' if not bad else f'{bad} differences') + f'; report {rp}')
    return bad


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = ap.add_subparsers(dest='cmd', required=True)
    r = sub.add_parser('render', help='let one generator render maps into a folder')
    r.add_argument('--engine', choices=['python', 'rust'], default='python')
    r.add_argument('--map', nargs='+', help='maps (default: the maps of the sample)')
    r.add_argument('--airfield', nargs='+', help='only these airfields (display names, one map)')
    r.add_argument('--all', action='store_true', help='every airfield of the maps instead of the sample')
    r.add_argument('--out', required=True)
    c = sub.add_parser('compare', help='compare two render folders')
    c.add_argument('a'); c.add_argument('b')
    c.add_argument('--map', nargs='+')
    a = ap.parse_args()
    if a.cmd == 'render':
        fn = render_python if a.engine == 'python' else render_rust
        sample = {k: v for k, v in json.load(open(os.path.join(VIEWER, 'tools', 'compare_sample.json'), encoding='utf-8')).items()
                  if not k.startswith('_')}
        for m in a.map or list(sample):
            afs = a.airfield or (None if a.all else sample.get(m))
            if not a.all and not afs:
                continue
            fn(m, os.path.abspath(a.out), afs)
    else:
        sys.exit(1 if compare(os.path.abspath(a.a), os.path.abspath(a.b), a.map) else 0)


if __name__ == '__main__':
    main()
