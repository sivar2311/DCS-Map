"""Fit hamburg.bmp onto the EDDH Runway5.1 triangles: scale from the area ratio, angle and mirror by search,
translation by zero-padded FFT correlation; score = IoU of pavement masks. Writes fit_best.png."""
import mmap,struct,io,zipfile
from PIL import Image, ImageDraw
import numpy as np
exec(open(__file__.replace('surface5_overlay_fit2.py','surface5_overlay_fit.py')).read().split("z=zipfile")[0])
z=zipfile.ZipFile(r'C:/Program Files/DCS World/Mods/terrains/GermanyColdWar/vfsTextures/Airfields.zip')
img=Image.open(io.BytesIO(z.read('hamburg.bmp.dds'))).convert('L'); T=np.asarray(img)>100
N=1024
u=tris[:,1]-tris[:,0]; v=tris[:,2]-tris[:,0]
area=0.5*np.abs(u[:,0]*v[:,1]-u[:,1]*v[:,0]).sum()
s=np.sqrt(T.sum()/area); print('px/m',s,'m/px',1/s)
cen=tris.reshape(-1,2).mean(0)
def raster(theta,mir):
    c,sn=np.cos(theta),np.sin(theta)
    p=(tris-cen)
    if mir: p=p*np.array([1,-1])
    # world (x north,z east) -> image (col right, row down): col = z, row = -x, then rotate
    col=p[:,:,1]; row=-p[:,:,0]
    rc=c*col-sn*row; rr=sn*col+c*row
    im=Image.new('L',(2*N,2*N),0); dr=ImageDraw.Draw(im)
    for a,b in zip(rc*s+N,rr*s+N): dr.polygon(list(zip(a,b)),fill=1)
    return np.asarray(im,dtype=np.float32)
Tp=np.zeros((2*N,2*N),np.float32); Tp[:N,:N]=T
FT=np.fft.rfft2(Tp)
best=(0,)
for mir in (0,1):
    for deg in range(0,360,2):
        R=raster(np.radians(deg),mir)
        cc=np.fft.irfft2(FT*np.conj(np.fft.rfft2(R)),s=R.shape)
        k=np.unravel_index(cc.argmax(),cc.shape); ov=cc[k]
        iou=ov/(T.sum()+R.sum()-ov)
        if iou>best[0]: best=(iou,deg,mir,k)
print('best',best)
iou,deg,mir,k=best
for d in np.arange(deg-2,deg+2.01,0.25):
    R=raster(np.radians(d),mir); cc=np.fft.irfft2(FT*np.conj(np.fft.rfft2(R)),s=R.shape)
    kk=np.unravel_index(cc.argmax(),cc.shape); ov=cc[kk]; i2=ov/(T.sum()+R.sum()-ov)
    if i2>best[0]: best=(i2,d,mir,kk)
print('refined',best)
iou,deg,mir,k=best
R=raster(np.radians(deg),mir); R=np.roll(np.roll(R,k[0],0),k[1],1)[:N,:N]
out=np.stack([T*200,R*200,np.zeros_like(R)],-1).astype(np.uint8); Image.fromarray(out).save('fit_best.png')
