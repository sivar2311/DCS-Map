"""Which surface5 block categories carry explicit texture coordinates (mainTexCoord, UV0, closeup*TexCoord)?
Prints the category that follows each such descriptor and the field set."""
import mmap,struct,re,collections
f=open(r'C:/Program Files/DCS World/Mods/terrains/GermanyColdWar/surface/GermanyColdWar.surface5','rb')
m=mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
B=struct.unpack_from('<Q',m,8)[0]
cat_rx=re.compile(rb'\x02\x00\x00\x00([\x04-\x30])\x00\x00\x00([A-Za-z]+[0-9]\.[0-9])([\x02-\x30])\x00\x00\x00([A-Za-z_]+)')
c=collections.Counter(); ex={}
for name in (b'mainTexCoord',b'UV0tangent',b'closeup0TexCoord'):
    for x in re.finditer(re.escape(name),m[:B]):
        mt=cat_rx.search(m,x.end(),x.end()+3000)
        if not mt: continue
        k=(name.decode(),mt.group(2).decode(),mt.group(4).decode()); c[k]+=1
        if k not in ex:
            seg=m[x.start()-400:mt.start()]
            ex[k]=(x.start(),[s.decode() for s in re.findall(rb'[A-Za-z][A-Za-z0-9_]{2,}',seg)])
for k,v in c.items(): print(v,k,ex[k])
