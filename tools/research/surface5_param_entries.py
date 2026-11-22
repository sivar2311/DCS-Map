import mmap,struct
f=open(r'C:/Program Files/DCS World/Mods/terrains/GermanyColdWar/surface/GermanyColdWar.surface5','rb')
m=mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
q=277018742-8-4  # guess: nprops at first-4? find count
st=m.rfind(b'\x33\x14\x06\x00',277018000,277018742); print('count at',st, struct.unpack_from('<I',m,st))
q=st+4
def rstr(q):
    l=struct.unpack_from('<I',m,q)[0]; return m[q+4:q+4+l].decode(),q+4+l
for e in range(6):
    kind=struct.unpack_from('<I',m,q)[0]
    # find nprops: scan for u32 n (0..8) followed by u32 len + 'maxU' or next entry
    nx=m.find(b'\x04\x00\x00\x00maxU',q)
    body=m[q+4:nx-4]
    print('entry',e,'kind',kind,'bodylen',len(body))
    vals=struct.unpack_from('<%dd'%(len(body)//8),body)
    print('  ',[round(v,4) for v in vals])
    q=nx-4; n=struct.unpack_from('<I',m,q)[0]; q+=4; props={}
    for _ in range(n):
        k,q=rstr(q); v,q=rstr(q); props[k]=v
    print('  ',props)
