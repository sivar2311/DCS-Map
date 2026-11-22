import struct,mmap,re,collections
f=open(r'C:/Program Files/DCS World/Mods/terrains/GermanyColdWar/surface/GermanyColdWar.onlay.sup4','rb')
m=mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
B=struct.unpack_from('<Q',m,8)[0]; print('B',B,len(m))
h=m[:B]
print(h[:400])
# descriptors
d=collections.Counter()
for mt in re.finditer(rb'\x01\x00\x00\x00([\x01-\x40])\x00\x00\x00([A-Za-z_][A-Za-z0-9_]*)',h):
    if len(mt.group(2))==mt.group(1)[0]: d[mt.group(2)]+=1
print(d.most_common(40))
s=collections.Counter(x for x in re.findall(rb'[A-Za-z][A-Za-z0-9_\.]{3,}',h))
print(len(s)); print(s.most_common(60))
