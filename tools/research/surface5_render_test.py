"""Visual test at EDDH: Runway5.1 triangles with fabric.afb_asphalt world-planar (TILE m per texture),
then RunwayOnlay5.1 / OnlayMarks5.1 triangles textured from an atlas with the hypothesis
uv = wrap_into_bounds([U, V, W] = [p0, p2, p1] @ M). Software rasteriser, output render_test.png.
Needs params.npz (surface5_param_global.py) in the current folder."""
import mmap,struct,io,zipfile,sys
import numpy as np
from PIL import Image
TILE=float(sys.argv[1]) if len(sys.argv)>1 else 16.0
MPP=float(sys.argv[2]) if len(sys.argv)>2 else 1.0
f=open(r'C:/Program Files/DCS World/Mods/terrains/GermanyColdWar/surface/GermanyColdWar.surface5','rb')
m=mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
B=struct.unpack_from('<Q',m,8)[0]
z=np.load('params.npz'); Ms,bd=z['M'].reshape(-1,4,4),z['bd']
T='C:/Program Files/DCS World/Mods/terrains/GermanyColdWar/vfsTextures/'
def tex(zf,n): return np.asarray(Image.open(io.BytesIO(zipfile.ZipFile(T+zf).read(n))).convert('RGBA')).astype(float)/255
asph=tex('Fabric.zip','fabric.afb_asphalt.tif.dds'); mark=tex('Fabric.zip','fabric.afb_marking.tif.dds'); tire=tex('Fabric.zip','fabric.afb_tire_tracks.tif.dds')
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
def block(s):
    a=max(m.rfind(b'Runway',0,s-4),m.rfind(b'Land',0,s-4),m.rfind(b'NODEFINITIONS',0,s-4))
    d=descs(a,s)
    def arr(k,dt,w):
        st,sz,off=d[k]; return np.frombuffer(m[B+off:B+off+sz],dtype=dt).reshape(-1,w).astype(float)
    P=arr('P','<f4',3) if 'P' in d else arr('parametricUVW','<f4',3)
    U=arr('parametricUVW','<f4',3); I=arr('materialParamsIndex','<u4',1)[:,0].astype(int); Tr=arr('TRI','<u4',3).astype(int)
    return P,U,I,Tr
runway=[185410638,185410986,185411334,185411720]; onlay=[185445285,185445661,185446037,185446413,185447349]; marks=[185446694,185446974]
blocks={s:block(s) for s in runway+onlay+marks}
allP=np.concatenate([blocks[s][0] for s in runway]); x0,z0=allP[:,0].min(),allP[:,2].min(); x1,z1=allP[:,0].max(),allP[:,2].max()
W=int((z1-z0)/MPP)+1; H=int((x1-x0)/MPP)+1; img=np.zeros((H,W,3)); img[:]=(0.35,0.45,0.25)
print('image',W,H)
def raster(P,Tr,shade):
    for t in Tr:
        p=P[t]; cx=(p[:,2]-z0)/MPP; cy=(x1-p[:,0])/MPP
        xa,xb=int(max(0,np.floor(cx.min()))),int(min(W-1,np.ceil(cx.max()))); ya,yb=int(max(0,np.floor(cy.min()))),int(min(H-1,np.ceil(cy.max())))
        if xa>xb or ya>yb: continue
        gx,gy=np.meshgrid(np.arange(xa,xb+1)+0.5,np.arange(ya,yb+1)+0.5)
        d=(cx[1]-cx[0])*(cy[2]-cy[0])-(cx[2]-cx[0])*(cy[1]-cy[0])
        if abs(d)<1e-12: continue
        l1=((cx[1]-gx)*(cy[2]-gy)-(cx[2]-gx)*(cy[1]-gy))/d; l2=((cx[2]-gx)*(cy[0]-gy)-(cx[0]-gx)*(cy[2]-gy))/d; l3=1-l1-l2
        ins=(l1>=0)&(l2>=0)&(l3>=0)
        if not ins.any(): continue
        col,a=shade(t,l1[ins],l2[ins],l3[ins])
        sub=img[ya:yb+1,xa:xb+1]; v=sub[ins]; sub[ins]=v*(1-a[:,None])+col*a[:,None]
def sample(tx,u,v):
    h,w=tx.shape[:2]; return tx[(np.mod(v,1)*h).astype(int)%h,(np.mod(u,1)*w).astype(int)%w]
for s in runway:
    P,U,I,Tr=blocks[s]
    def sh(t,l1,l2,l3,P=P):
        p=l1[:,None]*P[t[0]]+l2[:,None]*P[t[1]]+l3[:,None]*P[t[2]]
        c=sample(asph,p[:,2]/TILE,-p[:,0]/TILE); return c[:,:3],np.ones(len(c))
    raster(P,Tr,sh)
for s,tx in [(x,mark) for x in onlay]+[(x,tire) for x in marks]:
    P,U,I,Tr=blocks[s]
    def sh(t,l1,l2,l3,P=P,U=U,I=I,tx=tx):
        q=l1[:,None]*U[t[0]]+l2[:,None]*U[t[1]]+l3[:,None]*U[t[2]]
        e=I[t[0]]; M=Ms[e]; b=bd[e]
        uv=np.c_[q[:,0],q[:,2],q[:,1],np.ones(len(q))]@M
        if np.isnan(b).any(): u,v=uv[:,0],uv[:,1]
        else:
            u=b[0]+np.mod(uv[:,0]-b[0],max(b[1]-b[0],1e-6)); v=b[2]+np.mod(uv[:,1]-b[2],max(b[3]-b[2],1e-6))
        c=sample(tx,u,v); return c[:,:3],c[:,3]
    raster(P,Tr,sh)
Image.fromarray((np.clip(img,0,1)*255).astype(np.uint8)).save('render_test.png'); print('ok')
if '--coverage' in sys.argv:
    img[:]=(0.35,0.45,0.25)
    for s,c in [(x,(0.5,0.5,0.5)) for x in runway]+[(x,(1,0,0)) for x in onlay]+[(x,(0,0,1)) for x in marks]:
        P,U,I,Tr=blocks[s]; raster(P,Tr,lambda t,l1,l2,l3,c=c:(np.tile(c,(len(l1),1)),np.ones(len(l1))))
    Image.fromarray((img*255).astype(np.uint8)).resize((W//4,H//4)).save('coverage.png')
