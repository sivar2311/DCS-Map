"""Decode the mesh fields of one asset in misc/assets.assets (descriptor grammar as surface5, offsets
relative to B from the header) and test the manifold rule on its own data. arg: asset name."""
import struct,re,sys
import numpy as np
b=open(r'C:/Program Files/DCS World/Mods/terrains/GermanyColdWar/misc/assets.assets','rb').read()
B=struct.unpack_from('<Q',b,8)[0]
name=(sys.argv[1] if len(sys.argv)>1 else 'asphalt_crack_01').encode()
p=b.find(b'\x00\x00\x00'+name+b'\x00')+3
nxt=re.compile(rb'([\x03-\x40])\x00\x00\x00([a-z0-9_\-\.]{3,64})\x00\x00\x00\x00([\x03-\x30])\x00\x00\x00([A-Za-z]+)[\x01-\x20]\x00\x00\x00').search(b,p+len(name)+4)
end=nxt.start() if nxt else p+5000
def descs(a,e):
    out=[];i=a
    while i<e:
        if b[i:i+4]==b'\x01\x00\x00\x00':
            l=struct.unpack_from('<I',b,i+4)[0]
            if 1<=l<=40:
                nm=b[i+8:i+8+l]
                if all(32<=c<127 for c in nm) and nm[:1].isalpha():
                    q=i+8+l; fmt,st=struct.unpack_from('<HH',b,q); sz=struct.unpack_from('<Q',b,q+8)[0]; off=int.from_bytes(b[q+16:q+22],'little')
                    out.append((nm.decode(),fmt,st,sz,off)); i=q+22; continue
        i+=1
    return out
D=descs(p,end)
for d in D: print(d)
for nm,fmt,st,sz,off in D:
    if st==0 or sz>10_000_000: continue
    n=sz//st; dt='<f4' if fmt in (0,1,2) else '<u4'
    a=np.frombuffer(b[B+off:B+off+sz],dtype=dt).reshape(n,-1) if st%4==0 else None
    if a is not None: print(nm,n,np.round(a[:4],4).tolist())
