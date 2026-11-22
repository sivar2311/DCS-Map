import mmap,struct,pickle
f=open(r'C:/Program Files/DCS World/Mods/terrains/GermanyColdWar/surface/GermanyColdWar.surface5','rb')
m=mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
st=277018554; n=struct.unpack_from('<I',m,st)[0]; q=st+4
offs=[]
for i in range(n):
    offs.append(q)
    kind=struct.unpack_from('<I',m,q)[0]; q+=4+176
    k=struct.unpack_from('<I',m,q)[0]; q+=4
    for _ in range(2*k):
        l=struct.unpack_from('<I',m,q)[0]; q+=4+l
print('end',q, 'kinds sample')
pickle.dump(offs,open('mpoffs.pkl','wb'))
def entry(i):
    q=offs[i]; kind=struct.unpack_from('<I',m,q)[0]; v=struct.unpack_from('<22d',m,q+4)
    return kind,v
for i in (96471,96472):
    k,v=entry(i); print(i,k,[round(x,4) for x in v])
# runway block verts
B=384185952
uvw=struct.unpack_from('<24f',m,B+448818240)
for j in range(8):
    x,y,z=uvw[3*j:3*j+3]
    for i in (96471,96472):
        k,M=entry(i)
        u=x*M[0]+y*M[4]+z*M[8]+M[12]; v=x*M[1]+y*M[5]+z*M[9]+M[13]
    print(j,(x,y,z), round(u,3),round(v,3))
