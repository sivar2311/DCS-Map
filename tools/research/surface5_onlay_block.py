"""Fields of the EDDH RunwayOnlay5.1 / OnlayMarks5.1 blocks (args: header offsets of the category)."""
import mmap,struct,sys
import numpy as np
f=open(r'C:/Program Files/DCS World/Mods/terrains/GermanyColdWar/surface/GermanyColdWar.surface5','rb')
m=mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
B=struct.unpack_from('<Q',m,8)[0]
def descs(a,b):
    out={};i=a
    while i<b:
        if m[i:i+4]==b'\x01\x00\x00\x00':
            l=struct.unpack_from('<I',m,i+4)[0]
            if 1<=l<=40:
                nm=m[i+8:i+8+l]
                if all(48<=c<123 for c in nm):
                    q=i+8+l; fmt,st=struct.unpack_from('<HH',m,q); sz=struct.unpack_from('<Q',m,q+8)[0]; off=int.from_bytes(m[q+16:q+22],'little')
                    out[nm.decode()]=(fmt,st,sz,off); i=q+22; continue
        i+=1
    return out
for s in map(int,sys.argv[1:]):
    a=max(m.rfind(b'Runway',0,s-4),m.rfind(b'Land',0,s-4))
    d=descs(a,s); print(s,{k:v[:3] for k,v in d.items()})
    for k,(fmt,st,sz,off) in d.items():
        if k=='TRI': continue
        dt='<f4' if fmt in (1,2,0) else '<u4'
        a_=np.frombuffer(m[B+off:B+off+min(sz,st*6)],dtype=dt).reshape(-1,st//4)
        print('  ',k,np.round(a_[:4],3).tolist())

z=np.load('params.npz'); Ms,bd=z['M'],z['bd']
print('--- parametricUVW @ entry matrix vs bounds')
for s in map(int,sys.argv[1:]):
    a=max(m.rfind(b'Runway',0,s-4),m.rfind(b'Land',0,s-4)); d=descs(a,s)
    def arr(k,dt,w):
        fmt,st,sz,off=d[k]; return np.frombuffer(m[B+off:B+off+sz],dtype=dt).reshape(-1,w).astype(float)
    U=arr('parametricUVW','<f4',3); I=arr('materialParamsIndex','<u4',1)[:,0].astype(int)
    ok=0
    for j in range(len(U)):
        uv=np.r_[U[j],1]@Ms[I[j]].reshape(4,4)
        b=bd[I[j]]
        if b[0]-1e-3<=uv[0]<=b[1]+1e-3 and b[2]-1e-3<=uv[1]<=b[3]+1e-3: ok+=1
    j=0; uv=np.r_[U[j],1]@Ms[I[j]].reshape(4,4)
    print(s,'inside',ok,'of',len(U),'sample',np.round(uv[:3],4),'bounds',bd[I[j]],'entry',I[j])
