"""Onlay blocks: apply the referenced entry to the vertex position P (local, world) instead of parametricUVW,
count vertices inside the entry bounds."""
import mmap,struct
import numpy as np
exec(open(__file__.replace('surface5_onlay_p.py','surface5_render_test.py')).read().split('runway=[')[0].split("asph=tex")[0])
exec("def descs"+open(__file__.replace('surface5_onlay_p.py','surface5_render_test.py')).read().split("def descs")[1].split("runway=[")[0])
t=np.array([-61440.0,0.0,-692224.0])
for s in [185445285,185445661,185446037,185446413,185447349,185446694,185446974]:
    P,U,I,Tr=block(s)
    res={}
    for fn,X in (('Plocal',P),('Pworld',P+t),('U',U),('Uxzy',U[:,[0,2,1]])):
        ins=0
        for j in range(len(X)):
            uv=np.r_[X[j],1]@Ms[I[j]]; b=bd[I[j]]
            if not np.isnan(b).any() and b[0]-1e-3<=uv[0]<=b[1]+1e-3 and b[2]-1e-3<=uv[1]<=b[3]+1e-3: ins+=1
        res[fn]=f'{ins}/{len(X)}'
    print(s,res)
