"""EDDH Runway5.1 block (material 377 hamburg.bmp): fields, vertices and the material-parameter matrices
applied to local / world positions. Needs mpoffs.pkl (surface5_param_index.py) in the current folder."""
import mmap,struct,pickle,sys,os
f=open(r'C:/Program Files/DCS World/Mods/terrains/GermanyColdWar/surface/GermanyColdWar.surface5','rb')
m=mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
B=struct.unpack_from('<Q',m,8)[0]
def descs(a,b):
    out={};i=a
    while i<b:
        if m[i:i+4]==b'\x01\x00\x00\x00':
            l=struct.unpack_from('<I',m,i+4)[0]
            if 1<=l<=40:
                nm=m[i+8:i+8+l]
                if all(48<=c<123 for c in nm):
                    q=i+8+l; fmt,st=struct.unpack_from('<HH',m,q); sz=struct.unpack_from('<Q',m,q+8)[0]; off=int.from_bytes(m[q+16:q+22],'little')
                    out[nm.decode()]=(fmt,st,sz,off); i=q+22; continue
        i+=1
    return out
start=int(sys.argv[1]) if len(sys.argv)>1 else 185410638
prev=m.rfind(b'Runway',0,start-4)
prev=max(prev, m.rfind(b'Land',0,start-4), m.rfind(b'NODEFINITIONS',0,start-4))
d=descs(prev,start)
print(d)
t=(-61440.0,0.0,-692224.0)
def arr(n,fmt,cnt):
    _,st,sz,off=d[n]; k=sz//st; return [struct.unpack_from(fmt,m,B+off+i*st) for i in range(k)]
P=arr('parametricUVW','<3f',0); mpi=[x[0] for x in arr('materialParamsIndex','<I',0)]
print('n verts',len(P),'mpi distinct',len(set(mpi)), sorted(set(mpi))[:10])
offs=pickle.load(open(os.path.join(os.environ.get('TEMP','.'),'mpoffs.pkl'),'rb')) if os.path.exists(os.path.join(os.environ.get('TEMP','.'),'mpoffs.pkl')) else pickle.load(open('mpoffs.pkl','rb'))
def props(i):
    q=offs[i]+4+176; k=struct.unpack_from('<I',m,q)[0]; q+=4; dd={}
    for _ in range(k):
        l=struct.unpack_from('<I',m,q)[0]; a=m[q+4:q+4+l].decode(); q+=4+l
        l=struct.unpack_from('<I',m,q)[0]; b=m[q+4:q+4+l].decode(); q+=4+l; dd[a]=float(b)
    return dd
for j in range(0,len(P),max(1,len(P)//8)):
    x,y,z=P[j]; M=struct.unpack_from('<16d',m,offs[mpi[j]]+4)
    res=[]
    for X,Y,Z in ((x,y,z),(x+t[0],y,z+t[2])):
        res.append((round(X*M[0]+Y*M[4]+Z*M[8]+M[12],3), round(X*M[1]+Y*M[5]+Z*M[9]+M[13],3)))
    print(j,(round(x,1),round(z,1)),mpi[j],res,props(mpi[j]))
