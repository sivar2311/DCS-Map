"""material-parameter table: kinds and entries without U/V bounds (candidates for the overlay automapping)"""
import mmap,struct,pickle,os,collections
f=open(r'C:/Program Files/DCS World/Mods/terrains/GermanyColdWar/surface/GermanyColdWar.surface5','rb')
m=mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
offs=pickle.load(open('mpoffs.pkl','rb'))
kinds=collections.Counter(); odd=[]
for i,q in enumerate(offs):
    k=struct.unpack_from('<I',m,q)[0]; n=struct.unpack_from('<I',m,q+4+176)[0]
    kinds[(k,n)]+=1
    if n!=4: odd.append(i)
print(kinds); print(len(odd), odd[:20], odd[-5:])
for i in odd[:6]+[o for o in odd if 117000<o<118000][:6]:
    M=struct.unpack_from('<22d',m,offs[i]+4); print(i,[round(x,5) for x in M])
