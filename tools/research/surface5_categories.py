import mmap,struct,re,collections
f=open(r'C:/Program Files/DCS World/Mods/terrains/GermanyColdWar/surface/GermanyColdWar.surface5','rb')
m=mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
B=struct.unpack_from('<Q',m,8)[0]; print('B',B, len(m))
c=collections.Counter()
step=B//20
for s in range(0,B,step):
    for x in re.findall(rb'[A-Za-z][A-Za-z0-9_.|]{4,}',m[s:s+2_000_000]): c[x]+=1
print(c.most_common(60))
