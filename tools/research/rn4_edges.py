import numpy as np, mmap, struct, collections
f=open(r'C:/Program Files/DCS World/Mods/terrains/GermanyColdWar/roads/GermanyColdWar.rn4','rb')
m=mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
S=300_000_000; L=60_000_000
buf=m[S:S+L]; b=np.frombuffer(buf,dtype=np.uint8)
recs=[]
for al in range(8):
    a=b[al:]; a=a[:len(a)//8*8].view('<f8')
    x=a[:-2]; y=a[1:-1]; z=a[2:]
    ok=(np.abs(x)<2e6)&(np.abs(x)>1)&(np.abs(z)<2e6)&(np.abs(z)>1)&(y>-500)&(y<6000)
    st=np.nonzero(ok)[0]
    for k in st:
        p=al+8*k
        if p<4: continue
        n=struct.unpack_from('<I',buf,p-4)[0]
        if 1<=n<=20000 and p+24*n+4<=len(buf) and struct.unpack_from('<I',buf,p+24*n)[0]==n:
            recs.append(p)
recs=sorted(set(recs)); print(len(recs))
c=collections.Counter()
for p in recs[:20000]:
    h=struct.unpack_from('<6I',buf,p-28)
    c[(h[0],h[1])]+=1
print(c.most_common(30))
for p in recs[:5]: print(S+p, struct.unpack_from('<12I',buf,p-52))
et=['track_combine','tramway','motorway','primary','primary_steep','track','link_steep','link','secondary','viaduct_primary_10','rail_branch','viaduct_primary','viaduct_rail_branch_10','rail_main','primary_se','viaduct_link_10','secondary_steep','viaduct_motorway','motorway_steep','tegel_tunnel','viaduct_link','viaduct_rail_m','viaduct_rail_10','viaduct_rail','road_tunnel','rail_tunnel','viaduct_rail_branch','viaduct_primary_4','viaduct_primary_5']
t=collections.Counter()
for p in recs:
    h=struct.unpack_from('<4I',buf,p-24)
    if h[0]==409472: t[(h[1]&0xffff, h[1]>>16)]+=1
print([(k, et[k[1]>>8] if (k[1]>>8)<29 else '?', v) for k,v in t.most_common()])
