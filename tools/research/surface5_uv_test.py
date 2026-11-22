import mmap,struct,pickle
f=open(r'C:/Program Files/DCS World/Mods/terrains/GermanyColdWar/surface/GermanyColdWar.surface5','rb')
m=mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
ident=b''.join(struct.pack('<f',v) for v in [1,0,0,0,0,1,0,0,0,0,1,0])
p=m.rfind(ident,0,3357410)
print('matrix at',p, struct.unpack_from('<16f',m,p))
tx,ty,tz=struct.unpack_from('<3f',m,p+48)
offs=pickle.load(open('mpoffs.pkl','rb'))
B=384185952
uvw=struct.unpack_from('<24f',m,B+448818240)
mpi=struct.unpack_from('<8I',m,B+448818528)
for j in range(8):
    x,y,z=uvw[3*j:3*j+3]
    M=struct.unpack_from('<16d',m,offs[mpi[j]]+4)
    for (X,Y,Z,lab) in ((x,y,z,'local'),(x+tx,y+ty,z+tz,'world')):
        u=X*M[0]+Y*M[4]+Z*M[8]+M[12]; v=X*M[1]+Y*M[5]+Z*M[9]+M[13]
        print(j,lab,round(u,3),round(v,3))
