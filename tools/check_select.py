# -*- coding: utf-8 -*-
"""check_select.py - Rust port phase 3: selection and naming of dcs-charts against the Python generator.

For every airfield of the sample (tools/compare_sample.json): review entry (viewer and repository selection),
code, title, file name stem, chart number, reference point, elevation and grid convergence; Python from
build_charts.review_entry and render.gnd.chart.GndChart, Rust from dcs-charts/target/release/dcs_select.exe.

  python tools/check_select.py      (cargo build --release in dcs-charts first)
"""
import json, os, subprocess, sys

VIEWER = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
ROOT = os.environ.get('DCS_GENERATOR') or sys.exit('set DCS_GENERATOR to the chart generator folder (Python reference)')   # Python generator (reference)
sys.path[:0] = [ROOT, os.path.join(VIEWER, 'tools')]
EXE = os.path.join(VIEWER, 'crates', 'dcs-charts', 'target', 'release', 'dcs_select.exe')

from build_charts import review_entry          # noqa: E402
from compare_engines import cmp_json           # noqa: E402
import render.common.base as B                 # noqa: E402
from render.gnd.chart import GndChart          # noqa: E402


def main():
    if not os.path.exists(EXE):
        sys.exit('build dcs-charts first: cd crates/dcs-charts && cargo build --release')
    sample = {k: v for k, v in json.load(open(os.path.join(VIEWER, 'tools', 'compare_sample.json'), encoding='utf-8')).items()
              if not k.startswith('_')}
    bad = 0
    for m, afs in sample.items():
        review = json.load(open(os.path.join(ROOT, 'reports', m, 'runway_review.json'), encoding='utf-8'))
        B.CHARTED = {k for k, v in review.items() if v.get('chart')}
        B.DATA_DIR = os.path.join(ROOT, 'data', m)
        rs = json.loads(subprocess.run([EXE, '--map', m, '--airfield', *afs], capture_output=True, text=True, encoding='utf-8').stdout)
        for a in afs:
            d = json.load(open(os.path.join(B.DATA_DIR, a.replace(' ', '_') + '.json'), encoding='utf-8'))
            B.NUMBERED = True
            c = GndChart(a, page=1)
            gnd_numbered = c.filename
            B.NUMBERED = False
            gnd_single = GndChart(a).filename
            B.NUMBERED = True
            py = dict(review_preview=review_entry(d, 0, 0, False), review_repo=review_entry(d, 1000, 1500, True),
                      naming=dict(icao=c.icao, highway=c.highway, code=c.code, second=c.second, name=c.name, fname=c.fname,
                                  number=c.number, lat0=c.lat0, lon0=c.lon0, elev_m=c.elev_m, gamma=c.gamma),
                      gnd_numbered=gnd_numbered, gnd_single=gnd_single)
            out = []
            cmp_json(py, rs.get(a, {}), '', out)
            print(f'{m:15s} {a:28s} ' + ('OK  ' + gnd_single if not out else f'{len(out)} differences'))
            for o in out[:6]:
                print('     ', o)
            bad += bool(out)
    print('no differences' if not bad else f'{bad} airfields with differences')
    sys.exit(1 if bad else 0)


if __name__ == '__main__':
    main()
