"""Parameter table of misc/assets.assets (entries like surface5: u32 kind, f64[16], f64[6], props) and the
manifold test on asset asphalt_crack_01 (parametricUVW rectangle ±0.4048 × ±1.0975, manifold index 6357)."""
import struct,re,sys
import numpy as np
b=open(r'C:/Program Files/DCS World/Mods/terrains/GermanyColdWar/misc/assets.assets','rb').read()
first=b.find(b'\x04\x00\x00\x00maxU')
# entry starts 4+176+4 bytes before the first prop: u32 kind, 22 f64, u32 n
st=first-4-176-4
k=struct.unpack_from('<I',b,st)[0]
cnt=struct.unpack_from('<I',b,st-4)[0]
print('first maxU',first,'entry start',st,'kind',k,'count before',cnt)
q=st; offs=[]
for i in range(cnt):
    offs.append(q); q+=4+176; n=struct.unpack_from('<I',b,q)[0]; q+=4
    for _ in range(2*n): q+=4+struct.unpack_from('<I',b,q)[0]
print('table end',q,'B',struct.unpack_from('<Q',b,8)[0])
def ent(i):
    q=offs[i]; M=np.array(struct.unpack_from('<16d',b,q+4)).reshape(4,4); q+=4+176; n=struct.unpack_from('<I',b,q)[0]; q+=4; d={}
    for _ in range(n):
        l=struct.unpack_from('<I',b,q)[0]; a=b[q+4:q+4+l].decode(); q+=4+l; l=struct.unpack_from('<I',b,q)[0]; v=b[q+4:q+4+l].decode(); q+=4+l; d[a]=float(v)
    return M,d
P=np.array([[-0.4048,0,-1.0975],[-0.4048,0,1.0975],[0.4048,0,1.0975],[0.4048,0,-1.0975]])
for e in (6357,6356,6358):
    if e>=cnt: continue
    M,d=ent(e); print(e,np.round(M,4).tolist(),d)
    for p in P:
        v=np.r_[p,1]; print('   ',p,'row',np.round(v@M,4)[:3],'xzy',np.round(np.r_[p[0],p[2],p[1],1]@M,4)[:3])
