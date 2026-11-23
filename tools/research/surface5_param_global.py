"""Load the whole material-parameter table into arrays (matrices, bounds) and search ALL entries that map an
EDDH Runway5.1 vertex into their U/V bounds (row-vector product), for local and world positions.
Writes params.npz (matrices, bounds) to the current folder."""
import mmap,struct,pickle,os
import numpy as np
f=open(r'C:/Program Files/DCS World/Mods/terrains/GermanyColdWar/surface/GermanyColdWar.surface5','rb')
m=mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
B=struct.unpack_from('<Q',m,8)[0]
if os.path.exists('params.npz'):
    z=np.load('params.npz'); Ms,bd=z['M'],z['bd']
else:
    offs=pickle.load(open('mpoffs.pkl','rb'))
    Ms=np.zeros((len(offs),16)); bd=np.full((len(offs),4),np.nan)
    for i,q in enumerate(offs):
        Ms[i]=struct.unpack_from('<16d',m,q+4)
        q+=4+176; k=struct.unpack_from('<I',m,q)[0]; q+=4; d={}
        for _ in range(k):
            l=struct.unpack_from('<I',m,q)[0]; a=m[q+4:q+4+l].decode(); q+=4+l
            l=struct.unpack_from('<I',m,q)[0]; b=m[q+4:q+4+l].decode(); q+=4+l; d[a]=float(b)
        if d: bd[i]=[d['minU'],d['maxU'],d['minV'],d['maxV']]
    np.savez('params.npz',M=Ms,bd=bd)
P=np.frombuffer(m[B+36281486328:B+36281486328+26940],dtype='<f4').reshape(-1,3).astype(float)
mpi=np.frombuffer(m[B+36281585120:B+36281585120+8980],dtype='<u4')
t=np.array([-61440.0,0.0,-692224.0])
M4=Ms.reshape(-1,4,4)
for j in [0,2,280,560,1400]:
    for name,p in (('local',P[j]),('world',P[j]+t)):
        v=np.r_[p,1]; uv=np.einsum('i,nij->nj',v,M4)[:,:2]
        e=1e-3
        ok=(uv[:,0]>=bd[:,0]-e)&(uv[:,0]<=bd[:,1]+e)&(uv[:,1]>=bd[:,2]-e)&(uv[:,1]<=bd[:,3]+e)
        h=np.nonzero(ok)[0]
        print(j,name,'mpi',mpi[j],'hits',len(h),h[:10],(h[:10]-int(mpi[j])))
