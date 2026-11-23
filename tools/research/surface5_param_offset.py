"""The entry matrices have the right scale for their vertices; find the position offset (and axis variant)
per entry that puts the vertices' U/V box onto the entry bounds. A constant offset = the missing frame."""
import mmap,struct
import numpy as np
f=open(r'C:/Program Files/DCS World/Mods/terrains/GermanyColdWar/surface/GermanyColdWar.surface5','rb')
m=mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
B=struct.unpack_from('<Q',m,8)[0]
z=np.load('params.npz'); Ms,bd=z['M'],z['bd']
P=np.frombuffer(m[B+36281486328:B+36281486328+26940],dtype='<f4').reshape(-1,3).astype(float)
mpi=np.frombuffer(m[B+36281585120:B+36281585120+8980],dtype='<u4')
variants={'x,z':lambda p:p[:,[0,2]],'z,x':lambda p:p[:,[2,0]],'-x,z':lambda p:p[:,[0,2]]*[-1,1],'x,-z':lambda p:p[:,[0,2]]*[1,-1],
          'z,-x':lambda p:p[:,[2,0]]*[1,-1],'-z,x':lambda p:p[:,[2,0]]*[-1,1],'-x,-z':lambda p:-p[:,[0,2]],'-z,-x':lambda p:-p[:,[2,0]]}
for vn,fn in variants.items():
    rows=[]
    for e in sorted(set(mpi.tolist()))[:15]:
        M=Ms[e].reshape(4,4); A=np.array([[M[0,0],M[0,1]],[M[2,0],M[2,1]]]); T=M[3,:2]
        q=fn(P[mpi==e]); uv=q@A+T
        span_uv=uv.max(0)-uv.min(0); span_bd=np.array([bd[e,1]-bd[e,0],bd[e,3]-bd[e,2]])
        # offset in uv, then back to position units
        duv=np.array([(bd[e,0]+bd[e,1])/2,(bd[e,2]+bd[e,3])/2])-(uv.max(0)+uv.min(0))/2
        off=duv@np.linalg.inv(A)
        rows.append((e,np.round(span_uv,3),np.round(span_bd,3),np.round(off,1)))
    sp=np.mean([abs(r[1]-r[2]).sum() for r in rows])
    print(vn,'mean span mismatch',round(sp,3))
    if vn=="x,z": 
        for r in rows: print('   ',r)
