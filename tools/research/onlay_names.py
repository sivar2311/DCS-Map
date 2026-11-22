import struct,mmap
f=open(r'C:/Program Files/DCS World/Mods/terrains/GermanyColdWar/surface/GermanyColdWar.onlay.sup4','rb')
m=mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
p=1432487+8
print(m[p:1432593].hex())
for k in range(0,1432593-p-4+1,4): pass
# parse name table: try starting at 1432589 (len prefix)
q=1432589; names=[]
while True:
    l=struct.unpack_from('<I',m,q)[0]
    if not 1<=l<=80: break
    s=m[q+4:q+4+l]
    if not all(32<=c<127 for c in s): break
    names.append(s.decode()); q+=4+l
print(len(names), names[-5:], 'end', q)
print(m[q:q+200].hex())
print(struct.unpack_from('<20I',m,q))
