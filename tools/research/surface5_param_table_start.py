import mmap,struct,re,collections
f=open(r'C:/Program Files/DCS World/Mods/terrains/GermanyColdWar/surface/GermanyColdWar.surface5','rb')
m=mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
B=384185952
first=m.find(b'\x04\x00\x00\x00maxU',0,B)
print('first maxU',first)
seg=m[first-600:first+40]
for x in re.finditer(rb'[ -~]{4,}',seg): print(first-600+x.start(), x.group())
print(m[first-400:first].hex())
# count entries: occurrences of key 'maxU'
print('count', len(re.findall(rb'\x04\x00\x00\x00maxU',m[first-10:B])))
keys=collections.Counter(re.findall(rb'[\x01-\x20]\x00\x00\x00([A-Za-z]{3,20})[\x01-\x30]\x00\x00\x00[-0-9.]',m[first-10:B]))
print(keys.most_common(20))
