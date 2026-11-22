# -*- coding: utf-8 -*-
"""check_gnd.py - Rust port phases 4 and 5: all sheets (GND, hold positions, PAR) of dcs-charts (dcs_gnd) against the Python reference set.

Draws every sheet of the sample (tools/compare_sample.json) with the Rust generator from the
reference data (preview/_ref/<Map>/data) and compares them with the reference sheets in preview/_ref/<Map>:
SVG byte for byte (reported), PNG pixel for pixel (acceptance).

  python tools/check_gnd.py [--ref preview/_ref] [--out preview/_rust_gnd]   (cargo build --release in dcs-charts first)
"""
import argparse, glob, json, os, subprocess, sys

VIEWER = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
ROOT = os.environ.get('DCS_GENERATOR') or sys.exit('set DCS_GENERATOR to the chart generator folder (Python reference)')   # Python generator (reference)
EXE = os.path.join(VIEWER, 'crates', 'dcs-charts', 'target', 'release', 'dcs_gnd.exe')
TERRAINS = os.environ.get('DCS_TERRAINS', r'C:\Program Files\DCS World\Mods\terrains')


def same_pixels(a, b):
    from PIL import Image, ImageChops
    ia, ib = Image.open(a).convert('RGBA'), Image.open(b).convert('RGBA')
    return ia.size == ib.size and ImageChops.difference(ia, ib).getbbox() is None


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--ref', default=os.path.join(ROOT, 'preview', '_ref'))
    ap.add_argument('--out', default=os.path.join(ROOT, 'preview', '_rust_gnd'))
    a = ap.parse_args()
    if not os.path.exists(EXE):
        sys.exit('build dcs-charts first: cd crates/dcs-charts && cargo build --release')
    sample = {k: v for k, v in json.load(open(os.path.join(VIEWER, 'tools', 'compare_sample.json'), encoding='utf-8')).items()
              if not k.startswith('_')}
    bad = 0
    for m, afs in sample.items():
        ref, out = os.path.join(a.ref, m), os.path.join(a.out, m)
        subprocess.run([EXE, '--map', m, '--terrain', os.path.join(TERRAINS, m), '--out', out, '--unnumbered', '--force',
                        '--airfield', *afs],
                       env=dict(os.environ, CHART_DATA=os.path.join(ref, 'data')), check=True, capture_output=True)
        for f in sorted(glob.glob(os.path.join(out, 'svg', '*.svg'))):
            n = os.path.basename(f)[:-4]
            rs, rp = os.path.join(ref, 'svg', n + '.svg'), os.path.join(ref, 'png', n + '.png')
            if not os.path.exists(rs):
                print(f'{m:15s} {n:45s} not in the reference set'); bad += 1; continue
            svg = open(f, 'rb').read() == open(rs, 'rb').read()
            png = same_pixels(os.path.join(out, 'png', n + '.png'), rp)
            print(f'{m:15s} {n:45s} svg {"same" if svg else "DIFF"}  png {"same" if png else "DIFF"}')
            bad += not png
        for rs in glob.glob(os.path.join(ref, 'svg', '*.svg')):
            if not os.path.exists(os.path.join(out, 'svg', os.path.basename(rs))):
                print(f'{m:15s} {os.path.basename(rs)[:-4]:45s} missing in the Rust set'); bad += 1
    print('no differences' if not bad else f'{bad} sheets with differences')
    sys.exit(1 if bad else 0)


if __name__ == '__main__':
    main()
