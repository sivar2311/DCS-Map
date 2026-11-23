"""The asset name catalogue in the surface5 header (3,467 names, just before the material table), parsed
forward from its count; prints the given indices (e.g. assetIndex values of RunwayOnlay5.1 vertices)."""
import mmap,struct,sys
f=open(r'C:/Program Files/DCS World/Mods/terrains/GermanyColdWar/surface/GermanyColdWar.surface5','rb')
m=mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
mat=240132525   # first material entry on GermanyColdWar (surface5_materials.py)
s=m.rfind(b'\x10\x00\x00\x00asphalt_crack_01',0,mat)
cnt=struct.unpack_from('<I',m,s-4)[0]; q=s; names=[]
for i in range(cnt):
    l=struct.unpack_from('<I',m,q)[0]; names.append(m[q+4:q+4+l].decode('latin1')); q+=4+l
print('count',cnt,names[:2],names[-2:])
for a in sys.argv[1:]:
    i=int(a); print(i,names[i] if 0<=i<len(names) else '-')
