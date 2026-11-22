import struct,mmap,re,collections
f=open(r'C:/Program Files/DCS World/Mods/terrains/GermanyColdWar/surface/GermanyColdWar.onlay.sup4','rb')
m=mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
B=1566448; h=m[:1432589]
blocks=[]
for mt in re.finditer(rb'\x01\x00\x00\x00\x01\x00\x00\x00P',h):
    p=mt.start()
    blocks.append(p)
print(len(blocks))
tot=0
def desc(q):
    l=struct.unpack_from('<I',m,q+4)[0]; name=m[q+8:q+8+l].decode(); q+=8+l
    fmt,stride=struct.unpack_from('<HH',m,q); flag=struct.unpack_from('<I',m,q+4)[0]; size=struct.unpack_from('<Q',m,q+8)[0]
    off=int.from_bytes(m[q+16:q+22],'little'); return name,fmt,stride,size,off,q+22
for p in blocks[:3]+blocks[1000:1002]:
    print('block at',p, 'pre', struct.unpack_from('<12f',m,p-110), struct.unpack_from('<6I',m,p-24))
    q=p
    for k in range(5):
        n,fmt,st,sz,off,q=desc(q); print('  ',n,fmt,st,sz,off)
        if n=='materialParamsIndex':
            v=struct.unpack_from('<%dI'%min(sz//4,40),m,B+off); print('   mpi',v[:40])
        if n=='P':
            print('   P',[round(x,1) for x in struct.unpack_from('<12f',m,B+off)])
        if n in('intensity','omni'):
            print('  ',n,[round(x,3) for x in struct.unpack_from('<8f',m,B+off)])
for p in blocks:
    q=p
    for k in range(5):
        n,fmt,st,sz,off,q=desc(q); tot+=sz
print('total bytes',tot)
