"""W translation (row 3, column 2) of the parameter entries used by the EDDH onlay / marks / runway blocks:
is it a texture-array slice? Prints the distinct values with counts."""
import mmap,struct,collections
import numpy as np
exec(open(__file__.replace('surface5_entry_w.py','surface5_render_test.py')).read().split("asph=tex")[0])
exec("def descs"+open(__file__.replace('surface5_entry_w.py','surface5_render_test.py')).read().split("def descs")[1].split("runway=[")[0])
for name,ss in (('RunwayOnlay',[185445285,185445661,185446037,185446413,185447349]),('OnlayMarks',[185446694,185446974]),('Runway',[185410638])):
    c=collections.Counter()
    for s in ss:
        P,U,I,Tr=block(s)
        for e in np.unique(I): c[round(float(Ms[e][3,2]),3)]+=int((I==e).sum())
    print(name,sorted(c.items(),key=lambda x:-x[1])[:25])
