"""Test borderUV (and mixes of borderUV with position) as the input of the referenced parameter matrix."""
import mmap,struct,itertools
import numpy as np
f=open(r'C:/Program Files/DCS World/Mods/terrains/GermanyColdWar/surface/GermanyColdWar.surface5','rb')
m=mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
B=struct.unpack_from('<Q',m,8)[0]
z=np.load('params.npz'); Ms,bd=z['M'],z['bd']
P=np.frombuffer(m[B+36281486328:B+36281486328+26940],dtype='<f4').reshape(-1,3).astype(float)
BU=np.frombuffer(m[B+36281567160:B+36281567160+17960],dtype='<f4').reshape(-1,2).astype(float)
TG=np.frombuffer(m[B+36281513272:B+36281513272+26940],dtype='<f4').reshape(-1,3).astype(float)
BN=np.frombuffer(m[B+36281540216:B+36281540216+26940],dtype='<f4').reshape(-1,3).astype(float)
mpi=np.frombuffer(m[B+36281585120:B+36281585120+8980],dtype='<u4')
print('tangent samples',TG[:3],'binormal',BN[:3])
cands={'bu,0,bv':lambda j:[BU[j,0],0,BU[j,1]],'bv,0,bu':lambda j:[BU[j,1],0,BU[j,0]],
       'bu,bv,0':lambda j:[BU[j,0],BU[j,1],0]}
for name,fn in cands.items():
    ins=0
    for j in range(len(P)):
        e=mpi[j]; v=np.r_[fn(j),1]; uv=v@Ms[e].reshape(4,4)
        if bd[e,0]-1e-3<=uv[0]<=bd[e,1]+1e-3 and bd[e,2]-1e-3<=uv[1]<=bd[e,3]+1e-3: ins+=1
    print(name,'inside',ins,'of',len(P))
