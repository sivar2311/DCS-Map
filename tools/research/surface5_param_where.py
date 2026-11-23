"""Where does a parameter entry lie? Invert its 2D part (u,v from x,z) and map the U/V bound corners back to
x,z; compare with the vertices that reference it (EDDH Runway5.1 block)."""
import mmap,struct
import numpy as np
f=open(r'C:/Program Files/DCS World/Mods/terrains/GermanyColdWar/surface/GermanyColdWar.surface5','rb')
m=mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
B=struct.unpack_from('<Q',m,8)[0]
z=np.load('params.npz'); Ms,bd=z['M'],z['bd']
P=np.frombuffer(m[B+36281486328:B+36281486328+26940],dtype='<f4').reshape(-1,3).astype(float)
mpi=np.frombuffer(m[B+36281585120:B+36281585120+8980],dtype='<u4')
for e in sorted(set(mpi.tolist()))[:12]:
    M=Ms[e].reshape(4,4); A=np.array([[M[0,0],M[0,1]],[M[2,0],M[2,1]]]); T=M[3,:2]
    inv=np.linalg.inv(A)
    cs=np.array([[bd[e,0],bd[e,2]],[bd[e,1],bd[e,2]],[bd[e,1],bd[e,3]],[bd[e,0],bd[e,3]]])
    xz=(cs-T)@inv
    vs=P[mpi==e][:,[0,2]]
    print(e,'scale',np.round(np.sqrt(abs(np.linalg.det(A))),4),'entry x,z box',np.round(xz.min(0)),np.round(xz.max(0)),
          '| verts',np.round(vs.min(0)),np.round(vs.max(0)),'n',len(vs))
