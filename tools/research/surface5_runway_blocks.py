"""every Runway5.1 / RunwayOnlay5.1 / OnlayMarks5.1 block of surface5: material id, box, block translation.
block header after the category: str category, str name, u32 0, u32 material, u32 ?, u16 ?, f32[6] box (local)"""
import mmap,struct,re,sys,pickle
f=open(r'C:/Program Files/DCS World/Mods/terrains/GermanyColdWar/surface/GermanyColdWar.surface5','rb')
m=mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
B=struct.unpack_from('<Q',m,8)[0]
ident=b''.join(struct.pack('<f',v) for v in [1,0,0,0,0,1,0,0,0,0,1,0])
mats=sorted(x.start() for x in re.finditer(re.escape(ident),m[:B]))
import bisect
out=[]
for x in re.finditer(rb'\x02\x00\x00\x00([\x09-\x0e])\x00\x00\x00(Runway5\.1|RunwayOnlay5\.1|OnlayMarks5\.1)\x06\x00\x00\x00Runway',m[:240_000_000]):
    p=x.end()
    z,mat,u3=struct.unpack_from('<III',m,p)
    box=struct.unpack_from('<6f',m,p+14)
    k=bisect.bisect_left(mats,x.start())-1
    t=struct.unpack_from('<3f',m,mats[k]+48)
    out.append((x.start(),x.group(2).decode(),mat,u3,box,t))
pickle.dump(out,open('runway_blocks.pkl','wb'))
print(len(out))
if len(sys.argv)>1:
    cx,cz,r=map(float,sys.argv[1:4])
    for o in out:
        s,c,mat,u3,b,t=o
        wx=(b[0]+b[3])/2+t[0]; wz=(b[2]+b[5])/2+t[2]
        if abs(wx-cx)<r and abs(wz-cz)<r: print(s,c,mat,u3,[round(v,1) for v in b],t)
