import mmap,struct,pickle,itertools
f=open(r'C:/Program Files/DCS World/Mods/terrains/GermanyColdWar/surface/GermanyColdWar.surface5','rb')
m=mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
offs=pickle.load(open('mpoffs.pkl','rb'))
def props(i):
    q=offs[i]+4+176; k=struct.unpack_from('<I',m,q)[0]; q+=4; d={}
    for _ in range(k):
        l=struct.unpack_from('<I',m,q)[0]; a=m[q+4:q+4+l].decode(); q+=4+l
        l=struct.unpack_from('<I',m,q)[0]; b=m[q+4:q+4+l].decode(); q+=4+l; d[a]=float(b)
    return d
for i in (96470,96471,96472,96473): print(i,props(i), [round(x,4) for x in struct.unpack_from('<22d',m,offs[i]+4)])
B=384185952
uvw=struct.unpack_from('<24f',m,B+448818240); tan=struct.unpack_from('<24f',m,B+448818336); bi=struct.unpack_from('<24f',m,B+448818432)
print('tan',[round(x,3) for x in tan[:6]],'bin',[round(x,3) for x in bi[:6]])
