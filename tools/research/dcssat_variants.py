"""Example images of the dcssat variants at the EDDH threshold 05 (owner question 2026-11-23):
A = clipmap ground only (thr_bg.png from satellite_preview NO_SCENERY, zoom 14, tiles -5414 493, 5x5),
B = A + DCS Runway5.1 triangles with fabric.afb_asphalt world-planar (16 m tiling, assumed),
C = B + DCS RunwayOnlay5.1 / OnlayMarks5.1 triangles in a flat colour (viewer-chosen, not DCS).
Writes variants.png (A | B | C) next to the background. Needs params.npz in the current folder."""
import sys,io,zipfile
import numpy as np
from PIL import Image, ImageDraw
src=open(__file__.replace('dcssat_variants.py','surface5_render_test.py')).read()
src=src.replace("TILE=float(sys.argv[1]) if len(sys.argv)>1 else 16.0","TILE=16.0").replace("MPP=float(sys.argv[2]) if len(sys.argv)>2 else 1.0","MPP=1.0")
exec(src.split("runway=[")[0])
bg_path=sys.argv[1]; MPPv=0.5; z0=-5414*128.0; x1=-493*128.0
bg=np.asarray(Image.open(bg_path).convert('RGB')).astype(float)/255; H,W=bg.shape[:2]
t=np.array([-61440.0,0.0,-692224.0])
runway=[185410638,185410986,185411334,185411720]; onlay=[185445285,185445661,185446037,185446413,185447349]; marks=[185446694,185446974]
def rast(img,P,Tr,shade):
    for tr in Tr:
        p=P[tr]+t; cx=(p[:,2]-z0)/MPPv; cy=(x1-p[:,0])/MPPv
        xa,xb=int(max(0,np.floor(cx.min()))),int(min(W-1,np.ceil(cx.max()))); ya,yb=int(max(0,np.floor(cy.min()))),int(min(H-1,np.ceil(cy.max())))
        if xa>xb or ya>yb: continue
        gx,gy=np.meshgrid(np.arange(xa,xb+1)+0.5,np.arange(ya,yb+1)+0.5)
        d=(cx[1]-cx[0])*(cy[2]-cy[0])-(cx[2]-cx[0])*(cy[1]-cy[0])
        if abs(d)<1e-12: continue
        l1=((cx[1]-gx)*(cy[2]-gy)-(cx[2]-gx)*(cy[1]-gy))/d; l2=((cx[2]-gx)*(cy[0]-gy)-(cx[0]-gx)*(cy[2]-gy))/d; l3=1-l1-l2
        ins=(l1>=0)&(l2>=0)&(l3>=0)
        if not ins.any(): continue
        sub=img[ya:yb+1,xa:xb+1]; sub[ins]=shade(gx[ins],gy[ins])
def sample(tx,u,v):
    h,w=tx.shape[:2]; return tx[(np.mod(v,1)*h).astype(int)%h,(np.mod(u,1)*w).astype(int)%w]
A=bg.copy(); Bv=bg.copy()
def asphalt(gx,gy):
    z=z0+gx*MPPv; x=x1-gy*MPPv; return sample(asph,z/16,-x/16)[:,:3]
for s in runway:
    P,U,I,Tr=block(s); rast(Bv,P,Tr,asphalt)
C=Bv.copy()
for s in onlay+marks:
    P,U,I,Tr=block(s); col=np.array([0.92,0.92,0.88]) if s in onlay else np.array([0.25,0.25,0.25])
    rast(C,P,Tr,lambda gx,gy,col=col:np.tile(col,(len(gx),1)))
out=np.concatenate([A,np.ones((H,12,3)),Bv,np.ones((H,12,3)),C],1)
im=Image.fromarray((np.clip(out,0,1)*255).astype(np.uint8)); dr=ImageDraw.Draw(im)
for k,lab in enumerate(['A: nur DCS-Bodentextur (heute)','B: + DCS-Pistendreiecke, Asphalt planar (Kachelung geschaetzt)','C: + DCS-Markierungsflaechen in Einheitsfarbe']):
    dr.rectangle([k*(W+12)+8,8,k*(W+12)+8+11*len(lab),40],fill=(0,0,0)); dr.text((k*(W+12)+14,16),lab,fill=(255,255,255))
im.save(bg_path.replace('thr_bg.png','variants.png')); print('ok',im.size)
