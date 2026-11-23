"""For EDDH Runway5.1 vertices: which material-parameter entries (near the referenced ones) map the vertex
inside their U/V bounds, for several input frames? Looks for an index offset or a different input."""
import mmap,struct,pickle
import numpy as np
f=open(r'C:/Program Files/DCS World/Mods/terrains/GermanyColdWar/surface/GermanyColdWar.surface5','rb')
m=mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
B=struct.unpack_from('<Q',m,8)[0]
offs=pickle.load(open('mpoffs.pkl','rb'))
P=np.frombuffer(m[B+36281486328:B+36281486328+26940],dtype='<f4').reshape(-1,3).astype(float)
mpi=np.frombuffer(m[B+36281585120:B+36281585120+8980],dtype='<u4')
BU=np.frombuffer(m[B+36281567160:B+36281567160+17960],dtype='<f4').reshape(-1,2)
def ent(i):
    q=offs[i]; M=np.array(struct.unpack_from('<16d',m,q+4)).reshape(4,4)
    q+=4+176; k=struct.unpack_from('<I',m,q)[0]; q+=4; d={}
    for _ in range(k):
        l=struct.unpack_from('<I',m,q)[0]; a=m[q+4:q+4+l].decode(); q+=4+l
        l=struct.unpack_from('<I',m,q)[0]; b=m[q+4:q+4+l].decode(); q+=4+l; d[a]=float(b)
    return M,d
t=np.array([-61440.0,0.0,-692224.0])
frames={'local':lambda p:p,'world':lambda p:p+t,'xz0':lambda p:np.array([p[0],0,p[2]])}
lo=mpi.min()-200; hi=mpi.max()+200
E={i:ent(i) for i in range(lo,hi)}
for j in [0,1,2,3,280,560,1400]:
    print('vertex',j,P[j],'mpi',mpi[j],'borderUV',BU[j])
    for fn,fr in frames.items():
        v=np.r_[fr(P[j]),1]
        hits=[i for i,(M,d) in E.items() if d and d['minU']-1e-3<= (v@M)[0] <=d['maxU']+1e-3 and d['minV']-1e-3<=(v@M)[1]<=d['maxV']+1e-3]
        print('  ',fn,[ (h,h-mpi[j]) for h in hits][:8])

print('--- inverse / transposed variants for the referenced entry')
for j in [0,2,280,560,1400]:
    M,d=E[int(mpi[j])]
    for fn,fr in frames.items():
        v=np.r_[fr(P[j]),1]
        r=[('rowM',v@M),('colM',M@v),('rowInv',v@np.linalg.inv(M)),('colInv',np.linalg.inv(M)@v)]
        print(j,fn,d,[(a,np.round(b[:2],3).tolist()) for a,b in r])
