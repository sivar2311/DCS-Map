"""SplatmapUnique5.1 block (explicit mainTexCoord + materialParamsIndex): compare the explicit UVs of the
vertices of each entry with the entry's U/V bounds and with the matrix applied to offset/position."""
import mmap,struct,re
import numpy as np
f=open(r'C:/Program Files/DCS World/Mods/terrains/GermanyColdWar/surface/GermanyColdWar.surface5','rb')
m=mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
B=struct.unpack_from('<Q',m,8)[0]
z=np.load('params.npz'); Ms,bd=z['M'],z['bd']
def descs(a,b):
    out={};i=a
    while i<b:
        if m[i:i+4]==b'\x01\x00\x00\x00':
            l=struct.unpack_from('<I',m,i+4)[0]
            if 1<=l<=40:
                nm=m[i+8:i+8+l]
                if all(48<=c<123 for c in nm):
                    q=i+8+l; fmt,st=struct.unpack_from('<HH',m,q); sz=struct.unpack_from('<Q',m,q+8)[0]; off=int.from_bytes(m[q+16:q+22],'little')
                    out.setdefault(nm.decode(),(fmt,st,sz,off)); i=q+22; continue
        i+=1
    return out
s=10162058
end=m.find(b'SplatmapUnique5.1',s)
d=descs(s-200,end); print({k:v[:3] for k,v in d.items()})
def arr(n,dt,w):
    fmt,st,sz,off=d[n]; return np.frombuffer(m[B+off:B+off+sz],dtype=dt).reshape(-1,w).astype(float)
uv=arr('mainTexCoord','<f4',d['mainTexCoord'][1]//4); off=arr('offset','<f4',d['offset'][1]//4)
mpi=arr('materialParamsIndex','<u4',1)[:,0].astype(int)
print('uv',uv[:4],'offset',off[:4],'mpi',mpi[:8])
for e in sorted(set(mpi.tolist()))[:8]:
    sel=mpi==e; u=uv[sel][:,:2]
    print(e,'uv box',np.round(u.min(0),4),np.round(u.max(0),4),'bounds',np.round(bd[e],4))
    M=Ms[e].reshape(4,4)
    o=off[sel]; v=np.c_[o[:,:3] if o.shape[1]>=3 else np.c_[o,np.zeros(len(o))],np.ones(len(o))]@M
    print('   M@offset box',np.round(v[:,:2].min(0),4),np.round(v[:,:2].max(0),4))
