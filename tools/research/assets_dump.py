"""misc/assets.assets (lAssetFile2.0): strings around the first occurrences of a name (arg), to learn the
asset layout (properties, meshes, materialManifold, U/V bounds)."""
import re,sys
b=open(r'C:/Program Files/DCS World/Mods/terrains/GermanyColdWar/misc/assets.assets','rb').read()
name=sys.argv[1].encode(); n=int(sys.argv[2]) if len(sys.argv)>2 else 1
for k,mt in enumerate(re.finditer(re.escape(name),b)):
    if k>=n: break
    p=mt.start(); seg=b[p-600:p+2500]
    print('@',p)
    print([ (p-600+x.start(), x.group().decode()) for x in re.finditer(rb'[ -~]{3,}',seg)])
