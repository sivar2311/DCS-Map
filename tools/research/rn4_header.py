import struct,mmap
f=open(r'C:/Program Files/DCS World/Mods/terrains/GermanyColdWar/roads/GermanyColdWar.rn4','rb')
m=mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
o=m.find(b'lRoadNetwork')+12
print('ver',struct.unpack_from('<I',m,o)); o+=4
def strtab(o):
    n=struct.unpack_from('<I',m,o)[0]; o+=4; t=[]
    for _ in range(n):
        k=struct.unpack_from('<I',m,o)[0]; t.append(m[o+4:o+4+k].decode()); o+=4+k
    return t,o
et,o=strtab(o)
print(struct.unpack_from('<8I',m,o)); print(m[o:o+160].hex())
n=struct.unpack_from('<I',m,o)[0]; print('count',n)
q=o+4
for i in range(12):
    print(struct.unpack_from('<8I',m,q+32*i))
# find end of this table
end=q+32*n
print('end',end, struct.unpack_from('<8I',m,end), m[end:end+64].hex())
print('B',struct.unpack_from('<Q',m,8)[0], len(m))
