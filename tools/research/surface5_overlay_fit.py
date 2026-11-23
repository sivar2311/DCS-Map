"""Draw the EDDH Runway5.1 triangles (materials 377/378, hamburg.bmp) over the decoded hamburg.bmp.dds,
with the texture spanned over the axis-aligned box of the triangles, in the 8 axis orientations.
Output: overlay_<k>.png in the current folder."""
import mmap,struct,io,zipfile,pickle,os
from PIL import Image, ImageDraw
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
                    out[nm.decode()]=(st,sz,off); i=q+22; continue
        i+=1
    return out
tris=[]
blocks=[185410638,185410986,185411334,185411720]
prev=185409000
for s in blocks:
    d=descs(m.rfind(b'Runway',0,s-4) if s!=blocks[0] else m.rfind(b'NODEFINITIONS',0,s-4),s)
    st,sz,off=d['parametricUVW']; P=np.frombuffer(m[B+off:B+off+sz],dtype='<f4').reshape(-1,3)
    st,sz,off=d['TRI']; T=np.frombuffer(m[B+off:B+off+sz],dtype='<u4').reshape(-1,3)
    tris.append(P[T][:,:,[0,2]])
tris=np.concatenate(tris); print('triangles',len(tris))
lo=tris.reshape(-1,2).min(0); hi=tris.reshape(-1,2).max(0); print('box',lo,hi,hi-lo)
z=zipfile.ZipFile(r'C:/Program Files/DCS World/Mods/terrains/GermanyColdWar/vfsTextures/Airfields.zip')
img=Image.open(io.BytesIO(z.read('hamburg.bmp.dds'))).convert('RGB'); W,H=img.size; print(img.size)
n=(tris-lo)/(hi-lo)   # 0..1 in (x north, z east)
for k in range(8):
    a=n.copy()
    if k&1: a=a[:,:,::-1]
    if k&2: a[:,:,0]=1-a[:,:,0]
    if k&4: a[:,:,1]=1-a[:,:,1]
    im=img.copy(); dr=ImageDraw.Draw(im,'RGBA')
    for t in a: dr.polygon([(p[1]*W,p[0]*H) for p in t],outline=(255,0,0,160))
    im.save(f'overlay_{k}.png')
