"""surface5 material table (385 entries on GermanyColdWar), right after the decal name catalogue.
entry: u32 2, str category, str name, u32 nprops, nprops x (str key, u32 0, u32 1, str value), i32 -1 separator"""
import mmap,struct,re,sys
f=open(r'C:/Program Files/DCS World/Mods/terrains/GermanyColdWar/surface/GermanyColdWar.surface5','rb')
m=mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
B=struct.unpack_from('<Q',m,8)[0]
first=re.search(rb'\xff\xff\xff\xff\x02\x00\x00\x00([\x04-\x30])\x00\x00\x00([A-Za-z]+[0-9]\.[0-9])',m[200_000_000:B]).start()+200_000_000
# walk back to the count: the first entry starts after u32 count
q=m.rfind(b'\x02\x00\x00\x00\x0e\x00\x00\x00RunwayOnlay5.1',0,first+1)
cnt=struct.unpack_from('<I',m,q-4)[0]
def rs(q):
    l=struct.unpack_from('<I',m,q)[0]; return m[q+4:q+4+l].decode('latin1'),q+4+l
mats=[]
for i in range(cnt):
    k=struct.unpack_from('<I',m,q)[0]; q+=4
    cat,q=rs(q); name,q=rs(q)
    n=struct.unpack_from('<I',m,q)[0]; q+=4; props={}
    for _ in range(n):
        key,q=rs(q); a,b=struct.unpack_from('<II',m,q); q+=8
        vals=[]
        for _ in range(b):
            v,q=rs(q); vals.append(v)
        props[key]=vals if len(vals)!=1 else vals[0]
    sep=struct.unpack_from('<i',m,q)[0]; q+=4
    mats.append((cat,name,props,sep))
print('count',cnt,'end',q)
for i,(c,n,p,s) in enumerate(mats):
    if len(sys.argv)<2 or sys.argv[1] in c: print(i,c,n,p,s)
