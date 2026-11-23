"""Hypothesis from misc/materials.lma.lua: materialParamsIndex points to the first of consecutive parameter
entries, one per UV manifold (Runway5.1: fabric, cracksMask, decal, dirtMask, overlay). For EDDH vertices,
apply entry mpi+k (k = 0..5) to (x,y,z) and print U/V and the entry bounds."""
import mmap,struct
import numpy as np
f=open(r'C:/Program Files/DCS World/Mods/terrains/GermanyColdWar/surface/GermanyColdWar.surface5','rb')
m=mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
B=struct.unpack_from('<Q',m,8)[0]
z=np.load('params.npz'); Ms,bd=z['M'].reshape(-1,4,4),z['bd']
P=np.frombuffer(m[B+36281486328:B+36281486328+26940],dtype='<f4').reshape(-1,3).astype(float)
mpi=np.frombuffer(m[B+36281585120:B+36281585120+8980],dtype='<u4').astype(int)
print('distinct steps between successive distinct mpi:',np.unique(np.diff(np.unique(mpi)))[:10])
names=['fabric','cracksMask','decal','dirtMask','overlay','k5']
for j in [0,1,2,280,1400]:
    print('vertex',j,np.round(P[j],1),'mpi',mpi[j])
    for k in range(6):
        e=mpi[j]+k; v=np.r_[P[j],1]@Ms[e]
        print('   ',names[k],e,np.round(v[:3],4),'bounds',np.round(bd[e],4))
