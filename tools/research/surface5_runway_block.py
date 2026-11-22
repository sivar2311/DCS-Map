import mmap,struct,re
f=open(r'C:/Program Files/DCS World/Mods/terrains/GermanyColdWar/surface/GermanyColdWar.surface5','rb')
m=mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
B=384185952
def descs(a,b):
    out=[];i=a
    while i<b:
        if m[i:i+4]==b'\x01\x00\x00\x00':
            l=struct.unpack_from('<I',m,i+4)[0]
            if 1<=l<=40:
                nm=m[i+8:i+8+l]
                if all(48<=c<123 for c in nm):
                    q=i+8+l; fmt,st=struct.unpack_from('<HH',m,q); sz=struct.unpack_from('<Q',m,q+8)[0]; off=int.from_bytes(m[q+16:q+22],'little')
                    out.append((nm.decode(),fmt,st,sz,off)); i=q+22; continue
        i+=1
    return out
# land block before
for name,(a,b) in {'land':(3356000,3357018),'rw':(3357108,3357410)}.items():
    print(name)
    for d in descs(a,b):
        nm,fmt,st,sz,off=d; n=sz//st if st else 0
        print('  ',d,'n',n)
        p=B+off
        if nm in('Pbase','P'): print('    ',[round(x,1) for x in struct.unpack_from('<9f',m,p)])
        if nm=='baseIndex': print('    ',struct.unpack_from('<%d%s'%(12,'I' if st==4 else 'H'),m,p))
        if nm=='parametricUVW': print('    ',[round(x,3) for x in struct.unpack_from('<12f',m,p)], st)
        if nm=='materialParamsIndex': print('    ',struct.unpack_from('<12I',m,p))
        if nm=='TRI': print('    ',struct.unpack_from('<12%s'%('I' if st==12 else 'H'),m,p))
print(m[3357410-60:3357410+60].hex())
